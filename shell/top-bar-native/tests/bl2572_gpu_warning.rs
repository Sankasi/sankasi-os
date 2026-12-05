//! BL2572: the real top bar draws the GPU fallback warning while the compositor reports it in `$XDG_RUNTIME_DIR/sankasi/gpu-degraded` (the file the bar
//! polls; this test writes it as the compositor does): the triangle icon in `danger`, the statement and the Troubleshoot link in `text_link_on_glass`, as
//! the item immediately left of the notification bell, in the bar's own committed pixels (docs/design/sysui-gpu-hotplug-storage.md section 1).
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
            match old {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}
struct Live {
    _child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    _env: Environment,
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
        let env = Environment(
            ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2572".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { _child: Process(child), socket, state, root, bar: ShellSurfaceId(0), _env: env };
        let mut bar = None;
        live.wait(|l| {
            bar = l.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id);
            bar.is_some() && l.target("user").is_some()
        });
        live.bar = bar.unwrap();
        live.settle(1500);
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(3));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    #[track_caller]
    fn wait(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed at {}: {}", std::panic::Location::caller(), self.log());
        }
    }
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
        }
    }
    /// (x, width) of the bar element of this kind, from the layout the bar publishes.
    fn element(&self, kind: &str) -> Option<(f64, f64)> {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).ok()?).ok()?;
        let e = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some((e["x"].as_f64()?, e["w"].as_f64()?))
    }
    fn target(&self, kind: &str) -> Option<f64> {
        self.element(kind).map(|(x, w)| x + w / 2.0)
    }
    /// The committed bar pixels inside the box (x, w) over the bar's height that are within `tol` of colour `c` (each channel): how many columns have one.
    fn columns_of(&self, x: f64, w: f64, c: [u8; 3], tol: i32) -> Vec<u32> {
        let cb = self.state.shell_surfaces[&self.bar].client_pixels.as_ref().unwrap();
        let scale = cb.scale.max(1) as f64;
        let (x0, x1) = ((x * scale) as u32, ((x + w) * scale) as u32);
        (x0..x1.min(cb.width))
            .filter(|col| {
                (0..cb.height.min((28.0 * scale) as u32)).any(|row| {
                    let i = ((row * cb.width + col) * 4) as usize;
                    (0..3).all(|k| (cb.pixels[i + k] as i32 - c[k] as i32).abs() <= tol) && cb.pixels[i + 3] > 200
                })
            })
            .collect()
    }
    fn degrade(&mut self, reason: &str) {
        std::fs::write(self.root.path().join("run/sankasi/gpu-degraded"), reason).unwrap();
    }
}

fn token(name: &str, mode: &str) -> [u8; 3] {
    let t = sankasi_ui::theme::tokens();
    let theme = if mode == "dark" { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    match name {
        "danger" => theme.danger,
        "text_primary" => theme.fg,
        _ => t["text_roles"][mode][name].as_str().and_then(sankasi_ui::theme::hex).unwrap(),
    }
}

#[test]
fn bl2572_the_bar_frame_shows_the_warning_icon_statement_and_link_left_of_the_bell_and_nothing_when_the_gpu_works() {
    let mut live = Live::new();
    assert!(live.element("gpuwarning").is_none(), "a working GPU: no warning");
    live.degrade("GPU composition failed: eglMakeCurrent");
    live.wait(|l| l.element("gpuwarning").is_some());
    live.settle(400);
    let (x, w) = live.element("gpuwarning").expect("the warning is in the bar's layout");
    let (bx, bw) = live.element("notifications").expect("the bell");
    // BL4395: 32 px hit targets and 8 px group gap replaced the prior 28/4 px values.
    assert!((x + w + 8.0 - bx).abs() <= 1.0, "immediately left of the bell with an 8 px gap: warning {x}+{w}, bell at {bx}+{bw}");
    assert!(w >= 32.0 + 8.0 + 100.0 && w <= 32.0 + 8.0 + 480.0 + 1.0, "an icon, a gap and at most 480 px of text: {w}");
    // the committed pixels: the icon in `danger` inside its 28 px target, the statement in the text colour, the link in text_link_on_glass
    let danger = token("danger", "dark");
    let icon = live.columns_of(x, 28.0, danger, 40);
    assert!(icon.len() >= 12, "the triangle is drawn in danger: {} columns of {danger:?} in {x}..{}", icon.len(), x + 28.0);
    let link = token("text_link_on_glass", "dark");
    let link_cols = live.columns_of(x + 32.0, w - 32.0, link, 40);
    assert!(link_cols.len() >= 20, "the Troubleshoot link is drawn in text_link_on_glass: {} columns of {link:?}", link_cols.len());
    let first_link = *link_cols.first().unwrap() as f64;
    assert!(first_link > x + 32.0 + 150.0, "the link follows the statement: first link column {first_link}, item at {x}");
    let primary = token("text_primary", "dark");
    let statement = live.columns_of(x + 32.0, first_link - x - 32.0, primary, 60);
    assert!(statement.len() >= 60, "the statement is drawn in text_primary: {} columns", statement.len());
    // the idle recording placeholder gives way to it and nothing else moved: the clock is anchored
    let (clock_x, _) = live.element("datetime").expect("the clock");
    // the GPU recovers (or the session restarts): the file is empty and the item leaves
    live.degrade("");
    live.wait(|l| l.element("gpuwarning").is_none());
    live.settle(400);
    assert_eq!(live.element("datetime").unwrap().0, clock_x, "the clock never moved");
    assert!(live.columns_of(x, 28.0, danger, 40).is_empty(), "the icon is gone from the frame");
}

#[test]
fn bl2572_the_link_opens_the_local_troubleshooting_page_and_the_page_ships() {
    assert_eq!(sankasi_top_bar_native::activation::TROUBLESHOOTING_PAGE, "/usr/share/doc/sankasi-os/troubleshooting-graphics.md");
    // a fake xdg-open records what the link hands the default handler
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("opened");
    let script = dir.path().join("xdg-open");
    std::fs::write(&script, format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", log.display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{path}", dir.path().display()));
    sankasi_top_bar_native::activation::open_troubleshooting();
    let end = Instant::now() + Duration::from_secs(5);
    while !log.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::env::set_var("PATH", path);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "/usr/share/doc/sankasi-os/troubleshooting-graphics.md");
    // the page is in the repo, copied to that path by the package build, and says what the fallback is, how to check the driver and how to report it
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/doc/troubleshooting-graphics.md")).unwrap();
    for needle in ["Graphics acceleration unavailable", "Check the driver", "Report it", "lspci", "journalctl"] {
        assert!(page.contains(needle), "the page covers {needle:?}");
    }
    let build = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/build-unified-deb.sh")).unwrap();
    assert!(build.contains("usr/share/doc/sankasi-os/troubleshooting-graphics.md"), "the package build installs the page");
}
