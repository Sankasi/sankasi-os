//! BL489: inspect a local Debian archive before an explicit PackageKit install.
use crate::store_core::packagekit::{
    InstallProgress, LocalDebInfo, PackageKitBackend, PkError, PkResult,
};
use sankasi_toolkit::{
    focus::{FocusAction, FocusItem, FocusManager, Role, KEY_ESC},
    render::Renderer,
    text::FontCache,
    window::{Modifiers, Window, WindowConfig, WindowEvent},
    Rect,
};
use sankasi_ui::theme::Theme;
use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    path::{Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc, Mutex},
};

/// Read archive headers only; this never starts an installation or runs package scripts.
pub fn inspect(path: &Path) -> PkResult<LocalDebInfo> {
    inspect_with_apt(path, Path::new("apt-cache"))
}

fn inspect_with_apt(path: &Path, apt: &Path) -> PkResult<LocalDebInfo> {
    let path = path
        .canonicalize()
        .map_err(|e| PkError::NotFound(e.to_string()))?;
    let output = Command::new("dpkg-deb")
        .arg("--field")
        .arg(&path)
        .output()
        .map_err(|e| PkError::ConnectionError(format!("dpkg-deb: {e}")))?;
    if !output.status.success() {
        return Err(PkError::TransactionFailed(
            String::from_utf8_lossy(&output.stderr).trim().into(),
        ));
    }
    let control = String::from_utf8_lossy(&output.stdout);
    let field = |key: &str| {
        control
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let name = field("Package:");
    let version = field("Version:");
    if name.is_empty() || version.is_empty() {
        return Err(PkError::TransactionFailed(
            "Package or Version is missing from the archive".into(),
        ));
    }
    let size_bytes = field("Installed-Size:")
        .parse::<u64>()
        .unwrap_or(0)
        .saturating_mul(1024);
    // Matching a package NAME is not proof of origin: require identical archive
    // bytes to a SHA256 published in the configured repository metadata.
    let digest = Command::new("sha256sum")
        .args(["--zero", "--"])
        .arg(&path)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().next().map(str::to_owned));
    let records = Command::new(apt)
        .arg("show")
        .arg(format!("{name}={version}"))
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let from_configured_repo = digest.is_some_and(|hash| {
        records.split("\n\n").any(|stanza| {
            let has = |key: &str, value: &str| {
                stanza
                    .lines()
                    .any(|l| l.strip_prefix(key).is_some_and(|v| v.trim() == value))
            };
            has("Package:", &name) && has("Version:", &version) && has("SHA256:", &hash)
        })
    });
    Ok(LocalDebInfo {
        name,
        version,
        size_bytes,
        from_configured_repo,
    })
}

/// Desktop %f, a positional .deb, or the explicit local-file option all preview
/// the file. The existing --install <repository-package> command stays separate.
pub fn argument(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == "--open-local" || a == "--install-local")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .or_else(|| {
            args.get(1)
                .filter(|a| {
                    !a.starts_with('-')
                        && Path::new(a)
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("deb"))
                })
                .map(PathBuf::from)
        })
}

enum Message {
    Progress(InstallProgress),
    Finished(PkResult<LocalDebInfo>),
}
#[derive(Debug, PartialEq)]
pub enum Action {
    Install,
    Close,
    None,
}

pub struct Viewer {
    pub path: PathBuf,
    pub info: Option<LocalDebInfo>,
    pub error: Option<String>,
    pub progress: Option<InstallProgress>,
    pub installed: bool,
    running: bool,
    focus: FocusManager,
    tx: mpsc::Sender<Message>,
    rx: mpsc::Receiver<Message>,
    wake_rx: UnixStream,
    wake_tx: Arc<Mutex<UnixStream>>,
}

impl Viewer {
    pub fn open(path: &Path) -> Self {
        Self::open_with_apt(path, Path::new("apt-cache"))
    }
    fn open_with_apt(path: &Path, apt: &Path) -> Self {
        let (tx, rx) = mpsc::channel();
        let (wake_rx, wake_tx) = UnixStream::pair().expect("package viewer wake socket");
        wake_rx.set_nonblocking(true).ok();
        wake_tx.set_nonblocking(true).ok();
        let result = inspect_with_apt(path, apt);
        let (info, error) = match result {
            Ok(info) => (Some(info), None),
            Err(e) => (None, Some(e.user_message())),
        };
        Self {
            path: path.canonicalize().unwrap_or_else(|_| path.into()),
            info,
            error,
            progress: None,
            installed: false,
            running: false,
            focus: FocusManager::new(),
            tx,
            rx,
            wake_rx,
            wake_tx: Arc::new(Mutex::new(wake_tx)),
        }
    }

    fn can_install(&self) -> bool {
        self.info.is_some() && !self.running && !self.installed
    }

    /// Start exactly one transaction after activation of the visible Install control.
    pub fn start_install<B: PackageKitBackend + 'static>(
        &mut self,
        backend: B,
    ) -> Option<std::thread::JoinHandle<()>> {
        if !self.can_install() {
            return None;
        }
        self.running = true;
        self.error = None;
        self.progress = Some(InstallProgress {
            percent: Some(0),
            status: "Starting installation".into(),
        });
        let path = self.path.to_string_lossy().into_owned();
        let tx = self.tx.clone();
        let wake = self.wake_tx.clone();
        Some(std::thread::spawn(move || {
            let send = |message| {
                let _ = tx.send(message);
                if let Ok(mut w) = wake.lock() {
                    let _ = w.write_all(&[1]);
                }
            };
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => {
                    rt.block_on(backend.install_local_deb(&path, |p| send(Message::Progress(p))))
                }
                Err(e) => Err(PkError::ConnectionError(e.to_string())),
            };
            send(Message::Finished(result));
        }))
    }

    pub fn poll(&mut self) -> bool {
        while self.wake_rx.read(&mut [0; 256]).is_ok_and(|n| n > 0) {}
        let mut changed = false;
        while let Ok(message) = self.rx.try_recv() {
            changed = true;
            match message {
                Message::Progress(p) => self.progress = Some(p),
                Message::Finished(result) => {
                    self.running = false;
                    match result {
                        Ok(_) => {
                            self.installed = true;
                            self.progress = Some(InstallProgress {
                                percent: Some(100),
                                status: "Installed successfully".into(),
                            });
                        }
                        Err(e) => {
                            self.error = Some(e.user_message());
                            self.progress = None;
                        }
                    }
                }
            }
        }
        changed
    }

    pub fn key(&mut self, key: u32, modifiers: &Modifiers) -> Action {
        if key == KEY_ESC {
            return if self.running {
                Action::None
            } else {
                Action::Close
            };
        }
        match self.focus.handle_key(key, modifiers) {
            FocusAction::Activated(id) if self.focus.target_key(id) == "install" => Action::Install,
            FocusAction::Activated(_) => Action::Close,
            _ => Action::None,
        }
    }

    pub fn click(&mut self, x: i32, y: i32) -> Action {
        for (id, _, _, r, enabled, _) in self.focus.accessible_nodes() {
            if enabled
                && x as f32 >= r.x
                && (x as f32) < r.x + r.w
                && y as f32 >= r.y
                && (y as f32) < r.y + r.h
            {
                return if self.focus.target_key(id) == "close" {
                    Action::Close
                } else {
                    Action::Install
                };
            }
        }
        Action::None
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let max_text = w.saturating_sub(48) as f32;
        let text = |buf: &mut Renderer, font: &mut FontCache, y: i32, s: &str, color| {
            let mut clipped = s.replace('\n', " ").replace('\r', " ");
            if font.measure(&clipped) > max_text {
                while !clipped.is_empty() && font.measure(&format!("{clipped}…")) > max_text {
                    clipped.pop();
                }
                clipped.push('…');
            }
            let baseline = y + font.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, font, 24, baseline, &clipped, color);
        };
        buf.clear(theme.bg);
        text(buf, font, 24, "Local Debian package", theme.fg);
        text(
            buf,
            font,
            56,
            &self.path.file_name().unwrap_or_default().to_string_lossy(),
            theme.mut_,
        );
        if let Some(info) = &self.info {
            for (y, label) in [
                (96, format!("Name: {}", info.name)),
                (124, format!("Version: {}", info.version)),
                (
                    152,
                    format!("Installed size: {} KiB", info.size_bytes / 1024),
                ),
            ] {
                text(buf, font, y, &label, theme.fg);
            }
            if info.from_configured_repo {
                text(
                    buf,
                    font,
                    208,
                    "Verified against a configured repository.",
                    theme.mut_,
                );
            } else {
                buf.fill_rounded_rect(
                    16,
                    196,
                    w.saturating_sub(32),
                    88,
                    8,
                    sankasi_toolkit::controls::raised(theme),
                );
                text(buf, font, 208, "Unverified local package", theme.fg);
                text(
                    buf,
                    font,
                    232,
                    "This file could not be verified against a configured repository.",
                    theme.fg,
                );
                text(
                    buf,
                    font,
                    256,
                    "Only install it if you trust its source.",
                    theme.mut_,
                );
            }
        }
        if let Some(progress) = &self.progress {
            text(buf, font, 306, &progress.status, theme.fg);
            buf.fill_rect(24, 334, w.saturating_sub(48), 4, theme.line);
            buf.fill_rect(
                24,
                334,
                w.saturating_sub(48) * progress.percent.unwrap_or(0).min(100) as u32 / 100,
                4,
                theme.accent,
            );
        }
        if let Some(error) = &self.error {
            text(
                buf,
                font,
                if self.info.is_some() { 306 } else { 110 },
                error,
                theme.token("danger").unwrap_or(theme.fg),
            );
        }
        let y = h.saturating_sub(64) as f32;
        let install_x = w.saturating_sub(144) as f32;
        let mut items = vec![
            FocusItem {
                key: "install".into(),
                name: "Install local package".into(),
                role: Role::Button,
                enabled: self.can_install(),
                rect: Rect {
                    x: install_x,
                    y,
                    w: 120.0,
                    h: 36.0,
                },
            },
            FocusItem {
                key: "close".into(),
                name: "Close".into(),
                role: Role::Button,
                enabled: !self.running,
                rect: Rect {
                    x: 24.0,
                    y,
                    w: 100.0,
                    h: 36.0,
                },
            },
        ];
        items.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
        self.focus.sync(&items);
        for (id, _, _, r, enabled, _) in self.focus.accessible_nodes() {
// BL5155: glass-style buttons on transparent local-deb dialog
            let active = self.focus.focused_key() == Some(self.focus.target_key(id));
            sankasi_toolkit::controls::draw_glass_button_body(
                buf, theme, r.x as i32, r.y as i32, r.w as i32, r.h as i32, active,
            );
            let label = if self.focus.target_key(id) == "close" {
                "Close"
            } else if self.installed {
                "Installed"
            } else if self.running {
                "Installing…"
            } else {
                "Install"
            };
            sankasi_toolkit::text::draw_text_baseline(
                buf,
                font,
                r.x as i32 + 14,
                r.y as i32 + 24,
                label,
                if enabled { theme.fg } else { theme.mut_ },
            );
        }
        self.focus.draw_focus_ring(buf, theme);
    }
}

pub fn run(path: &Path) {
    let mut viewer = Viewer::open(path);
    let mut window = Window::new(WindowConfig {
        title: "App Store - Local package".into(),
        width: 680,
        height: 460,
        app_id: "sankasi-store".into(),
    })
    .expect("local package window");
    let mut renderer = Renderer::new_scaled_f(680, 460, window.scale_f());
    let mut font = FontCache::new(13.0);
    let mut pointer = (0, 0);
    let mut events = vec![WindowEvent::RedrawNeeded];
    while !window.is_closed() {
        viewer.poll();
        let (w, h) = window.size();
        renderer.rescale_f(
            if w == 0 { 680 } else { w },
            if h == 0 { 460 } else { h },
            window.scale_f(),
        );
        viewer.draw(
            &mut renderer,
            &sankasi_ui::theme::current_theme(),
            &mut font,
        );
        for event in events.drain(..) {
            renderer.press.event(&event);
            let action = match event {
                WindowEvent::Closed => return,
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (x as i32, y as i32);
                    Action::None
                }
                WindowEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                } => viewer.click(pointer.0, pointer.1),
                WindowEvent::Key {
                    keycode,
                    pressed: true,
                    modifiers,
                } => viewer.key(keycode, &modifiers),
                _ => Action::None,
            };
            match action {
                Action::Close => return,
                Action::Install => match crate::dbus::packagekit::RealPackageKit::new() {
                    Ok(backend) => {
                        viewer.start_install(backend);
                    }
                    Err(error) => viewer.error = Some(error.user_message()),
                },
                Action::None => {}
            }
        }
        // Draw changes made by the action before blocking for more input.
        viewer.draw(
            &mut renderer,
            &sankasi_ui::theme::current_theme(),
            &mut font,
        );
        window.present(renderer.pixels());
        events = window.wait_events_or_fds(&[viewer.wake_rx.as_raw_fd()], 60_000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store_core::packagekit::{FakeOp, FakePackageKit};
    use sankasi_toolkit::focus::{KEY_ENTER, KEY_TAB};
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("package");
        std::fs::create_dir_all(root.join("DEBIAN")).unwrap();
        std::fs::write(root.join("DEBIAN/control"), "Package: bl489-fixture\nVersion: 1.2.3\nArchitecture: all\nMaintainer: Test <test@example.invalid>\nInstalled-Size: 42\nDescription: Local package preview fixture\n").unwrap();
        let deb = dir.path().join("package with spaces.deb");
        let result = Command::new("dpkg-deb")
            .arg("--build")
            .arg(&root)
            .arg(&deb)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        // Isolated repository metadata provider; no changes to apt or host packages.
        let apt = dir.path().join("apt-cache");
        std::fs::write(&apt, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&apt, std::fs::Permissions::from_mode(0o700)).unwrap();
        (dir, deb, apt)
    }

    #[test]
    fn bl489_real_deb_preview_renders_warning_and_only_installs_after_keyboard_activation() {
        let (_dir, deb, apt) = fixture();
        let args = vec!["sankasi-store".into(), deb.to_string_lossy().into_owned()];
        let from_desktop = argument(&args).expect("desktop file argument opens the preview");
        let mut viewer = Viewer::open_with_apt(&from_desktop, &apt);
        let info = viewer
            .info
            .clone()
            .expect("read real Debian control archive");
        assert_eq!(
            (&*info.name, &*info.version, info.size_bytes),
            ("bl489-fixture", "1.2.3", 42 * 1024)
        );
        assert!(!info.from_configured_repo);
        let backend = FakePackageKit::new();
        backend.add_local_deb(viewer.path.to_str().unwrap(), info);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(680, 460);
        viewer.draw(&mut buf, &theme, &mut font);
        let preview = buf.pixels().to_vec();
        assert!(
            backend.operations().is_empty(),
            "opening a package must not install it"
        );
        // The unverified banner must be visible in the real frame, not only in a model flag.
        viewer.info.as_mut().unwrap().from_configured_repo = true;
        viewer.draw(&mut buf, &theme, &mut font);
        assert_ne!(
            &preview[196 * 680..284 * 680],
            &buf.pixels()[196 * 680..284 * 680]
        );
        viewer.info.as_mut().unwrap().from_configured_repo = false;
        viewer.draw(&mut buf, &theme, &mut font);
        assert_eq!(viewer.key(KEY_TAB, &Modifiers::default()), Action::None);
        assert_eq!(viewer.focus.focused_key(), Some("close"));
        viewer.draw(&mut buf, &theme, &mut font);
        let r = viewer.focus.focused_target().unwrap().rect;
        // BL3826/BL4066/BL4446: the shipped two-band ring is the keyboard outline outside the
        // control's bounds (draw_focus_ring_pair): outer stroke on rows y - 6 .. y - 5.
        assert_eq!(
            buf.pixels()[(r.y as usize + 3) * 680 + (r.x + r.w / 2.0) as usize], // BL5228 (newer than BL4446): the focus_ring stroke inset 2 px inside the control
            sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(
                &theme
            ))
        );
        assert_eq!(viewer.key(KEY_TAB, &Modifiers::default()), Action::None);
        assert_eq!(viewer.focus.focused_key(), Some("install"));
        assert_eq!(
            viewer.key(KEY_ENTER, &Modifiers::default()),
            Action::Install
        );
        let worker = viewer.start_install(backend.clone()).unwrap();
        assert!(
            viewer.start_install(backend.clone()).is_none(),
            "no duplicate transactions"
        );
        worker.join().unwrap();
        assert!(viewer.poll());
        assert!(viewer.installed);
        assert_eq!(viewer.progress.as_ref().unwrap().percent, Some(100));
        assert_eq!(
            backend.operations(),
            vec![FakeOp::InstallLocalDeb(
                viewer.path.to_string_lossy().into_owned()
            )]
        );
        viewer.draw(&mut buf, &theme, &mut font);
        assert_ne!(
            preview,
            buf.pixels(),
            "successful installation redraws the preview"
        );
    }

    #[test]
    fn bl489_real_archive_requires_matching_repository_digest_not_just_package_name() {
        let (_dir, deb, apt) = fixture();
        let hash = Command::new("sha256sum").arg(&deb).output().unwrap();
        let hash = String::from_utf8(hash.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .to_owned();
        std::fs::write(&apt, format!("#!/bin/sh\ncat <<'RECORD'\nPackage: bl489-fixture\nVersion: 1.2.3\nSHA256: {hash}\nRECORD\n")).unwrap();
        assert!(inspect_with_apt(&deb, &apt).unwrap().from_configured_repo);
        // Same valid package identity, different archive bytes: the warning returns.
        let mut bytes = std::fs::read(&deb).unwrap();
        bytes.extend_from_slice(b"unverified trailing data");
        std::fs::write(&deb, bytes).unwrap();
        assert!(!inspect_with_apt(&deb, &apt).unwrap().from_configured_repo);
    }

    #[test]
    fn bl489_authentication_error_redraws_and_allows_retry_without_recording_an_install() {
        let (_dir, deb, apt) = fixture();
        let mut viewer = Viewer::open_with_apt(&deb, &apt);
        let backend = FakePackageKit::new();
        backend.add_local_deb(viewer.path.to_str().unwrap(), viewer.info.clone().unwrap());
        backend.fail_next(PkError::AuthCancelled);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(680, 460);
        viewer.draw(&mut buf, &theme, &mut font);
        let before = buf.pixels().to_vec();
        viewer
            .start_install(backend.clone())
            .unwrap()
            .join()
            .unwrap();
        viewer.poll();
        assert!(viewer
            .error
            .as_ref()
            .unwrap()
            .contains("Authentication was cancelled"));
        assert!(backend.operations().is_empty());
        viewer.draw(&mut buf, &theme, &mut font);
        assert_ne!(before, buf.pixels());
        viewer.start_install(backend).unwrap().join().unwrap();
        viewer.poll();
        assert!(viewer.installed);
    }

    #[test]
    fn bl489_corrupt_deb_renders_error_and_disables_install() {
        let (dir, _deb, apt) = fixture();
        let bad = dir.path().join("corrupt.deb");
        std::fs::write(&bad, b"not a Debian archive").unwrap();
        let mut viewer = Viewer::open_with_apt(&bad, &apt);
        assert!(viewer.info.is_none() && viewer.error.is_some());
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(680, 460);
        viewer.draw(&mut buf, &Theme::dark(), &mut font);
        assert_eq!(viewer.key(KEY_TAB, &Modifiers::default()), Action::None);
        assert_eq!(viewer.key(KEY_ENTER, &Modifiers::default()), Action::Close);
        let backend = FakePackageKit::new();
        assert!(viewer.start_install(backend.clone()).is_none());
        assert!(backend.operations().is_empty());
    }
}
