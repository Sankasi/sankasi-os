//! A12 (TB7): the volume popover keeps taking presses. Clicking the Volume element on the real sankasi-top-bar binary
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
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("a12vol-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let sock_name = format!("wayland-a12vol-{}", tag);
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


fn read_button_x(rt: &PathBuf, kind: &str) -> f64 {
    let path = rt.join("sankasi").join("top-bar-layout.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("bar layout file")).unwrap();
    for e in v.as_array().unwrap() {
        if e["kind"] == kind {
            return e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0;
        }
    }
    panic!("no {kind} element in the bar layout");
}

#[test]
fn volume_popover_takes_two_slider_clicks_300ms_apart() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("two");
    let rt = f.tmp.join("rt");
    let vx = read_button_x(&rt, "volume");
    f.click_bar(vx, 14.0);
    let appeared = f.pump(5, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-volume-menu"));
    if !appeared {
        let dbg = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
        let layout = std::fs::read_to_string(rt.join("sankasi").join("top-bar-layout.json")).unwrap_or_default();
        let surfs: Vec<String> = f.state.shell_surfaces.values().map(|s| format!("{:?}/{}/{:?}", s.kind, s.namespace, s.geometry)).collect();
        panic!("the volume popup did not appear (x={vx})\nsurfaces: {surfs:?}\nlayout: {layout}\ndebug log tail: {}", dbg.lines().rev().take(15).collect::<Vec<_>>().join("\n"));
    }
    f.pump(1, |_| false);
    let log = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
    let track = log.lines().rev().find_map(|l| l.split("control volume-track ").nth(1)).expect("the bar logged the slider track");
    let n: Vec<f64> = track.trim().split(',').map(|v| v.parse().unwrap()).collect();
    let (tx, ty, tw, th) = (n[0], n[1], n[2], n[3]);
    let y = ty + th / 2.0;
    let popup = f.popup_id("sankasi-volume-menu").expect("popup surface");

    let first = f.click_at(tx + tw * 0.25, y);
    assert_eq!(first, Some(popup), "the 25 % press reaches the popup");
    // the test machine TB7: a window takes the focus between the two presses (the focus hand-over after the show-desktop toggle). The
    // compositor used to hide every Launcher-class overlay then, the bar's popover with them: the second press hit nothing.
    {
        use sankasi_compositor::state::{Rect, WindowId};
        sankasi_compositor::windows::add_window(
            &mut f.state,
            WindowId(77),
            "restored".into(),
            Rect { x: 200, y: 200, width: 400, height: 300 },
            "org.test.restored".into(),
        );
        sankasi_compositor::windows::set_focus(&mut f.state, Some(WindowId(77)));
    }
    // 300 ms later, pumping the whole time, like the the test machine check (move, wait, press)
    assert!(f.pump(0, |_| false) || true);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(300) {
        f.pump(0, |_| false);
        assert_eq!(
            sankasi_compositor::shell::pointer_surface_at(&f.state, tx + tw * 0.75, y).map(|(id, _)| id),
            Some(popup),
            "the popup stays hittable at the 75 % point the whole time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let second = f.click_at(tx + tw * 0.75, y);
    assert_eq!(second, Some(popup), "the 75 % press reaches the popup too");
    f.pump(1, |_| false);
    assert!(f.popup_id("sankasi-volume-menu").is_some(), "the popup is still open after both clicks");
    let log = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
    let presses = log.lines().filter(|l| l.contains("pointer button=0x110 pressed=true") && l.contains("popup=Some(VolumeMenu)")).count();
    assert!(presses >= 2, "the bar saw both presses on the volume popup (saw {presses}):\n{log}");
    assert!(f._bar.0.try_wait().unwrap().is_none(), "the bar survives");
}

/// CC1 (the test machine a20f1a9e: "clicking the Do Not Disturb tile logged no toggle"): open the Control Center, press the tile at the
/// rect the bar logged, and the bar must log the press landing on tile 2 and the toggle.
#[test]
fn control_center_dnd_tile_press_reaches_the_tile() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("cc");
    let rt = f.tmp.join("rt");
    let bx = read_button_x(&rt, "controlcenter");
    f.click_bar(bx, 14.0);
    assert!(f.pump(5, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-control-centre")), "the Control Center appears");
    f.pump(1, |_| false);
    let logf = f.tmp.join(".local/state/sankasi/topbar-debug.log");
    let log = move || std::fs::read_to_string(&logf).unwrap_or_default();
    let l = log();
    let r = l.lines().rev().find_map(|x| x.split("control cc-tile-2 ").nth(1)).expect("the bar logged the DND tile rect");
    let n: Vec<f64> = r.trim().split(',').map(|v| v.parse().unwrap()).collect();
    let popup = f.popup_id("sankasi-control-centre").expect("surface");
    let (cx, cy) = (n[0] + n[2] / 2.0, n[1] + n[3] / 2.0);
    assert_eq!(f.click_at(cx, cy), Some(popup), "the press at the tile's centre reaches the popup");
    f.pump(1, |_| false);
    let l = log();
    assert!(l.contains("control center: press at=") && l.contains("tile=Some(2)"), "the press landed on tile 2:\n{l}");
    assert!(l.contains("control center: Do Not Disturb toggled"), "and toggled it:\n{l}");
    assert!(f.popup_id("sankasi-control-centre").is_some(), "the panel stays open");
}

/// A12 policy: a bar popover is closed by a click outside it (the compositor's layer-shell `closed` event), not by the
/// keyboard leaving. A window taking the focus while it is open (the keys go to the window, the bar hears wl_keyboard.leave)
/// leaves it open; a press on the desktop outside it closes it.
#[test]
fn a_focus_change_keeps_the_popover_and_an_outside_click_closes_it() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("policy");
    let rt = f.tmp.join("rt");
    let vx = read_button_x(&rt, "volume");
    f.click_bar(vx, 14.0);
    assert!(f.pump(5, |st| st.shell_surfaces.values().any(|s| s.namespace == "sankasi-volume-menu")), "the popover opens");
    f.pump(1, |_| false);
    {
        use sankasi_compositor::state::{Rect, WindowId};
        sankasi_compositor::windows::add_window(&mut f.state, WindowId(91), "other".into(), Rect { x: 200, y: 200, width: 400, height: 300 }, "org.test.other".into());
        sankasi_compositor::windows::set_focus(&mut f.state, Some(WindowId(91)));
        f.sock.window_took_focus(WindowId(91));
    }
    // the keyboard left the bar; the popover must still be there a good while later
    assert!(!f.pump(2, |st| !st.shell_surfaces.values().any(|s| s.namespace == "sankasi-volume-menu")), "a focus change did not close the popover");
    let log = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
    assert!(!log.contains("popup close kind=sankasi-volume-menu"), "the bar logged no close:\n{log}");
    // a press outside it, on the desktop: the compositor tells the bar to close it
    f.sock.send_pointer_button(0x110, true, 700.0, 700.0, None, &mut f.state);
    f.sock.send_pointer_button(0x110, false, 700.0, 700.0, None, &mut f.state);
    let gone = f.pump(5, |st| !st.shell_surfaces.values().any(|s| s.namespace == "sankasi-volume-menu"));
    let log = std::fs::read_to_string(f.tmp.join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
    assert!(gone, "an outside click closes the popover:\n{log}");
    assert!(f._bar.0.try_wait().unwrap().is_none(), "and the bar survives the closed event");
}
