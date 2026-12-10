//! BL2142 and BL2164: the real launcher on the real bar binary (against a headless compositor socket), with fixture desktop entries
//! whose commands record how they were started. Activating a tile runs the `Exec=` line with its field codes handled, from its
//! `Path=`, in a terminal for `Terminal=true`, records the app in the recents file, and reports a launch that cannot start (the
//! launcher stays up and says why); the recents survive a restart of the shell, show in order on the Recent shelf, clear to nothing,
//! and a corrupt file is ignored with a logged warning.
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
        let output = OutputConfig { name: "BL2142".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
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


/// The fixture: a recording program, a terminal that records its arguments and runs what it is given, and five entries.
fn fixture(root: &std::path::Path) {
    let (bin, apps, out, work) = (root.join("bin"), root.join("data/applications"), root.join("out"), root.join("work"));
    for d in [&bin, &apps, &out, &work] {
        std::fs::create_dir_all(d).unwrap();
    }
    let script = |name: &str, body: &str| {
        let p = bin.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    };
    // rec NAME ARGS...: writes the working directory, then one argument per line
    script("rec", &format!("n=$1; shift; {{ pwd; for a in \"$@\"; do printf '%s\\n' \"$a\"; done; }} > '{}'/\"$n\".txt", out.display()));
    // fterm: the terminal emulator: writes its own arguments, then runs the command it was given after -e
    script("fterm", &format!("{{ for a in \"$@\"; do printf '%s\\n' \"$a\"; done; }} > '{}'/terminal.txt; shift; exec \"$@\"", out.display()));
    let entry = |id: &str, extra: &str, exec: &str| {
        std::fs::write(apps.join(format!("{id}.desktop")), format!("[Desktop Entry]\nType=Application\nName={id}\nExec={exec}\n{extra}")).unwrap();
    };
    let rec = bin.join("rec");
    entry("zplain", "", &format!("{} zplain %f", rec.display()));
    entry("zurls", "", &format!("{} zurls %U --flag", rec.display()));
    entry("zpath", &format!("Path={}\n", work.display()), &format!("{} zpath", rec.display()));
    entry("zterm", "Terminal=true\n", &format!("{} zterm %f", rec.display()));
    entry("zmiss", "", "/nonexistent-bl2142/zmiss-program %f");
}

const LETTERS: [(char, u32); 26] = [
    ('a', 30), ('b', 48), ('c', 46), ('d', 32), ('e', 18), ('f', 33), ('g', 34), ('h', 35), ('i', 23), ('j', 36), ('k', 37), ('l', 38), ('m', 50),
    ('n', 49), ('o', 24), ('p', 25), ('q', 16), ('r', 19), ('s', 31), ('t', 20), ('u', 22), ('v', 47), ('w', 17), ('x', 45), ('y', 21), ('z', 44),
];

impl Live {
    fn out(&self, name: &str) -> Option<Vec<String>> {
        std::fs::read_to_string(self.root.path().join("out").join(format!("{name}.txt"))).ok().map(|t| t.lines().map(str::to_string).collect())
    }
    fn recents(&self) -> String {
        std::fs::read_to_string(self.root.path().join(".local/state/sankasi/launcher-recents")).unwrap_or_default()
    }
    /// Open the launcher, type `word`, press Return.
    fn launch(&mut self, word: &str) {
        self.open("appgrid", "sankasi-launcher");
        self.socket.focus_top_bar();
        self.settle(60);
        for c in word.chars() {
            let code = LETTERS.iter().find(|(l, _)| *l == c).unwrap().1;
            self.key(code);
            self.settle(20);
        }
        self.settle(60);
        self.key(28);
    }
    /// The launcher's Recent shelf as the bar publishes it: the names of its tiles, in order.
    fn shelf(&mut self) -> Vec<String> {
        // the bar publishes one tree: its buttons, then the open popover's rows (the Recent tiles are `Recent <name>`)
        let surfaces = self.socket.inspect_surfaces();
        match surfaces.bands.get(&self.bar) {
            Some(A11y::Tree(t)) => t["children"].as_array().map(|c| c.iter().filter_map(|n| n["name"].as_str()).filter(|n| n.starts_with("Recent ")).map(|n| n["Recent ".len()..].to_string()).collect()).unwrap_or_default(),
            _ => vec![],
        }
    }
}

/// Each test sets process-wide environment (HOME, XDG_*): one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bl2142_activating_a_tile_runs_its_exec_line_per_the_desktop_entry_specification() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    fixture(root.path());
    let mut live = Live::new_in(root);
    let work = live.root.path().join("work");
    // %f is dropped: no argument is invented for a launch that opens no file
    live.launch("zplain");
    live.wait(|l| l.out("zplain").is_some());
    live.wait(|l| !l.has("sankasi-launcher"));
    let plain = live.out("zplain").unwrap();
    assert_eq!(plain[1..], Vec::<String>::new(), "zplain %f: no argument beyond the program's own name argument: {plain:?}");
    // %U is dropped and the arguments around it stay
    live.launch("zurls");
    live.wait(|l| l.out("zurls").is_some());
    assert_eq!(live.out("zurls").unwrap()[1..], ["--flag".to_string()], "zurls %U --flag");
    live.wait(|l| !l.has("sankasi-launcher"));
    // Path= is the working directory
    live.launch("zpath");
    live.wait(|l| l.out("zpath").is_some());
    assert_eq!(live.out("zpath").unwrap()[0], work.to_string_lossy(), "Path= is the working directory");
    live.wait(|l| !l.has("sankasi-launcher"));
    // Terminal=true: the terminal emulator is started with -e and the command, which then runs
    live.launch("zterm");
    live.wait(|l| l.out("zterm").is_some() && l.out("terminal").is_some());
    let wrapper = live.out("terminal").unwrap();
    assert_eq!(wrapper[0], "-e", "the terminal gets -e: {wrapper:?}");
    assert_eq!(wrapper[1], "sh", "{wrapper:?}");
    assert!(wrapper.last().unwrap().contains("zterm"), "and the command to run: {wrapper:?}");
    live.wait(|l| !l.has("sankasi-launcher"));
    // the successful launches are in the recents, newest first, one app per line
    assert_eq!(live.recents().lines().collect::<Vec<_>>(), ["zterm", "zpath", "zurls", "zplain"], "the recents file");
    // a program that is not there: nothing runs, the launcher stays up with the reason, and the app is not a recent launch
    live.launch("zmiss");
    live.settle(600);
    assert!(live.has("sankasi-launcher"), "the launcher stays up over a launch that could not start");
    assert!(live.out("zmiss").is_none());
    let log = live.log();
    assert!(log.contains("Couldn't open zmiss") && log.contains("zmiss-program is not installed"), "the reason is reported: {log}");
    assert!(!live.recents().contains("zmiss"), "a refused launch is not recorded: {}", live.recents());
}

#[test]
fn bl2164_recents_persist_across_a_restart_in_order_clear_to_nothing_and_a_corrupt_file_is_ignored_with_a_log_line() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    fixture(root.path());
    let mut live = Live::new_in(root);
    for app in ["zplain", "zurls", "zpath"] {
        live.launch(app);
        live.wait(|l| l.out(app).is_some());
        live.wait(|l| !l.has("sankasi-launcher"));
    }
    assert_eq!(live.recents().lines().collect::<Vec<_>>(), ["zpath", "zurls", "zplain"], "the file after three launches, newest first");
    // restart the shell on the same home
    let Live { child, socket, state, root, _env, .. } = live;
    drop(child);
    drop(socket);
    drop(state);
    drop(_env);
    let mut live = Live::new_in(root);
    live.open("appgrid", "sankasi-launcher");
    live.wait(|l| !l.shelf().is_empty());
    assert_eq!(live.shelf(), ["zpath", "zurls", "zplain"], "the Recent row after the restart, in order");
    assert_eq!(live.recents().lines().collect::<Vec<_>>(), ["zpath", "zurls", "zplain"]);
    // Clear recents: the row and the file are empty
    let clear = {
        let id = live.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-launcher").map(|s| (s.id, s.geometry)).unwrap();
        let surfaces = live.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&live.bar) else { panic!("no bar tree") };
        let n = t["children"].as_array().unwrap().iter().find(|n| n["name"] == "Clear recents").expect("a Clear recents button").clone();
        (id, n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0, n["y"].as_f64().unwrap() + n["h"].as_f64().unwrap() / 2.0)
    };
    let ((id, g), x, y) = clear;
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + y, button);
    }
    live.wait(|l| l.shelf().is_empty());
    assert_eq!(live.recents(), "", "the stored list is empty");
    // a corrupt file: not text at all
    live.socket.unfocus_top_bar(&mut live.state);
    live.wait(|l| !l.has("sankasi-launcher"));
    let Live { child, socket, state, root, _env, .. } = live;
    drop(child);
    drop(socket);
    drop(state);
    drop(_env);
    let file = root.path().join(".local/state/sankasi/launcher-recents");
    std::fs::write(&file, [0xffu8, 0xfe, b'z', b'p', 0x00, 0x9f, b'\n', 0xc3]).unwrap();
    let mut live = Live::new_in(root);
    live.open("appgrid", "sankasi-launcher");
    live.settle(400);
    assert!(live.shelf().is_empty(), "the launcher starts with an empty Recent row: {:?}", live.shelf());
    let log = live.log();
    assert!(log.contains("ignoring the recents file") && log.contains("it is not text"), "a warning is logged: {log}");
    // and a text file whose lines cannot be app ids is ignored too
    live.socket.unfocus_top_bar(&mut live.state);
    live.wait(|l| !l.has("sankasi-launcher"));
    let Live { child, socket, state, root, _env, .. } = live;
    drop(child);
    drop(socket);
    drop(state);
    drop(_env);
    std::fs::write(root.path().join(".local/state/sankasi/launcher-recents"), "zplain\n$(rm -rf /)\nzurls\n").unwrap();
    let mut live = Live::new_in(root);
    live.open("appgrid", "sankasi-launcher");
    live.settle(400);
    assert!(live.shelf().is_empty(), "{:?}", live.shelf());
    assert!(live.log().contains("is not an app id"), "{}", live.log());
}
