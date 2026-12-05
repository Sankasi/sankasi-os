//! BL1880: closing a bar popover with Escape, or cancelling the Switch User confirmation, returns the keyboard focus to the bar
//! button that opened it. The real bar binary against a headless compositor socket; "focused" is the `focused` flag of the bar's
//! published accessibility node for that button.
use sankasi_compositor::{
    backend::Presented,
    inspect::A11y,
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
/// The tests of this binary set process-wide variables (HOME, XDG_RUNTIME_DIR, ...) and each binds its own socket under
/// them, so two at once see each other's directory ("belongs to a running compositor"): the environment is held by one
/// test at a time, for as long as its `Environment` lives (the lock is taken before the old values are read).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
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
    child: Process,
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
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(env_lock(), ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL1880".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { child: Process(child), socket, state, root, bar: ShellSurfaceId(0), _env: env };
        let mut bar = None;
        live.wait(|l| {
            bar = l.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id);
            bar.is_some() && l.target("user").is_some()
        });
        live.bar = bar.unwrap();
        // the bar settles its layout in the first seconds (a status item arrives, the buttons shift): let it, so a click lands where
        // the layout file says
        let mut last = (live.target("volume"), Instant::now());
        live.wait(|l| {
            let now = l.target("volume");
            if now != last.0 {
                last = (now, Instant::now());
            }
            last.1.elapsed() > Duration::from_millis(1500)
        });
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        assert!(self.child.0.try_wait().unwrap().is_none(), "bar exited: {}", self.log());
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
    /// Centre x of the bar button of this kind, from the layout the bar publishes.
    fn target(&self, kind: &str) -> Option<f64> {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).ok()?).ok()?;
        let e = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some(e["x"].as_f64()? + e["w"].as_f64()? / 2.0)
    }
    fn has(&self, ns: &str) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == ns)
    }
    /// The name of the bar button under bar-x  in the published tree (what it is, whatever the layout does next).
    fn name_at(&mut self, x: f64) -> Option<String> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return None };
        tree["children"].as_array().unwrap().iter().find(|n| n["y"].as_f64().unwrap_or(99.0) < 28.0 && n["x"].as_f64().unwrap() <= x && x < n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap()).map(|n| n["name"].as_str().unwrap_or("").to_string())
    }
    /// The names of the bar's buttons that the accessibility tree marks focused.
    fn focused_names(&mut self) -> Vec<String> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return vec![] };
        tree["children"].as_array().unwrap().iter().filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0 && n["key"].as_str().is_some_and(|k| k.starts_with("bar-"))).map(|n| n["name"].as_str().unwrap_or("").to_string()).collect()
    }
    /// The bar's buttons that the accessibility tree marks focused: their centre x. (BL2166: the open popover's own nodes share the
    /// tree in popover coordinates, and the launcher's search field is rightly focused in it: only `bar-` nodes are the bar's buttons.)
    fn focused(&mut self) -> Vec<f64> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return vec![] };
        tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0 && n["key"].as_str().is_some_and(|k| k.starts_with("bar-")))
            .map(|n| n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0)
            .collect()
    }
    /// Wait until exactly the button named  is the focused one (found by name: the bar may reflow while a popover is open).
    #[track_caller]
    fn wait_focused(&mut self, name: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            self.pump();
            let f = self.focused_names();
            if f == [name.to_string()] {
                return;
            }
            let dump: Vec<String> = {
                let surfaces = self.socket.inspect_surfaces();
                match surfaces.bands.get(&self.bar) {
                    Some(A11y::Tree(t)) => t["children"].as_array().unwrap().iter().map(|n| format!("{}@{}{}", n["name"].as_str().unwrap_or(""), n["x"], if n["focused"] == true { "*" } else { "" })).collect(),
                    _ => vec![],
                }
            };
            assert!(Instant::now() < end, "focused {f:?}, wanted {name:?}; tree: {dump:?}; log: {:?}", self.log().lines().filter(|l| l.contains("BL1880") || l.contains("popup")).collect::<Vec<_>>());
        }
    }
    fn click_bar(&mut self, x: f64) {
        let bar = self.bar;
        for button in [None, Some((0x110, true)), Some((0x110, false))] {
            self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, button);
        }
    }
    fn key(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }
    fn open(&mut self, kind: &str, ns: &str) -> String {
        // the bar can reflow just as the click lands (a status item arriving): the button is looked up again and clicked again
        for attempt in 0..6 {
            let x = self.target(kind).unwrap_or_else(|| panic!("no {kind} in the layout"));
            let name = self.name_at(x).unwrap_or_default();
            self.click_bar(x);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                self.pump();
                if self.state.shell_surfaces.values().any(|s| s.namespace == ns && s.client_pixels.is_some()) {
                    self.settle(60);
                    return name;
                }
            }
            // a click that toggled something else open: close it before trying again
            self.socket.unfocus_top_bar(&mut self.state);
            self.settle(100);
            assert!(attempt < 5, "{kind}: the popover {ns} never opened: {}", self.log());
        }
        unreachable!()
    }
}

const POPOVERS: [(&str, &str); 8] = [
    ("appgrid", "sankasi-launcher"),
    ("wifi", "sankasi-wifi-menu"),
    ("volume", "sankasi-volume-menu"),
    ("notifications", "sankasi-notifications"),
    ("controlcenter", "sankasi-control-centre"),
    ("datetime", "sankasi-calendar"),
    ("power", "sankasi-battery-menu"),
    ("user", "sankasi-user-menu"),
];

#[test]
fn bl1880_escape_on_each_bar_popover_leaves_the_keyboard_focus_on_the_button_that_opened_it() {
    let mut live = Live::new();
    for (kind, ns) in POPOVERS {
        let name = live.open(kind, ns);
        assert!(live.focused().is_empty(), "{kind}: nothing in the bar is focused while the pointer drives it");
        // the bar holds the keyboard (as when a popover was opened from the keyboard); Escape is the compositor's DG2 key: it closes
        // the popover and keeps the keyboard on the bar
        live.socket.focus_top_bar();
        live.settle(60);
        live.socket.unfocus_top_bar(&mut live.state);
        live.wait(|l| !l.has(ns));
        // the bar may reflow while the popover is open (a status item comes or goes): the button is found by what it is
        live.wait_focused(&name);
        // a second Escape, with no popover open, gives the keys back
        live.socket.unfocus_top_bar(&mut live.state);
        live.wait(|l| l.focused().is_empty());
    }
}

#[test]
fn bl1880_a_cancelled_switch_user_confirmation_returns_the_focus_to_the_account_button() {
    let mut live = Live::new();
    let name = live.open("user", "sankasi-user-menu");
    live.socket.focus_top_bar();
    live.settle(60);
    // Down to Switch User, Enter asks (no compositor dialog in this test: the bar's own Confirm / Cancel view stands in, Cancel is
    // selected), Enter again is Cancel
    live.key(108);
    live.key(28);
    live.settle(150);
    assert!(live.has("sankasi-user-menu"), "the popover is still up showing the question");
    live.key(28);
    live.wait(|l| !l.has("sankasi-user-menu"));
    live.wait_focused(&name);
}

/// Escape arrives at the bar itself when a pointer-opened popover holds the keyboard (a press inside it gave it the keys).
#[test]
fn bl1880_escape_the_popover_itself_receives_also_focuses_the_opening_button() {
    let mut live = Live::new();
    for (kind, ns) in [("wifi", "sankasi-wifi-menu"), ("power", "sankasi-battery-menu")] {
        let name = live.open(kind, ns);
        let (id, g) = {
            let s = live.state.shell_surfaces.values().find(|s| s.namespace == ns).unwrap();
            (s.id, s.geometry)
        };
        // a press on the popover's edge padding: it takes the keyboard and activates nothing
        for button in [None, Some((0x110, true)), Some((0x110, false))] {
            live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + 2.0, g.y as f64 + 2.0, button);
        }
        live.settle(80);
        live.key(1);
        live.wait(|l| !l.has(ns));
        live.wait_focused(&name);
        // the bar asked the compositor (launch socket `focus-bar`, absent here) to keep the keyboard on it: the main loop does this
        live.socket.focus_top_bar();
        live.settle(60);
        live.socket.unfocus_top_bar(&mut live.state);
        live.wait(|l| l.focused().is_empty());
    }
}
