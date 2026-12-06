//! Actual Files paint, pointer/key dispatch, worker completion, and executable GVFS boundary.
use crate::{
    controls::{self, Act},
    dialogs::ActiveDialog,
    model::FileModel,
    network,
    sidebar::Sidebar,
    toolbar::Toolbar,
    view::ContentView,
};
use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub(crate) struct Service {
    root: tempfile::TempDir,
}
impl Service {
    pub(crate) fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let program = root.path().join("gio");
        let script = format!(
            r#"#!/usr/bin/python3
import pathlib, sys, json, hashlib, shutil, time
root = pathlib.Path({})
a = sys.argv[1:]
with (root/'calls').open('a') as f: f.write(json.dumps(a)+'\n')
while (root/'block').exists(): time.sleep(.01)
uri = a[-1]
p = root/'gvfs'/hashlib.sha256(uri.encode()).hexdigest()
if a == ['mount','--',uri]:
    if (root/'server-down').exists(): sys.stderr.write('Connection refused'); sys.exit(1)
    need = root/'password'
    if need.exists():
        answers = [a for a in sys.stdin.read().split('\n') if a]
        if not answers or answers[-1] != need.read_text().strip(): sys.stderr.write('Authentication failed. Password required.'); sys.exit(1)
    if (root/'fail-connect').exists(): sys.stderr.write('Authentication failed. Check system credentials.'); sys.exit(1)
    p.mkdir(parents=True, exist_ok=True)
    (p/'hello.txt').write_text('from remote')
    (p/'child').mkdir(exist_ok=True)
elif a == ['info','--',uri]:
    assert p.is_dir(), 'must mount before info'
    if (root/'no-local').exists(): print('uri: '+uri)
    elif (root/'wrong-local').exists(): print('local path: '+str(root))
    else: print('local path: '+str(p))
elif a == ['mount','-u','--',uri]:
    if (root/'fail-unmount').exists(): sys.stderr.write('Share is busy. Close other users of it and retry.'); sys.exit(1)
    if p.exists(): shutil.rmtree(p)
else: raise AssertionError(a)
"#,
            serde_json::to_string(root.path().to_str().unwrap()).unwrap()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        crate::tenv::set_var("SANKASI_TEST_GIO", &program);
        crate::tenv::set_var("XDG_RUNTIME_DIR", root.path());
        Self { root }
    }
    pub(crate) fn root_path(&self) -> &std::path::Path {
        self.root.path()
    }
    pub(crate) fn flag(&self, flag: &str, on: bool) {
        let path = self.root.path().join(flag);
        if on {
            std::fs::write(path, "").unwrap();
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
    pub(crate) fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.root.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        for key in [
            "SANKASI_TEST_GIO",
            "SANKASI_TEST_GIO_TIMEOUT_MS",
            "XDG_RUNTIME_DIR",
        ] {
            crate::tenv::remove_var(key);
        }
    }
}
pub(crate) struct Window {
    pub(crate) model: FileModel,
    pub(crate) sidebar: Sidebar,
    pub(crate) toolbar: Toolbar,
    pub(crate) content: ContentView,
    pub(crate) frame: Renderer,
    theme: Theme,
    font: FontCache,
    icons: IconCache,
}
impl Window {
    pub(crate) fn new(theme: Theme, scale: f32) -> Self {
        let mut model = FileModel::new();
        let home = crate::tenv::var("HOME").unwrap();
        model.navigate_to(&home);
        let mut s = Self {
            model,
            sidebar: Sidebar::new(),
            toolbar: Toolbar::new(),
            content: ContentView::new(),
            frame: Renderer::new_scaled_f(1100, 1000, scale),
            theme,
            font: FontCache::new(13.0),
            icons: IconCache::new(),
        };
        s.sidebar.reveal_network(1000 - 56);
        s.draw();
        s
    }
    pub(crate) fn draw(&mut self) {
        self.sidebar.sync_to_path(self.model.current_path_str());
        crate::draw_frame(
            &mut self.frame,
            &self.theme,
            &mut self.font,
            &mut self.icons,
            &self.model,
            &self.sidebar,
            &self.toolbar,
            &self.content,
        );
    }
    pub(crate) fn click(&mut self, act: &Act) {
        self.draw();
        let (x, y) = controls::centre_of(act).unwrap_or_else(|| panic!("visible {act:?}"));
        assert!(crate::dispatch_click(
            &mut self.model,
            &mut self.sidebar,
            &mut self.toolbar,
            &mut self.content,
            x,
            y,
            self.frame.size(),
            false
        ));
        self.draw();
    }
    pub(crate) fn open(&mut self, uri: &str) {
        self.click(&Act::NetworkOpen);
        assert!(matches!(
            self.model.active_dialog,
            Some(ActiveDialog::Network(_))
        ));
        assert!(
            controls::centre_of(&Act::Up).is_none(),
            "modal hides background targets"
        );
        assert!(crate::handle_text(&mut self.model, uri));
        self.draw();
        let mut focus = crate::focusnav::FilesFocus::new();
        focus.sync();
        let tree = crate::a11y_tree::tree(&self.model, &self.content, &focus, (1100, 1000), &crate::sidebar::Sidebar::new());
        let field = tree
            .nodes
            .iter()
            .find(|n| n.key == "NetworkAddress")
            .unwrap();
        assert_eq!(field.text.as_ref().unwrap().text, uri);
    }
    pub(crate) fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(6);
        while self.model.network_pending() {
            if self.model.poll_network() {
                self.sidebar.refresh_drives();
                self.sidebar
                    .reveal_network(self.frame.size().1.saturating_sub(56));
            }
            assert!(Instant::now() < deadline, "background mount must finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.draw();
    }
}

#[test]
fn bl1205_smb_sftp_mount_browse_restart_and_disconnect_via_painted_controls() {
    let service = Service::new();
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1.0, 1.25, 2.0] {
            let mut w = Window::new(theme.clone(), scale);
            let mut mounted = Vec::new();
            for uri in [
                "smb://nas.example/docs",
                "sftp://alice@server.example:2222/projects",
            ] {
                w.open(uri);
                w.click(&Act::NetworkSubmit);
                assert!(w.model.network_pending());
                assert!(
                    controls::centre_of(&Act::NetworkSubmit).is_none(),
                    "cannot duplicate a pending mount"
                );
                assert!(controls::centre_of(&Act::NetworkCancel).is_none());
                assert!(!crate::handle_text(
                    &mut w.model,
                    "cannot edit while pending"
                ));
                assert!(network::key(&mut w.model, 1, None));
                w.model.connect_network(); // stale AT activation must not start another worker
                w.settle();
                assert!(
                    w.model.active_dialog.is_none(),
                    "successful connect dismisses modal"
                );
                let mount = network::connections()
                    .into_iter()
                    .find(|m| m.uri == uri)
                    .unwrap();
                assert_eq!(PathBuf::from(w.model.current_path_str()), mount.path);
                assert!(
                    w.model.entries().iter().any(|e| e.name == "hello.txt"),
                    "browse the actual returned directory"
                );
                let place = Act::Place(
                    mount.path.to_string_lossy().into_owned(),
                    mount.label.clone(),
                );
                let eject = Act::NetworkDisconnect(mount.clone());
                let (px, py) = controls::centre_of(&place).unwrap();
                let (ex, ey) = controls::centre_of(&eject).unwrap();
                assert_eq!(controls::at(px, py), Some(place.clone()));
                assert_eq!(controls::at(ex, ey), Some(eject));
                assert!(ex > px, "browse and disconnect have separate bounds");
                w.click(&place);
                mounted.push(mount);
            }
            // A new window reads the same verified connections from the persisted record.
            let mut reopened = Window::new(theme.clone(), scale);
            for mount in &mounted {
                assert!(controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_some());
            }
            if scale == 1.25 {
                let (width, height) = reopened.frame.size_px();
                let rgb: Vec<_> = reopened
                    .frame
                    .pixels()
                    .iter()
                    .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
                    .collect();
                image::save_buffer(
                    format!("/tmp/bl1205-dev-{name}.png"),
                    &rgb,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            for mount in mounted {
                reopened
                    .model
                    .navigate_to(&mount.path.join("child").to_string_lossy());
                reopened.click(&Act::NetworkDisconnect(mount.clone()));
                reopened.settle();
                assert!(!mount.path.exists());
                assert!(!network::connections().contains(&mount));
                assert_eq!(
                    reopened.model.current_path_str(),
                    crate::tenv::var("HOME").unwrap()
                );
                assert!(controls::centre_of(&Act::NetworkDisconnect(mount)).is_none());
            }
            assert!(network::connections().is_empty());
        }
    }
    let calls = service.calls();
    assert_eq!(
        calls
            .iter()
            .filter(
                |a| a.first().is_some_and(|s| s == "mount") && a.get(1).is_some_and(|s| s == "--")
            )
            .count(),
        12
    );
    assert_eq!(
        calls
            .iter()
            .filter(|a| a.get(1).is_some_and(|s| s == "-u"))
            .count(),
        12
    );
}

#[test]
fn bl1205_failed_mounts_and_unmounts_keep_retryable_controls_and_no_false_places() {
    let service = Service::new();
    let uri = "smb://nas.example/docs";
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open(uri);
    service.flag("fail-connect", true);
    w.click(&Act::NetworkSubmit);
    w.settle();
    let Some(ActiveDialog::Network(dialog)) = &w.model.active_dialog else {
        panic!("retry dialog")
    };
    assert_eq!(dialog.address, uri);
    assert!(dialog
        .error
        .as_ref()
        .unwrap()
        .contains("Authentication failed"));
    assert!(network::connections().is_empty());
    assert!(controls::centre_of(&Act::NetworkSubmit).is_some());
    service.flag("fail-connect", false);
    for failure in ["no-local", "wrong-local"] {
        service.flag(failure, true);
        w.click(&Act::NetworkSubmit);
        w.settle();
        assert!(
            network::connections().is_empty(),
            "never present a placeholder or arbitrary directory as mounted"
        );
        assert!(matches!(
            w.model.active_dialog,
            Some(ActiveDialog::Network(_))
        ));
        service.flag(failure, false);
    }
    w.click(&Act::NetworkSubmit);
    w.settle();
    let mount = network::connections().pop().unwrap();
    service.flag("fail-unmount", true);
    w.click(&Act::NetworkDisconnect(mount.clone()));
    w.settle();
    assert!(network::connections().contains(&mount));
    assert!(w
        .model
        .error_message
        .as_ref()
        .unwrap()
        .contains("Share is busy"));
    assert!(controls::centre_of(&Act::NetworkDisconnect(mount.clone())).is_some());
    service.flag("fail-unmount", false);
    w.click(&Act::NetworkDisconnect(mount));
    w.settle();
    assert!(network::connections().is_empty());
}

#[test]
fn bl1205_validation_modal_keyboard_and_timeout_do_not_block_the_ui() {
    let service = Service::new();
    for bad in [
        "",
        "file:///tmp",
        "https://host/",
        "smb://host/",
        "smb://u:secret@host/share",
        "sftp://",
        "sftp://host/x?y",
        "smb://host/a\nb",
    ] {
        assert!(network::normalize(bad).is_err(), "reject {bad:?}");
    }
    let mut w = Window::new(Theme::light(), 1.25);
    w.toolbar.search_active = true;
    w.open("sftp://user@host.example/dataé");
    assert!(network::key(&mut w.model, 14, None));
    let Some(ActiveDialog::Network(dialog)) = &w.model.active_dialog else {
        panic!()
    };
    assert_eq!(dialog.address, "sftp://user@host.example/data");
    assert!(
        !network::key(&mut w.model, 15, None),
        "Tab goes to FilesFocus"
    );
    assert!(network::key(&mut w.model, 28, Some("NetworkCancel")));
    assert!(w.model.active_dialog.is_none());
    assert!(service.calls().is_empty(), "Cancel never contacts a server");
    w.open("smb://nas.example/docs");
    service.flag("block", true);
    crate::tenv::set_var("SANKASI_TEST_GIO_TIMEOUT_MS", "100");
    let start = Instant::now();
    assert!(network::key(&mut w.model, 28, Some("NetworkAddress")));
    assert!(
        start.elapsed() < Duration::from_millis(100),
        "submit starts a worker"
    );
    assert!(w.model.network_pending());
    w.draw(); // painting remains possible while the executable waits
    assert!(network::key(&mut w.model, 1, None));
    assert!(
        w.model.active_dialog.is_some(),
        "cannot abandon a live mount operation"
    );
    w.settle();
    let Some(ActiveDialog::Network(dialog)) = &w.model.active_dialog else {
        panic!()
    };
    assert!(!dialog.busy);
    assert!(dialog
        .error
        .as_ref()
        .unwrap()
        .contains("did not respond in time"));
    assert!(network::connections().is_empty());
    service.flag("block", false);
    crate::tenv::remove_var("SANKASI_TEST_GIO_TIMEOUT_MS");
    w.click(&Act::NetworkSubmit);
    w.settle();
    let mount = network::connections().pop().unwrap();
    w.click(&Act::NetworkDisconnect(mount));
    w.settle();
}

#[test]
fn bl1205_both_desktop_packages_install_the_gvfs_runtime() {
    for script in [
        include_str!("../../../image/build-deb.sh"),
        include_str!("../../../image/build-unified-deb.sh"),
    ] {
        let dependencies = script
            .lines()
            .find(|l| l.starts_with("RUNTIME_DEPS=\""))
            .unwrap();
        for package in ["libglib2.0-bin", "gvfs", "gvfs-backends", "gvfs-fuse"] {
            assert!(
                dependencies
                    .trim_end_matches('"')
                    .split(", ")
                    .any(|p| p == package || p.ends_with(&format!("\"{package}"))),
                "{package} must ship with Files"
            );
        }
    }
}

#[test]
fn bl1205_closing_a_window_reaps_its_worker_and_rolls_back_unpublished_mounts() {
    let service = Service::new();
    service.flag("block", true);
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("smb://nas.example/docs");
    w.click(&Act::NetworkSubmit);
    let deadline = Instant::now() + Duration::from_secs(3);
    while service.calls().is_empty() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let start = Instant::now();
    drop(w);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "closing cancels only its own child"
    );
    service.flag("block", false);
    assert!(network::connections().is_empty());
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("sftp://user@host.example/data");
    w.click(&Act::NetworkSubmit);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !service
        .calls()
        .iter()
        .any(|a| a.first().is_some_and(|s| s == "info"))
    {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    // Do not poll completion: this covers a server success racing with window close.
    drop(w);
    assert!(network::connections().is_empty());
    assert_eq!(
        std::fs::read_dir(service.root.path().join("gvfs"))
            .unwrap()
            .count(),
        0,
        "a mount not adopted by the window must be unmounted, not leaked"
    );
    assert!(service
        .calls()
        .iter()
        .any(|a| a.get(1).is_some_and(|s| s == "-u")));
}

#[test]
fn bl1205_an_unwritable_record_rolls_back_the_mount_before_allowing_retry() {
    let service = Service::new();
    let blocked = service.root.path().join("not-a-directory");
    std::fs::write(&blocked, "file").unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", &blocked);
    let mut w = Window::new(Theme::dark(), 1.0);
    w.open("smb://nas.example/docs");
    w.click(&Act::NetworkSubmit);
    w.settle();
    let Some(ActiveDialog::Network(dialog)) = &w.model.active_dialog else {
        panic!("retry after rollback")
    };
    assert!(!dialog.busy);
    assert!(dialog.error.as_ref().unwrap().contains("Could not save"));
    assert!(network::connections().is_empty());
    assert_eq!(
        std::fs::read_dir(service.root.path().join("gvfs"))
            .unwrap()
            .count(),
        0
    );
    assert!(controls::centre_of(&Act::NetworkSubmit).is_some());
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}

#[test]
fn bl1205_scrolling_reveals_network_controls_without_covering_title_or_footer() {
    let service = Service::new();
    for i in 0..4 {
        let path = service.root.path().join(format!("bookmark-{i}"));
        std::fs::create_dir(&path).unwrap();
        crate::bookmarks::add_bookmark(&path, &format!("Bookmark {i}")).unwrap();
    }
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1.0, 1.25, 2.0] {
            let mut w = Window::new(theme.clone(), scale);
            w.frame = Renderer::new_scaled_f(1100, 720, scale);
            w.sidebar.scroll_by(i32::MIN, 720 - 56);
            w.draw();
            assert!(
                controls::centre_of(&Act::NetworkOpen).is_none(),
                "hidden controls must not remain live"
            );
            let before = w.frame.pixels().to_vec();
            assert!(w.sidebar.scroll_by(i32::MAX, 720 - 56));
            w.draw();
            let (stride, _) = w.frame.size_px();
            for y in (0..w.frame.px(28)).chain(w.frame.px(720 - 28)..w.frame.px(720)) {
                for x in 0..w.frame.px(crate::layout::sidebar_w() as i32) {
                    let i = (y as u32 * stride + x as u32) as usize;
                    assert_eq!(
                        w.frame.pixels()[i],
                        before[i],
                        "sidebar paint stays inside viewport"
                    );
                }
            }
            let controls = controls::all();
            for hit in controls
                .iter()
                .filter(|hit| hit.x < crate::layout::sidebar_w() as i32)
            {
                assert!(
                    hit.y >= 28 && hit.y + hit.h <= 720 - 28,
                    "fully visible sidebar target: {:?}",
                    hit.act
                );
            }
            assert!(controls::centre_of(&Act::NetworkOpen).is_some());
            assert_eq!(
                w.content.scroll_offset, 0,
                "sidebar wheel does not move file rows"
            );
            w.click(&Act::NetworkOpen);
            assert!(matches!(
                w.model.active_dialog,
                Some(ActiveDialog::Network(_))
            ));
            w.click(&Act::NetworkCancel);
            // Ctrl+K remains available even when the user scrolls back to Places.
            w.sidebar.scroll_by(i32::MIN, 720 - 56);
            crate::handle_key(
                &mut w.model,
                &mut w.content,
                &mut w.toolbar,
                37,
                false,
                true,
                false,
            );
            assert!(matches!(
                w.model.active_dialog,
                Some(ActiveDialog::Network(_))
            ));
            w.draw();
            if scale == 1.25 {
                let (width, height) = w.frame.size_px();
                let rgb: Vec<_> = w
                    .frame
                    .pixels()
                    .iter()
                    .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
                    .collect();
                image::save_buffer(
                    format!("/tmp/bl1205-dev-dialog-{name}.png"),
                    &rgb,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            w.click(&Act::NetworkCancel);
        }
    }
}
