//! BL1528: the hidden-apps popover through the real bar process: it draws, Down/Enter activate the selected app, Escape closes
//! it and a click on a row activates that row's app. 80 pinned apps overflow the 1280 px bar; activating one runs its .desktop
//! Exec (a `touch` of a marker file), which is how the test sees which app was activated.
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

const PINS: usize = 80;
const NS: &str = "sankasi-app-overflow";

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
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "SANKASI_NO_XWAYLAND"]
                .into_iter().map(|key| (key, sankasi_env::var_os(key))).collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        let pins: Vec<String> = (0..PINS).map(|i| format!("bl1528app{i:03}")).collect();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({"theme_mode": "dark", "reduce_motion": true, "theme": {"reduce_motion": true}, "pinned_apps": pins}).to_string(),
        ).unwrap();
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        let apps = root.path().join("data/applications");
        std::fs::create_dir_all(&apps).unwrap();
        for i in 0..PINS {
            std::fs::write(
                apps.join(format!("bl1528app{i:03}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName=BL1528 App {i:03}\nExec=touch {}/launched-{i:03}\nCategories=System;\n", root.path().display()),
            ).unwrap();
        }
        let output = OutputConfig { name: "BL1528".into(), physical_size: (1280, 720), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "info")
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
    fn popup_pixels(&self, id: ShellSurfaceId) -> Vec<u8> {
        self.state.shell_surfaces[&id].client_pixels.as_ref().unwrap().pixels.clone()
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
    /// Click the "+N" item; the popover is up when this returns.
    fn open(&mut self, bar: ShellSurfaceId) -> (ShellSurfaceId, usize) {
        let mut item = vec![];
        self.wait("+N item in the accessibility tree", |l| {
            item = l.bar_nodes(bar, |n| n.ends_with("more open apps"));
            !item.is_empty()
        });
        let shown = self.bar_nodes(bar, |n| n.starts_with("BL1528 App")).len();
        let x = item[0].0 + item[0].1 / 2.0;
        for b in [None, Some((0x110, true)), Some((0x110, false))] {
            self.socket.send_pointer_to_layer(bar, (0, 0), x, 14.0, b);
        }
        self.wait("hidden-apps popover", |l| l.popup().is_some());
        let id = self.popup().unwrap();
        self.settle(200);
        (id, shown)
    }
    fn press(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
    }
}

fn marker(i: usize) -> String { format!("launched-{i:03}") }

#[test]
fn bl1528_hidden_apps_popover_real_bar_draws_enter_activates_escape_closes_click_activates() {
    let mut live = Live::new();
    let bar = live.bar();

    // 1. it draws: a committed surface with painted content, 12 rows tall at most
    let (id, shown) = live.open(bar);
    assert!(shown > 0 && shown < PINS, "the bar shows some of the {PINS} pinned apps ({shown}) and hides the rest");
    let pixels = live.popup_pixels(id);
    let (w, h) = { let p = live.state.shell_surfaces[&id].client_pixels.as_ref().unwrap(); (p.width, p.height) };
    assert_eq!(w, 240, "popover width");
    assert_eq!(h, 12 * 34 + 2 * 8, "popover height is capped at 12 rows");
    let opaque = pixels.chunks(4).filter(|p| p[3] > 0).count();
    assert!(opaque > (w * h) as usize / 2, "the popover is painted ({opaque} opaque px)");
    let first_row = pixels.clone();

    // 2. Down moves the selection (pixels change); Enter activates that hidden app and closes the popover
    live.press(108);
    live.wait("selection moved", |l| l.popup_pixels(id) != first_row);
    live.press(108);
    live.settle(100);
    live.press(28);
    live.wait("the selected app launched", |l| !l.launched().is_empty());
    assert_eq!(live.launched(), vec![marker(shown + 2)], "Enter after two Downs activates hidden app #2 (pins are listed in bar order)");
    live.wait("popover closed after Enter", |l| l.popup().is_none());

    // 3. Escape closes
    let (_id2, shown2) = live.open(bar);
    assert_eq!(shown2, shown);
    live.press(108);
    live.settle(100);
    live.press(1);
    live.wait("popover closed by Escape", |l| l.popup().is_none());
    assert_eq!(live.launched().len(), 1, "Escape activates nothing");

    // 4. a click on a row activates that row's app
    let (id3, _) = live.open(bar);
    let g = live.state.shell_surfaces[&id3].geometry;
    let row = 3usize;
    let (px, py) = (g.x as f64 + 120.0, g.y as f64 + 8.0 + row as f64 * 34.0 + 17.0);
    for b in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(id3, (g.x, g.y), px, py, b);
    }
    live.wait("the clicked app launched", |l| l.launched().len() == 2);
    assert_eq!(live.launched(), vec![marker(shown + 2), marker(shown + row)], "a click on row {row} activates hidden app #{row}");
    live.wait("popover closed after the click", |l| l.popup().is_none());
}
