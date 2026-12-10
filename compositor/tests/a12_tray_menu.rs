//! A12: the tray. A real bar and a Gio test app on a private session bus: the icon shows, a right click opens the menu popover, a row click reaches the app. (Header of the volume test follows.) Clicking the Volume element on the real sankasi-top-bar binary
//! opens a calendar popover layer-shell surface anchored below it.
//!
//! This test spawns the real bar binary against a headless compositor,
//! delivers a pointer click at the DateTime position, and asserts that
//! a popup layer-shell surface with namespace "sankasi-calendar" appears.
//! A second click must close it.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args([
            "build", "-j", "8", "--quiet",
            "-p", "sankasi-top-bar-native",
            "--bin", "sankasi-top-bar",
        ])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-top-bar-native");
    assert!(st.success(), "cargo build sankasi-top-bar-native");
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo().join("target"));
    target_dir.join("debug").join("sankasi-top-bar")
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Fixture {
    sock: WaylandSocket,
    state: CompositorState,
    _bar: Kill,
    tmp: PathBuf,
}

impl Fixture {
    fn pump(&mut self, secs: u64, mut done: impl FnMut(&CompositorState) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            self.sock.send_frame_callbacks(
                Some(sankasi_compositor::backend::Presented::now(0)), &[],
            );
            if done(&self.state) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn top_bar_id(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.iter()
            .find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn)
            .map(|(id, _)| *id)
    }

    /// Click at logical (x, y) on the top bar surface.
    fn click_bar(&mut self, x: f64, y: f64) {
        let id = self.top_bar_id().expect("top bar surface exists");
        let g = self.state.shell_surfaces[&id].geometry;
        let px = g.x as f64 + x;
        let py = g.y as f64 + y;
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, true)));
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, false)));
    }

    /// Returns true if a ControlCentre layer-shell surface with the given namespace exists.
    fn popup_id(&self, ns: &str) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.iter().find(|(_, s)| s.namespace == ns).map(|(id, _)| *id)
    }

    /// Press and release at global (x, y) the way the compositor's pointer routing does: to the layer surface under it.
    /// Returns the surface id that got it (None: nothing was there, like the the test machine failure).
    fn click_at(&mut self, x: f64, y: f64) -> Option<ShellSurfaceId> {
        let (id, g) = sankasi_compositor::shell::pointer_surface_at(&self.state, x, y)?;
        self.sock.send_pointer_to_layer(id, (g.x, g.y), x, y, None);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), x, y, Some((0x110, true)));
        self.sock.send_pointer_to_layer(id, (g.x, g.y), x, y, Some((0x110, false)));
        Some(id)
    }

    fn has_popup_namespace(&self, ns: &str) -> bool {
        self.state.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre
                && s.namespace == ns
        })
    }
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("a12tray-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let sock_name = format!("wayland-a12tray-{}", tag);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();

    let sock_path = sock.socket_path().to_path_buf();
    assert!(sock_path.exists(), "compositor socket must exist before spawning bar");

    let bin = native_top_bar_bin();
    let bar = Command::new(&bin)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("RUST_LOG", "sankasi_top_bar_native=debug")
        .env("HOME", &tmp)
        .env("SANKASI_TOPBAR_DEBUG", "1")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("top-bar.log")).unwrap())
        .spawn().expect("spawn sankasi-top-bar");

    let mut f = Fixture { sock, state, _bar: Kill(bar), tmp };

    assert!(
        f.pump(30, |st| st.shell_surfaces.values()
            .any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)),
        "native top bar appeared on the desktop"
    );
    f.pump(2, |_| false);
    f
}



fn layout_tray_x(rt: &PathBuf) -> Option<f64> {
    let path = rt.join("sankasi").join("top-bar-layout.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    v.as_array()?.iter().find(|e| e["kind"] == "tray").map(|e| e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0)
}

#[test]
fn a_tray_icon_opens_its_menu_and_a_row_click_reaches_the_app() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let have_gi = Command::new("python3").args(["-c", "import gi; gi.require_version('Gio','2.0')"]).output().map(|o| o.status.success()).unwrap_or(false);
    let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let (true, Ok(mut daemon)) = (have_gi, daemon) else {
        eprintln!("skipped: no python3-gi or dbus-daemon");
        return;
    };
    let addr = {
        use std::io::{BufRead, BufReader};
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut line).unwrap();
        line.trim().to_string()
    };
    let _dk = Kill(daemon);
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
    let mut f = setup("menu");
    let rt = f.tmp.join("rt");
    let applog = f.tmp.join("app.log");
    let script = repo().join("tools/pc3/sni-test-app.py");
    let app = Command::new("python3").arg(&script).arg(&applog).arg("Tray Headless").env("DBUS_SESSION_BUS_ADDRESS", &addr).spawn().expect("python3");
    let _app = Kill(app);
    let t0 = Instant::now();
    let mut tx = None;
    while t0.elapsed() < Duration::from_secs(20) {
        f.pump(0, |_| false);
        tx = layout_tray_x(&rt);
        if tx.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let tx = tx.expect("the bar showed a tray icon for the test app");
    let applog_text = || std::fs::read_to_string(&applog).unwrap_or_default();

    // a left click activates the app
    f.click_bar(tx, 14.0);
    assert!(f.pump(5, |_| applog_text().contains("activate")), "Activate reached the app:\n{}", applog_text());

    // a right click opens the menu popover
    let id = f.top_bar_id().expect("bar");
    let g = f.state.shell_surfaces[&id].geometry;
    let (px, py) = (g.x as f64 + tx, g.y as f64 + 14.0);
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x111, true)));
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x111, false)));
    assert!(f.pump(8, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-tray-menu")), "the tray menu popover opens");
    let logf = f.tmp.join(".local/state/sankasi/topbar-debug.log");
    let rows_logged = f.pump(8, |_| std::fs::read_to_string(&logf).unwrap_or_default().contains("control tray-menu-row-2 "));
    assert!(rows_logged, "the app's three choosable rows arrived:\n{}", std::fs::read_to_string(&logf).unwrap_or_default());
    // the bar logs the rows after it drew the popover at its final size: let the compositor take that buffer
    assert!(f.pump(5, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-tray-menu" && s.client_drawn && s.geometry.height >= 100)), "the compositor took the resized buffer (geometry grows to the menu's height)");
    let log = std::fs::read_to_string(&logf).unwrap_or_default();
    let row0 = log.lines().rev().find_map(|l| l.split("control tray-menu-row-0 ").nth(1)).expect("row 0 rect");
    assert!(row0.ends_with("Say hello"), "the first row is 'Say hello': {row0}");
    let n: Vec<f64> = row0.split_whitespace().next().unwrap().split(',').map(|v| v.parse().unwrap()).collect();
    let surfs: Vec<String> = f.state.shell_surfaces.values().map(|s| format!("{}/{:?}/vis={}/input={:?}/pass={}/client_drawn={}/layer={}/band={:?}/modal={}", s.namespace, s.geometry, s.visible, s.input_region, s.pass_through, s.client_drawn, s.layer, s.band, s.modal_backdrop)).collect();
    let hit = f.click_at(n[0] + n[2] / 2.0, n[1] + n[3] / 2.0);
    assert!(hit.is_some(), "the press lands on the popover at {:?}; surfaces {surfs:?}\nbar log:\n{}", (n[0] + n[2] / 2.0, n[1] + n[3] / 2.0), log);
    assert!(f.pump(5, |_| applog_text().contains("menu-click 1 Say hello")), "the menu click reached the app:\n{}", applog_text());
    assert!(f.pump(5, |st| !st.shell_surfaces.values().any(|s| s.namespace == "sankasi-tray-menu")), "the popover closes after a choice");

    // the second time: open the menu again and choose Quit (the the test machine check's last step): the app exits and the icon leaves
    std::fs::write(&logf, "").unwrap();
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x111, true)));
    f.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x111, false)));
    assert!(f.pump(8, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-tray-menu")), "the menu opens a second time");
    assert!(f.pump(8, |_| std::fs::read_to_string(&logf).unwrap_or_default().contains("control tray-menu-row-2 ")), "the rows arrive again");
    assert!(f.pump(5, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-tray-menu" && s.client_drawn && s.geometry.height >= 100)), "the compositor took the resized buffer the second time too");
    let log2 = std::fs::read_to_string(&logf).unwrap_or_default();
    let row2 = log2.lines().rev().find_map(|l| l.split("control tray-menu-row-2 ").nth(1)).expect("row 2 rect");
    assert!(row2.ends_with("Quit SNI test"), "the third choosable row is Quit: {row2}");
    let n2: Vec<f64> = row2.split_whitespace().next().unwrap().split(',').map(|v| v.parse().unwrap()).collect();
    assert!(f.click_at(n2[0] + n2[2] / 2.0, n2[1] + n2[3] / 2.0).is_some(), "the press lands on the popover");
    assert!(f.pump(5, |_| applog_text().contains("quit")), "Quit reached the app:\n{}\nbar log:\n{}", applog_text(), std::fs::read_to_string(&logf).unwrap_or_default());
    assert!(f.pump(10, |_| layout_tray_x(&rt).is_none()), "the icon left the bar after the app quit");
}
