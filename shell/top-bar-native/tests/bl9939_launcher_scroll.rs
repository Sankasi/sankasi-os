//! BL9939 (design review 15 Dec: "I need to see all apps by scrolling"): the real bar binary with 60 fixture apps: the wheel brings the last app
//! into the launcher and a click there starts it; opened again the grid is back at the first app; the keys reach the last app and
//! Return starts it.
#![allow(dead_code)]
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
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    _env: Environment,
}
impl Live {
    fn new() -> Self {
        Self::new_in(tempfile::tempdir().unwrap())
    }
    fn new_in(root: tempfile::TempDir) -> Self {
        let runtime = root.path().join("run");
        let _ = std::fs::remove_dir_all(&runtime);
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "XDG_DATA_HOME", "XDG_DATA_DIRS"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let (data, bin) = (root.path().join("data"), root.path().join("bin"));
        std::env::set_var("XDG_DATA_HOME", &data);
        std::env::set_var("XDG_DATA_DIRS", &data);
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2166".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("XDG_DATA_HOME", &data)
            .env("XDG_DATA_DIRS", &data)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("SANKASI_TERMINAL", bin.join("fterm"))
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
            bar.is_some() && l.target("appgrid").is_some()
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
        tree["children"].as_array().unwrap().iter().filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0).map(|n| n["name"].as_str().unwrap_or("").to_string()).collect()
    }
    /// The bar's buttons that the accessibility tree marks focused: their centre x.
    fn focused(&mut self) -> Vec<f64> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = surfaces.bands.get(&self.bar) else { return vec![] };
        tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["focused"] == true && n["y"].as_f64().unwrap_or(0.0) < 28.0)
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


/// 60 apps, each writing its name to `started`.
fn fixture(root: &std::path::Path) {
    let (apps, bin) = (root.join("data/applications"), root.join("bin"));
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let rec = bin.join("rec");
    std::fs::write(&rec, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", root.join("started").display())).unwrap();
    std::fs::set_permissions(&rec, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    for i in 1..=60 {
        std::fs::write(apps.join(format!("fake-{i:02}.desktop")), format!("[Desktop Entry]\nType=Application\nName=Fake {i:02}\nExec={} fake-{i:02}\n", rec.display())).unwrap();
    }
}

impl Live {
    /// The tile named `name` in the bar's published tree: (x, y, w, h), launcher-local, where the scroll has it.
    fn tile(&mut self, name: &str) -> Option<(f64, f64, f64, f64)> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&self.bar) else { return None };
        let n = t["children"].as_array()?.iter().find(|n| n["name"] == name)?.clone();
        Some((n["x"].as_f64()?, n["y"].as_f64()?, n["w"].as_f64()?, n["h"].as_f64()?))
    }
    fn launcher(&self) -> (ShellSurfaceId, sankasi_compositor::state::Rect) {
        let s = self.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-launcher").expect("the launcher is open");
        (s.id, s.geometry)
    }
    fn started(&self) -> String {
        std::fs::read_to_string(self.root.path().join("started")).unwrap_or_default()
    }
}

#[test]
fn bl9939_sixty_apps_the_last_is_reached_by_the_wheel_and_by_the_keys() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path());
    let mut live = Live::new_in(root);
    live.open("appgrid", "sankasi-launcher");
    live.wait(|l| l.tile("Fake 01").is_some() && l.tile("Fake 60").is_some());
    let (first, below) = (live.tile("Fake 01").unwrap(), live.tile("Fake 60").unwrap());
    let (id, geo) = live.launcher();
    let bottom = live.target_bottom(geo.height as f64);
    let off = |t: (f64, f64, f64, f64), f: (f64, f64, f64, f64)| t.1 - f.1;
    assert!(off(below, first) > bottom, "the last app starts below the launcher's edge");
    // the wheel, over the middle of the grid
    let (mx, my) = (geo.x as f64 + geo.width as f64 / 2.0, geo.y as f64 + 220.0);
    let notch = sankasi_compositor::state::ScrollEvent { source: sankasi_compositor::state::ScrollSource::Wheel, v: Some(15.0), h: None, v120: Some(120), h120: None };
    for _ in 0..12 {
        live.socket.send_axis_to_layer(id, (geo.x, geo.y), mx, my, &notch);
        live.settle(40);
    }
    live.wait(|l| l.tile("Fake 60").is_some_and(|t| off(t, first) + t.3 < bottom));
    let t = live.tile("Fake 60").unwrap();
    // the tree is in the bar's coordinates or the launcher's: the first tile stands at (16, 64) in the launcher
    let (cx, cy) = (geo.x as f64 + 16.0 + (t.0 - first.0) + t.2 / 2.0, geo.y as f64 + 64.0 + off(t, first) + t.3 / 2.0);
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(id, (geo.x, geo.y), cx, cy, button);
    }
    live.wait(|l| l.started() == "fake-60\n");
    live.wait(|l| !l.has("sankasi-launcher"));

    // opened again: back at the top
    live.open("appgrid", "sankasi-launcher");
    live.wait(|l| l.tile("Fake 01").is_some());
    assert_eq!(live.tile("Fake 01").unwrap().1, first.1, "the grid opens at the first app");
    // the keys: a row at a time down to the last app
    live.socket.focus_top_bar();
    live.settle(60);
    for _ in 0..9 {
        live.key(108);
        live.settle(30);
    }
    live.wait(|l| l.tile("Fake 60").is_some_and(|t| off(t, first) + t.3 < bottom));
    live.key(28);
    live.wait(|l| l.started() == "fake-60\nfake-60\n");
}

impl Live {
    /// How far under the first tile's top the grid is seen: to the footer row (52 px) of a launcher `h` tall.
    fn target_bottom(&self, h: f64) -> f64 {
        h - 52.0 - 64.0
    }
}
