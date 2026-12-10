//! BL2149: every bar popover on the real bar binary is dismissed by Escape and by a click outside it with the 80 ms close token (not
//! instantly, not slowly), the keyboard focus is where it should be afterwards (Escape: on the button that opened it; an outside
//! click: nowhere, the pointer drove it), and the next opening starts from the closed state with nothing left over. The bar runs
//! with motion on, so the close is the real 80 ms fade; "focused" is the `focused` flag of the bar's published accessibility node.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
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
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":false,"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2149".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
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


/// The shell's close token for a popover: the registry's press/close 80 ms.
const CLOSE_MS: u128 = 80;

impl Live {
    /// Time from `trigger` until the popover's surface is gone (ms), the longest gap between two of its frames while it closed (ms:
    /// what one frame costs in this build) and how many frames it drew.
    #[track_caller]
    fn dismiss_ms(&mut self, ns: &str, trigger: impl FnOnce(&mut Self)) -> (u128, u128, usize) {
        let seq = |l: &Self| l.state.shell_surfaces.values().find(|s| s.namespace == ns).map(|s| s.buffer_seq);
        let t0 = Instant::now();
        let mut last_seq = seq(self);
        let (mut last_t, mut max_gap, mut frames) = (t0, 0u128, 0usize);
        trigger(self);
        let end = t0 + Duration::from_secs(5);
        loop {
            self.pump();
            if !self.has(ns) {
                // the gap to the removal is a frame's cost too (the last frame is drawn, then the surface goes)
                max_gap = max_gap.max(last_t.elapsed().as_millis());
                return (t0.elapsed().as_millis(), max_gap, frames);
            }
            let now_seq = seq(self);
            if now_seq != last_seq {
                max_gap = max_gap.max(last_t.elapsed().as_millis());
                last_t = Instant::now();
                last_seq = now_seq;
                frames += 1;
            }
            assert!(Instant::now() < end, "{ns} was never dismissed: {}", self.log());
        }
    }
    /// The popup's published nodes that claim focus or selection (a fresh popover has none).
    fn popup_marks(&mut self, ns: &str) -> Vec<String> {
        let Some(id) = self.state.shell_surfaces.values().find(|s| s.namespace == ns).map(|s| s.id) else { return vec![] };
        let surfaces = self.socket.inspect_surfaces();
        match surfaces.bands.get(&id) {
            Some(A11y::Tree(t)) => t["children"]
                .as_array()
                .map(|c| c.iter().filter(|n| n["focused"] == true || n["selected"] == true).map(|n| n["name"].as_str().unwrap_or("?").to_string()).collect())
                .unwrap_or_default(),
            _ => vec![],
        }
    }
}

#[test]
fn bl2149_each_popover_is_dismissed_by_escape_and_by_an_outside_click_in_80_ms_and_reopens_clean() {
    let mut live = Live::new();
    let mut observed: Vec<String> = Vec::new();
    for (kind, ns) in POPOVERS {
        for method in ["escape", "outside click"] {
            let name = live.open(kind, ns);
            assert_eq!(live.state.shell_surfaces.values().filter(|s| s.namespace == ns).count(), 1, "{kind}: one popover surface");
            let (ms, gap, frames) = if method == "escape" {
                // the bar holds the keyboard, as when the popover was opened from the keyboard; Escape is the compositor's DG2 key
                live.socket.focus_top_bar();
                live.settle(60);
                live.dismiss_ms(ns, |l| l.socket.unfocus_top_bar(&mut l.state))
            } else {
                live.dismiss_ms(ns, |l| l.socket.send_pointer_button(0x110, true, 900.0, 700.0, None, &mut l.state))
            };
            if method != "escape" {
                live.socket.send_pointer_button(0x110, false, 900.0, 700.0, None, &mut live.state);
            }
            observed.push(format!("{kind}/{method}: {ms} ms, {frames} frames, longest frame gap {gap} ms"));
            if method == "escape" {
                // the keyboard stays with the bar, on the button that opened it
                live.wait_focused(&name);
                live.socket.unfocus_top_bar(&mut live.state);
                live.wait(|l| l.focused().is_empty());
            } else {
                live.settle(60);
                assert!(live.focused().is_empty(), "{kind}: an outside click leaves no keyboard focus ring on the bar: {:?}", live.focused_names());
            }
            // the next opening starts from the closed state: nothing selected or focused inside it, and no other popover open
            let again = live.open(kind, ns);
            assert_eq!(again, name, "{kind}: the same button opens it again");
            assert_eq!(live.popup_marks(ns), Vec::<String>::new(), "{kind} after {method}: the reopened popover carries no leftover selection");
            let open: Vec<&str> = POPOVERS.iter().map(|(_, n)| *n).filter(|n| live.has(n)).collect();
            assert_eq!(open, [ns], "{kind} after {method}: only this popover is open");
            live.socket.unfocus_top_bar(&mut live.state);
            live.wait(|l| !l.has(ns));
            live.settle(100);
        }
    }
    eprintln!("BL2149 dismissal times: {observed:#?}");
    // The close is time-based (80 ms from the moment it starts), but each frame of it is drawn by a debug build on the CPU, so the
    // surface goes at the first frame after 80 ms: the bound is the token plus what two frames cost here (measured in this run) and a
    // fixed allowance for the key or click to arrive. Not instant: at least 60 ms. The exact 80 ms is measured on the release build.
    let slow: Vec<&String> = observed
        .iter()
        .filter(|o| {
            let num = |after: &str, upto: &str| -> u128 { o.split(after).nth(1).unwrap().split(upto).next().unwrap().trim().parse().unwrap() };
            let ms = num(": ", " ms,");
            let gap = num("longest frame gap ", " ms");
            !(CLOSE_MS - 20..=CLOSE_MS + 2 * gap + 120).contains(&ms)
        })
        .collect();
    assert!(slow.is_empty(), "dismissed outside 60 ms ..= 80 ms + two frames + 120 ms: {slow:#?}");
}
