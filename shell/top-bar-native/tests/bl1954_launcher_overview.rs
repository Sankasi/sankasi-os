//! BL1954: the launcher and the overview do not stack. The real bar opens its launcher; the compositor's overview opening closes it in
//! the same frame (the main loop's dismissal, run here exactly as main.rs runs it); opening the launcher from the overview closes the
//! overview. Only the surviving surface has the keyboard.
use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
    input::{CollectedEvent, InputSeat},
    shell::overview,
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
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.0 {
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
    _env: Environment,
}

impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#).unwrap();
        let output = OutputConfig { name: "BL1954".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self { _child: Process(child), socket, state, root, _env: env }
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        // main.rs: "the overview opened: the launcher and the other bar popovers close"
        if std::mem::take(&mut self.state.pending_dismiss_bar_popovers) {
            self.socket.dismiss_bar_popovers(&self.state);
        }
        std::thread::sleep(Duration::from_millis(3));
    }

    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "not observed at {}: {}", std::panic::Location::caller(), std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default());
        }
    }

    fn bar(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id)
    }

    fn launcher_mapped(&self) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == "sankasi-launcher" && s.client_pixels.is_some() && s.visible)
    }

    fn click_apps(&mut self) {
        let mut x = None;
        self.wait(|l| {
            let Some(bar) = l.bar() else { return false };
            let trees = l.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return false };
            x = tree["children"].as_array().unwrap().iter().find(|n| n["name"].as_str().is_some_and(|s| s.starts_with("Apps"))).map(|n| n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0);
            x.is_some()
        });
        let bar = self.bar().unwrap();
        let x = x.unwrap();
        self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, None);
        for down in [true, false] {
            self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, Some((0x110, down)));
        }
    }
}

fn key(keycode: u32, pressed: bool) -> CollectedEvent {
    CollectedEvent::KeyboardKey { keycode, pressed }
}

#[test]
fn bl1954_the_overview_closes_the_launcher_in_the_same_frame_and_the_launcher_closes_the_overview() {
    let mut live = Live::new();
    live.wait(|l| l.bar().is_some());
    for _ in 0..40 {
        live.pump();
    }

    // 1. the launcher is open; the overview opens: the launcher unmaps in the very frame the overview maps
    live.click_apps();
    live.wait(|l| l.launcher_mapped());
    assert!(live.socket.has_top_bar_keyboard(), "the launcher's search field has the keyboard");
    assert!(!overview::is_open(&live.state));
    overview::open(&mut live.state);
    assert!(overview::is_open(&live.state), "the overview maps");
    live.pump(); // one frame: the dismissal reaches the bar
    live.pump();
    assert!(overview::is_open(&live.state));
    live.wait(|l| !l.launcher_mapped());
    assert!(overview::is_open(&live.state), "the overview stayed up while the launcher closed");
    // the overview owns the search field: typing goes to its query
    let mut seat = InputSeat::new_test(1280, 720);
    seat.device_events(vec![key(30, true), key(30, false)], &mut live.state);
    assert_eq!(live.state.overview.as_ref().map(|o| o.query.as_str()), Some("a"), "typed text lands in the overview's search field");

    // 2. in reverse: the overview is open and the launcher opens: the overview closes
    live.click_apps();
    live.wait(|l| l.launcher_mapped());
    assert!(!overview::is_open(&live.state), "opening the launcher from the overview closes the overview");
    assert!(live.socket.has_top_bar_keyboard(), "and the launcher's search field has the keyboard");
}
