//! TB9: clicking the DateTime element on the real sankasi-top-bar binary
//! opens a calendar popover layer-shell surface anchored below it.
//!
//! This test spawns the real bar binary against a headless compositor,
//! delivers a pointer click at the DateTime position, and asserts that
//! a popup layer-shell surface with namespace "sankasi-calendar" appears.
//! A second click must close it.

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

    /// Returns true if a layer-shell popover surface with the given namespace exists. The bar's popovers are Overlay-layer
    /// surfaces, which the compositor classes as `ShellKind::Launcher` (its bar glass material and the hide-on-app-focus rule
    /// both key on that kind plus the `sankasi-` namespace), so the test finds them by namespace, not by kind.
    fn has_popup_namespace(&self, ns: &str) -> bool {
        self.state.shell_surfaces.values().any(|s| {
            s.namespace == ns
        })
    }
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tb9-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let sock_name = format!("wayland-tb9-{}", tag);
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

/// The DateTime element's centre from the bar's own layout file (the right cluster moves when buttons are added).
fn datetime_x(rt: &PathBuf) -> f64 {
    let path = rt.join("sankasi").join("top-bar-layout.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("bar layout file")).unwrap();
    v.as_array().unwrap().iter().find(|e| e["kind"] == "datetime").map(|e| e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0).expect("datetime in the bar layout")
}

#[test]
fn calendar_popover_opens_on_datetime_click() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("open");

    assert!(!f.has_popup_namespace("sankasi-calendar"), "no calendar popup before click");

    // DateTime is in the right cluster, left of ShowDesktop. Approximate centre.
    let dt_x = datetime_x(&f.tmp.join("rt"));
    let dt_y = 14.0_f64;

    f.click_bar(dt_x, dt_y);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.namespace == "sankasi-calendar"
        })),
        "calendar popup must appear after DateTime click"
    );

    let kind = f.state.shell_surfaces.values().find(|s| s.namespace == "sankasi-calendar").map(|s| s.kind);
    assert_eq!(kind, Some(ShellKind::Launcher), "the popover is classed as the compositor expects (glass material, hide on app focus)");
    let bar_alive = f._bar.0.try_wait().unwrap().is_none();
    assert!(bar_alive, "bar process must survive calendar popover open");
}

#[test]
fn calendar_popover_closes_on_second_click() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("toggle");

    let dt_x = datetime_x(&f.tmp.join("rt"));
    let dt_y = 14.0_f64;

    // First click: open.
    f.click_bar(dt_x, dt_y);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.namespace == "sankasi-calendar"
        })),
        "calendar popup must appear after first click"
    );

    // Second click: close (toggle behaviour).
    f.click_bar(dt_x, dt_y);
    let gone = f.pump(5, |st| !st.shell_surfaces.values().any(|s| s.namespace == "sankasi-calendar"));
    if !gone {
        let dbg = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
        panic!("calendar popup must disappear after second click\nbar log tail:\n{}", dbg.lines().rev().take(14).collect::<Vec<_>>().join("\n"));
    }

    let bar_alive = f._bar.0.try_wait().unwrap().is_none();
    assert!(bar_alive, "bar process must survive calendar popover toggle");
}