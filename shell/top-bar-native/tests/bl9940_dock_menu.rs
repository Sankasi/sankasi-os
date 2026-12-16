//! BL9940: the Dock-style menu of the bar's app icons through the real bar process: a right click opens it, Keep in Bar and Remove from
//! Bar change the icons and desktop.json, Open starts the app, the window rows and Quit act on its windows, and the "+N" list's rows
//! have the same menu.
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

const NS: &str = "sankasi-app-windows";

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
            if let Some(value) = old { std::env::set_var(key, value); } else { std::env::remove_var(key); }
        }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
}
impl Live {
    fn new(pins: usize, apps_n: usize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_CONFIG_DIRS", "SANKASI_NO_XWAYLAND"]
                .into_iter().map(|key| (key, sankasi_env::var_os(key))).collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_CONFIG_DIRS", root.path().join("etc-xdg"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        // Files, for the bar: it writes down what it was asked to show
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::write(bin.join("sankasi-files"), format!("#!/bin/sh\nprintf '%s' \"$1\" > {0}/shown.tmp && mv {0}/shown.tmp {0}/shown\n", root.path().display())).unwrap();
        std::fs::set_permissions(bin.join("sankasi-files"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        let pins: Vec<String> = (0..pins).map(|i| format!("bl9940app{i:03}")).collect();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({"theme_mode": "dark", "reduce_motion": true, "theme": {"reduce_motion": true}, "pinned_apps": pins}).to_string(),
        ).unwrap();
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        let apps = root.path().join("data/applications");
        std::fs::create_dir_all(&apps).unwrap();
        for i in 0..apps_n {
            std::fs::write(
                apps.join(format!("bl9940app{i:03}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName=BL9940 App {i:03}\nExec=touch {}/launched-{i:03}\nCategories=System;\n", root.path().display()),
            ).unwrap();
        }
        let output = OutputConfig { name: "BL9940".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "info")
            .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn().unwrap();
        Self { child: Process(child), socket, state, root, _env: env }
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        assert!(self.child.0.try_wait().unwrap().is_none(), "bar exited: {}", self.log());
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    fn wait(&mut self, what: &str, mut predicate: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if predicate(self) { return; }
            assert!(Instant::now() < end, "not observed: {what}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end { self.pump(); std::thread::sleep(Duration::from_millis(3)); }
    }
    fn bar(&mut self) -> ShellSurfaceId {
        self.wait("bar pixels", |l| l.state.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()));
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar).unwrap().id
    }
    fn popup(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.values().find(|s| s.namespace == NS && s.client_pixels.is_some()).map(|s| s.id)
    }
    fn launched(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.root.path()).unwrap().filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("launched-")).collect();
        v.sort();
        v
    }
    /// (x, w) of every a11y node of the bar whose name satisfies `pred`.
    fn bar_nodes(&mut self, bar: ShellSurfaceId, pred: impl Fn(&str) -> bool) -> Vec<(f64, f64)> {
        let mut out = vec![];
        if let Some(A11y::Tree(tree)) = self.socket.inspect_surfaces().bands.get(&bar) {
            for n in tree["children"].as_array().unwrap() {
                if pred(n["name"].as_str().unwrap_or("")) {
                    out.push((n["x"].as_f64().unwrap(), n["w"].as_f64().unwrap()));
                }
            }
        }
        out
    }
    fn press(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }
    fn popup_px(&self) -> Option<(ShellSurfaceId, i32, i32)> {
        self.popup().map(|id| { let g = self.state.shell_surfaces[&id].geometry; (id, g.x, g.y) })
    }
    fn pins(&self) -> Vec<String> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join(".config/sankasi/desktop.json")).unwrap()).unwrap();
        assert_eq!(v["theme_mode"], "dark", "the other settings are kept");
        v["pinned_apps"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
    }
    fn click(&mut self, id: ShellSurfaceId, at: (i32, i32), x: f64, y: f64, button: u32) {
        for b in [None, Some((button, true)), Some((button, false))] {
            self.socket.send_pointer_to_layer(id, at, x, y, b);
        }
    }
    /// The menu's rows in the published tree: (name, x, y, w, h).
    fn rows(&mut self, bar: ShellSurfaceId) -> Vec<(String, f64, f64)> {
        let surfaces = self.socket.inspect_surfaces();
        let Some(A11y::Tree(t)) = surfaces.bands.get(&bar) else { return vec![] };
        t["children"].as_array().unwrap().iter().filter(|n| n["key"].as_str().is_some_and(|k| k.starts_with("popup-")))
            .map(|n| (n["name"].as_str().unwrap_or("").to_string(), n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0, n["y"].as_f64().unwrap() + n["h"].as_f64().unwrap() / 2.0)).collect()
    }
    /// Right click the bar item whose name contains `name`; the menu's row names.
    fn menu(&mut self, bar: ShellSurfaceId, name: &str) -> Vec<String> {
        let mut item = vec![];
        self.wait(name, |l| { item = l.bar_nodes(bar, |n| n.contains(name)); !item.is_empty() });
        self.click(bar, (0, 0), item[0].0 + item[0].1 / 2.0, 14.0, 0x111);
        self.wait("the icon's menu", |l| l.popup().is_some() && !l.rows(bar).is_empty());
        self.settle(200);
        self.rows(bar).into_iter().map(|r| r.0).collect()
    }
    /// Click the row `name` of the open menu, at the place the layout of 30 px rows gives it.
    fn choose(&mut self, bar: ShellSurfaceId, name: &str) {
        let y = self.rows(bar).into_iter().find(|r| r.0 == name).unwrap_or_else(|| panic!("no row {name}")).2;
        let (id, x, top) = self.popup_px().unwrap();
        // the tree is in the bar's coordinates when its rows lie under the bar, else in the popover's
        let y = if y > top as f64 && self.rows(bar)[0].2 > top as f64 { y } else { y + top as f64 };
        self.click(id, (x, top), x as f64 + 100.0, y, 0x110);
        self.wait("the menu closed", |l| l.popup().is_none());
    }
}

/// Each test sets process-wide environment: one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bl9940_keep_in_bar_remove_open_and_quit_from_the_icons_menu() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(2, 3);
    let bar = live.bar();
    live.settle(1500);

    // an app that is kept and not running: Open, Remove from Bar
    assert_eq!(live.menu(bar, "BL9940 App 000"), ["Open", "Remove from Bar", "Open at Login", "Show in Files"]);
    // nothing is chosen yet: Return does nothing, Down takes the first row
    live.press(28);
    live.settle(150);
    assert!(live.popup().is_some() && live.launched().is_empty());
    live.press(108);
    live.settle(50);
    live.press(28);
    live.wait("Open started the app", |l| l.launched() == ["launched-000"]);
    live.wait("the menu closed", |l| l.popup().is_none());
    assert_eq!(live.menu(bar, "BL9940 App 000"), ["Open", "Remove from Bar", "Open at Login", "Show in Files"]);
    live.choose(bar, "Remove from Bar");
    live.wait("the icon left", |l| l.bar_nodes(bar, |n| n.contains("App 000")).is_empty());
    assert_eq!(live.pins(), ["bl9940app001"]);

    // a running app that is not kept: its window, Keep in Bar unchecked; keeping it adds the pin, and the icon outlives the window
    let win = sankasi_compositor::state::WindowId(77);
    sankasi_compositor::windows::add_window(&mut live.state, win, "Letter".into(), sankasi_compositor::state::Rect { x: 100, y: 100, width: 400, height: 300 }, "bl9940app002".into());
    // (a running app that is not kept is named by its window)
    let rows = live.menu(bar, "Letter");
    assert_eq!(rows[rows.len() - 6..], ["New Window", "Show All Windows", "Keep in Bar", "Open at Login", "Show in Files", "Quit"], "{rows:?}");
    assert!(rows[0].starts_with("Letter"), "{rows:?}");
    live.choose(bar, "Keep in Bar");
    assert_eq!(live.pins(), ["bl9940app001", "bl9940app002"]);
    live.settle(300);
    // (a kept app has its own name)
    let name = "App 002";
    assert!(live.menu(bar, name).contains(&"Keep in Bar, checked".to_string()));
    live.press(1);
    live.wait("Escape closed the menu", |l| l.popup().is_none());

    // Quit asks every window of the app to close, and no other
    let (second, other) = (sankasi_compositor::state::WindowId(78), sankasi_compositor::state::WindowId(79));
    for (id, app) in [(second, "bl9940app002"), (other, "elsewhere")] {
        sankasi_compositor::windows::add_window(&mut live.state, id, "Letter 2".into(), sankasi_compositor::state::Rect { x: 100, y: 100, width: 400, height: 300 }, app.into());
    }
    live.settle(400);
    live.menu(bar, name);
    live.choose(bar, "Quit");
    live.settle(400);
    live.socket.apply_toplevel_requests(&mut live.state);
    let mut closing = live.state.pending_close_windows.clone();
    closing.sort_by_key(|w| w.0);
    assert_eq!(closing, [win, second], "both windows of the app, not {other:?}");
    for w in [win, second, other] {
        sankasi_compositor::windows::remove_window(&mut live.state, w);
    }
    live.settle(400);
    assert_eq!(live.menu(bar, "App 002"), ["Open", "Remove from Bar", "Open at Login", "Show in Files"], "kept after its window closed");
}

#[test]
fn bl9940_open_at_login_show_in_files_and_force_quit() {
    use std::io::Read;
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(1, 1);
    let bar = live.bar();
    live.settle(1500);

    // Open at Login writes the person's autostart entry, and off again keeps it, hidden
    let entry = live.root.path().join(".config/autostart/bl9940app000.desktop");
    live.menu(bar, "App 000");
    live.choose(bar, "Open at Login");
    let text = std::fs::read_to_string(&entry).unwrap();
    assert!(text.contains("Name=BL9940 App 000") && text.contains("Exec=touch ") && !text.contains("Hidden"), "{text}");
    assert!(live.menu(bar, "App 000").contains(&"Open at Login, checked".to_string()));
    live.choose(bar, "Open at Login, checked");
    assert!(std::fs::read_to_string(&entry).unwrap().contains("Hidden=true"));

    // Show in Files hands Files the app's desktop entry
    assert!(live.menu(bar, "App 000").contains(&"Open at Login".to_string()));
    live.choose(bar, "Show in Files");
    let shown = live.root.path().join("shown");
    live.wait("Files was started", |_| shown.exists());
    assert_eq!(std::fs::read_to_string(&shown).unwrap(), live.root.path().join("data/applications/bl9940app000.desktop").to_string_lossy());

    // Quit turns into Force Quit while Alt is held, and back; Force Quit asks the compositor, and no window is asked to close
    let dir = live.root.path().join("run/sankasi");
    std::fs::create_dir_all(&dir).unwrap();
    let sock = std::os::unix::net::UnixListener::bind(dir.join("launch.sock")).unwrap();
    sock.set_nonblocking(true).unwrap();
    let win = sankasi_compositor::state::WindowId(77);
    sankasi_compositor::windows::add_window(&mut live.state, win, "Letter".into(), sankasi_compositor::state::Rect { x: 100, y: 100, width: 400, height: 300 }, "bl9940app000".into());
    live.settle(400);
    let name = "App 000";
    assert_eq!(live.menu(bar, name).last().unwrap(), "Quit");
    live.socket.send_keyboard_key(56, true, None, &mut live.state);
    live.wait("Force Quit with Alt held", |l| l.rows(bar).last().is_some_and(|r| r.0 == "Force Quit"));
    live.socket.send_keyboard_key(56, false, None, &mut live.state);
    live.wait("Quit again", |l| l.rows(bar).last().is_some_and(|r| r.0 == "Quit"));
    live.socket.send_keyboard_key(56, true, None, &mut live.state);
    live.wait("Force Quit", |l| l.rows(bar).last().is_some_and(|r| r.0 == "Force Quit"));
    live.choose(bar, "Force Quit");
    live.socket.send_keyboard_key(56, false, None, &mut live.state);
    let mut asked = vec![];
    live.wait("the compositor was asked", |_| {
        while let Ok((mut c, _)) = sock.accept() {
            c.set_nonblocking(false).unwrap();
            c.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            let mut line = String::new();
            let _ = c.read_to_string(&mut line);
            asked.push(line);
        }
        asked.iter().any(|l| l.starts_with("force-quit"))
    });
    assert_eq!(asked.iter().filter(|l| l.starts_with("force-quit")).collect::<Vec<_>>(), ["force-quit bl9940app000\n"]);
    live.socket.apply_toplevel_requests(&mut live.state);
    assert!(live.state.pending_close_windows.is_empty());
}

#[test]
fn bl9940_the_hidden_apps_have_the_same_menu() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(80, 80);
    let bar = live.bar();
    live.settle(1500);
    live.wait("the +N item", |l| !l.bar_nodes(bar, |n| n.ends_with("more open apps")).is_empty());
    let shown = live.bar_nodes(bar, |n| n.contains("BL9940 App")).len();
    let item = live.bar_nodes(bar, |n| n.ends_with("more open apps"))[0];
    live.click(bar, (0, 0), item.0 + item.1 / 2.0, 14.0, 0x110);
    let find = |l: &Live| l.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-app-overflow" && s.client_pixels.is_some()).map(|s| (s.id, s.geometry));
    live.wait("the +N list", |l| find(l).is_some());
    live.settle(200);
    let (id, g) = find(&live).unwrap();
    live.click(id, (g.x, g.y), g.x as f64 + 120.0, g.y as f64 + 8.0 + 17.0, 0x111);
    live.wait("the hidden app's menu", |l| l.popup().is_some());
    live.settle(200);
    let (_, x, _) = live.popup_px().unwrap();
    assert!((x as f64) > item.0 - 290.0 && (x as f64) < item.0 + 40.0, "under the +N item at {}: {x}", item.0);
    live.choose(bar, "Remove from Bar");
    let pins = live.pins();
    assert!(pins.len() == 79 && !pins.contains(&format!("bl9940app{shown:03}")), "the first hidden app was removed ({shown} shown)");
    assert!(live.launched().is_empty());
}

impl Live {
    /// The pointer as the compositor's input gives it: routed to the surface under (x, y), as the main loop does.
    fn pointer(&mut self, x: f64, y: f64, button: Option<bool>) {
        use sankasi_compositor::state::PendingPointerEvent::{Button, Motion};
        let under = sankasi_compositor::windows::pointer_window(&self.state, x as i32, y as i32);
        if button == Some(true) {
            self.state.popover_press_swallowed = None;
        }
        self.state.pending_pointer_events.push(match button {
            None => Motion(x, y, under),
            Some(down) => Button(0x110, down, x, y, under),
        });
        self.socket.deliver_pointer_events(&mut self.state);
        self.settle(12);
    }
    /// Press at `a`, move to `b` in steps, and stay there with the button down.
    fn drag(&mut self, a: (f64, f64), b: (f64, f64)) {
        self.pointer(a.0, a.1, None);
        self.pointer(a.0, a.1, Some(true));
        for i in 1..=12 {
            let t = i as f64 / 12.0;
            self.pointer(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, None);
        }
        self.settle(400);
    }
    fn icon(&mut self, bar: ShellSurfaceId, name: &str) -> (f64, f64) {
        let mut at = vec![];
        self.wait(name, |l| { at = l.bar_nodes(bar, |n| n.contains(name)); !at.is_empty() });
        (at[0].0 + at[0].1 / 2.0, 14.0)
    }
    fn surface(&self, ns: &str) -> Option<sankasi_compositor::state::Rect> {
        self.state.shell_surfaces.values().find(|s| s.namespace == ns && s.client_pixels.is_some()).map(|s| s.geometry)
    }
}

#[test]
fn bl9940_icons_are_dragged_along_the_bar_and_off_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(3, 4);
    let bar = live.bar();
    live.settle(1500);
    let app = |i: usize| format!("bl9940app{i:03}");
    // a window under the bar: what is let go of over it is not its business
    let win = sankasi_compositor::state::WindowId(77);
    sankasi_compositor::windows::add_window(&mut live.state, win, "Letter".into(), sankasi_compositor::state::Rect { x: 0, y: 60, width: 1280, height: 600 }, app(3));
    live.settle(300);

    // a press that does not move is a click, when the button comes up
    let first = live.icon(bar, "App 000");
    live.pointer(first.0, first.1, None);
    live.pointer(first.0, first.1, Some(true));
    live.settle(200);
    assert!(live.launched().is_empty(), "nothing yet: it may become a drag");
    live.pointer(first.0 + 2.0, first.1, Some(false));
    live.wait("the click opened the app", |l| l.launched() == ["launched-000"]);

    // along the row: the icon follows the pointer, and lands after the second
    let second = live.icon(bar, "App 001");
    live.drag(first, (second.0 + 4.0, 14.0));
    let ghost = live.surface("sankasi-app-drag").expect("the icon under the pointer");
    assert!((ghost.x as f64 + ghost.width as f64 / 2.0 - second.0 - 4.0).abs() <= 1.0, "{ghost:?}");
    live.pointer(second.0 + 4.0, 14.0, Some(false));
    live.settle(300);
    assert_eq!(live.pins(), [app(1), app(0), app(2)]);
    assert!(live.surface("sankasi-app-drag").is_none() && live.launched().len() == 1);
    assert!(live.icon(bar, "App 001").0 < live.icon(bar, "App 000").0);

    // off the bar, over the window, and Undo puts it back in its place
    let gone = live.icon(bar, "App 000");
    live.drag(gone, (gone.0 + 60.0, 300.0));
    assert!(live.surface("sankasi-app-drag").unwrap().y > 200);
    live.pointer(gone.0 + 60.0, 300.0, Some(false));
    live.wait("the app left the bar", |l| l.pins() == [app(1), app(2)]);
    live.wait("Undo is offered", |l| l.surface("sankasi-undo").is_some());
    let t = live.surface("sankasi-undo").unwrap();
    let undo = ((t.x + t.width as i32) as f64 - 24.0, t.y as f64 + 18.0);
    live.pointer(undo.0, undo.1, None);
    live.pointer(undo.0, undo.1, Some(true));
    live.pointer(undo.0, undo.1, Some(false));
    live.wait("it is back", |l| l.pins() == [app(1), app(0), app(2)]);
    live.wait("the toast left", |l| l.surface("sankasi-undo").is_none());

    // without Undo it stays away, and the offer ends
    live.settle(300);
    let gone = live.icon(bar, "App 002");
    live.drag(gone, (gone.0, 200.0));
    // (a flick: the button comes up where the icon has not caught up with the pointer, over the window)
    live.pointer(gone.0 + 300.0, 420.0, Some(false));
    live.wait("Undo is offered again", |l| l.surface("sankasi-undo").is_some());
    live.settle(5300);
    assert!(live.surface("sankasi-undo").is_none());
    assert_eq!(live.pins(), [app(1), app(0)]);

    // the bar takes clicks as before
    let at = live.icon(bar, "App 001");
    live.pointer(at.0, at.1, None);
    live.pointer(at.0, at.1, Some(true));
    live.pointer(at.0, at.1, Some(false));
    live.wait("a click after the drags", |l| l.launched().contains(&"launched-001".to_string()));
}

#[test]
fn bl9940_a_launcher_tile_and_a_hidden_app_are_dragged_onto_the_bar() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(2, 4);
    let bar = live.bar();
    live.settle(1500);
    // (before the launcher has a tile of that name)
    let onto = live.icon(bar, "App 001");
    let grid = live.bar_nodes(bar, |n| n.starts_with("Apps"))[0];
    live.click(bar, (0, 0), grid.0 + grid.1 / 2.0, 14.0, 0x110);
    live.wait("the launcher", |l| l.surface("sankasi-launcher").is_some());
    live.settle(400);
    let g = live.surface("sankasi-launcher").unwrap();
    // (the tree is in the bar's coordinates or the launcher's: the first tile stands at (16, 64) in the launcher)
    let surfaces = live.socket.inspect_surfaces();
    let Some(A11y::Tree(t)) = surfaces.bands.get(&bar) else { panic!("no tree") };
    let node = |key: &str, name: &str| {
        let n = t["children"].as_array().unwrap().iter().find(|n| n["key"].as_str().is_some_and(|k| k.starts_with(key)) && n["name"].as_str().is_some_and(|s| s.contains(name))).expect("a tile");
        (n["x"].as_f64().unwrap(), n["y"].as_f64().unwrap())
    };
    let (first, tile) = (node("popup-0", ""), node("popup-", "App 003"));
    let (x, y) = (g.x as f64 + 16.0 + tile.0 - first.0 + 30.0, g.y as f64 + 64.0 + tile.1 - first.1 + 30.0);
    live.drag((x, y), onto);
    live.wait("over the bar the tile is the bar's", |l| l.surface("sankasi-app-drag").is_some_and(|g| (g.x as f64 + 44.0 - onto.0).abs() <= 1.0));
    live.pointer(onto.0, onto.1, Some(false));
    live.wait("kept between the two", |l| l.pins() == ["bl9940app000", "bl9940app003", "bl9940app001"]);
    assert!(live.launched().is_empty());
    drop(live);

    let mut live = Live::new(80, 80);
    let bar = live.bar();
    live.settle(1500);
    live.wait("the +N item", |l| !l.bar_nodes(bar, |n| n.ends_with("more open apps")).is_empty());
    let item = live.bar_nodes(bar, |n| n.ends_with("more open apps"))[0];
    let shown = live.bar_nodes(bar, |n| n.contains("BL9940 App")).len();
    live.click(bar, (0, 0), item.0 + item.1 / 2.0, 14.0, 0x110);
    live.wait("the +N list", |l| l.surface("sankasi-app-overflow").is_some());
    live.settle(300);
    let g = live.surface("sankasi-app-overflow").unwrap();
    let onto = live.icon(bar, "App 000");
    live.drag((g.x as f64 + 120.0, g.y as f64 + 25.0), (onto.0 - 6.0, 14.0));
    live.wait("over the bar", |l| l.surface("sankasi-app-drag").is_some_and(|g| (g.x as f64 + 50.0 - onto.0).abs() <= 1.0));
    live.pointer(onto.0 - 6.0, 14.0, Some(false));
    live.wait("it landed", |l| l.surface("sankasi-app-drag").is_none());
    live.settle(200);
    let pins = live.pins();
    assert_eq!((pins.len(), pins[0].clone(), pins[1].as_str()), (80, format!("bl9940app{shown:03}"), "bl9940app000"), "the first hidden app came to the front");
    assert!(live.launched().is_empty());
}
