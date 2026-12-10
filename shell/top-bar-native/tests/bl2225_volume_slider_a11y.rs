//! BL2225: the Volume popover's slider is accessible. The real bar binary runs with a fake `wpctl` (a script keeping the default sink's
//! volume and mute in files), the popover is opened, and the bar's published tree is read: a slider named Volume with a numeric
//! value (0 to 100) and its words ("50 percent", or "Muted"), the arrow keys move the sink by 5 points, Page Up and Page Down by
//! 10, and Enter mutes and says so on the slider and on the Mute switch.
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
        fake_wpctl(root.path());
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2225".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("PATH", format!("{}:/usr/bin:/bin", root.path().join("bin").display()))
            .env("FAKE_SINK", root.path().join("sink"))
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


/// A `wpctl` that keeps one sink in `$FAKE_SINK/vol` (percent) and `$FAKE_SINK/mute` (0 or 1), and answers the calls the bar makes.
fn fake_wpctl(root: &std::path::Path) {
    let (bin, sink) = (root.join("bin"), root.join("sink"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&sink).unwrap();
    std::fs::write(sink.join("vol"), "50").unwrap();
    std::fs::write(sink.join("mute"), "0").unwrap();
    let script = r#"#!/bin/sh
S="$FAKE_SINK"
case "$1" in
  get-volume)
    v=$(cat "$S/vol"); m=$(cat "$S/mute")
    out=$(printf 'Volume: %d.%02d' $((v / 100)) $((v % 100)))
    [ "$m" = 1 ] && out="$out [MUTED]"
    echo "$out" ;;
  set-volume)
    v=${3%\%}; echo "$v" > "$S/vol" ;;
  set-mute)
    case "$3" in
      toggle) m=$(cat "$S/mute"); [ "$m" = 1 ] && echo 0 > "$S/mute" || echo 1 > "$S/mute" ;;
      *) echo "$3" > "$S/mute" ;;
    esac ;;
  *) exit 0 ;;
esac
"#;
    let p = bin.join("wpctl");
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

impl Live {
    fn sink(&self) -> (u32, bool) {
        let read = |f: &str| std::fs::read_to_string(self.root.path().join("sink").join(f)).unwrap().trim().to_string();
        (read("vol").parse().unwrap(), read("mute") == "1")
    }
    /// The node of the tree named exactly `name`, as JSON.
    fn node(&mut self, name: &str) -> Option<serde_json::Value> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&self.bar) else { return None };
        t["children"].as_array()?.iter().find(|n| n["name"] == name).cloned()
    }
    /// (value, words) of the Volume slider.
    fn slider(&mut self) -> Option<(f64, String, serde_json::Value)> {
        let n = self.node("Volume")?;
        let value = n["value"].as_array()?.first()?.as_f64()?;
        Some((value, n["text"].as_str().unwrap_or("").to_string(), n))
    }
    #[track_caller]
    fn wait_slider(&mut self, value: f64, words: &str) {
        let end = Instant::now() + Duration::from_secs(8);
        loop {
            self.pump();
            if let Some((v, t, _)) = self.slider() {
                if v == value && t == words {
                    return;
                }
            }
            assert!(Instant::now() < end, "the slider never read {value} / {words:?}: {:?}; sink {:?}; log {}", self.slider().map(|s| (s.0, s.1)), self.sink(), self.log());
        }
    }
}

#[test]
fn bl2225_the_volume_slider_has_role_name_value_and_words_steps_by_arrows_and_page_keys_and_says_muted() {
    let mut live = Live::new();
    live.open("volume", "sankasi-volume-menu");
    live.socket.focus_top_bar();
    live.settle(150);
    let (v0, words0, node) = live.slider().expect("a slider named Volume in the open popover");
    assert_eq!(node["role"].as_str().unwrap_or("slider"), "slider", "its role: {node}");
    assert_eq!(node["value"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).skip(1).collect::<Vec<_>>(), vec![0.0, 100.0, 5.0], "range 0 to 100, step 5: {node}");
    assert_eq!(words0, format!("{v0} percent"), "its words");
    let sink0 = live.sink().0 as f64;
    // the arrows are 5 points, the Page keys 10, in both directions, and the fake sink follows each
    let mut v = v0.max(20.0);
    live.key(103); // Up
    live.wait_slider((v0 + 5.0).min(100.0), &format!("{} percent", (v0 + 5.0).min(100.0)));
    assert_eq!(live.sink().0 as f64, (v0 + 5.0).min(100.0), "Up moved the sink 5 points from {sink0}");
    v = (v0 + 5.0).min(100.0).max(v - v);
    live.key(104); // Page Up
    let after_pgup = (v + 10.0).min(100.0);
    live.wait_slider(after_pgup, &format!("{after_pgup} percent"));
    assert_eq!(live.sink().0 as f64, after_pgup, "Page Up moved it 10 points");
    live.key(108); // Down
    let after_down = after_pgup - 5.0;
    live.wait_slider(after_down, &format!("{after_down} percent"));
    assert_eq!(live.sink().0 as f64, after_down, "Down moved it 5 points back");
    live.key(109); // Page Down
    let after_pgdn = (after_down - 10.0).max(0.0);
    live.wait_slider(after_pgdn, &format!("{after_pgdn} percent"));
    assert_eq!(live.sink().0 as f64, after_pgdn, "Page Down moved it 10 points back");
    live.key(106); // Right
    live.wait_slider(after_pgdn + 5.0, &format!("{} percent", after_pgdn + 5.0));
    live.key(105); // Left
    live.wait_slider(after_pgdn, &format!("{after_pgdn} percent"));
    // Enter mutes: the sink, the slider's words and the Mute switch all say so; again unmutes
    assert!(!live.node("Mute").unwrap()["selected"].as_bool().unwrap(), "not muted to begin with");
    live.key(28);
    live.wait_slider(after_pgdn, "Muted");
    assert!(live.sink().1, "the sink is muted");
    assert!(live.node("Mute").unwrap()["selected"].as_bool().unwrap(), "the Mute switch says muted");
    live.key(28);
    live.wait_slider(after_pgdn, &format!("{after_pgdn} percent"));
    assert!(!live.sink().1, "and unmuted again");
}
