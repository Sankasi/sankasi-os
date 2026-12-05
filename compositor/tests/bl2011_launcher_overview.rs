//! BL2011: the real launcher (the bar's `sankasi-launcher` layer-shell popover from the real `sankasi-top-bar` binary) against the
//! headless compositor: opening the overview unmaps the launcher in the same frame and the keyboard moves to the overview; and the
//! other way round, a launcher that maps while the overview is up closes the overview in the same frame.
//!
//! A "frame" is one pass of the loop below, which does what the compositor's main loop does in one pass: read the clients, then
//! `apply_overview_dismissal` and `reconcile_popovers`. The frame on which each side changes is recorded and compared.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args(["build", "-j", "8", "--quiet", "-p", "sankasi-top-bar-native", "--bin", "sankasi-top-bar"])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-top-bar-native");
    assert!(st.success(), "cargo build sankasi-top-bar-native");
    let target_dir = std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| repo().join("target"));
    target_dir.join("debug").join("sankasi-top-bar")
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Fixture {
    sock: WaylandSocket,
    state: CompositorState,
    _bar: Kill,
    tmp: PathBuf,
    frame: u64,
}

impl Fixture {
    /// One frame of the main loop's shell work.
    fn step(&mut self) {
        self.frame += 1;
        self.sock.poll_clients(&mut self.state).unwrap();
        self.sock.answer_inspections(&self.state);
        self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        self.sock.apply_overview_dismissal(&mut self.state);
        overview::reconcile_popovers(&mut self.state);
        std::thread::sleep(Duration::from_millis(2));
    }
    fn until(&mut self, secs: u64, mut done: impl FnMut(&mut Self) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.step();
            if done(self) {
                return true;
            }
        }
        false
    }
    fn click_bar_button(&mut self, kind: &str) {
        let layout: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(self.tmp.join("rt/sankasi/top-bar-layout.json")).unwrap()).unwrap();
        let e = layout.as_array().unwrap().iter().find(|e| e["kind"] == kind).unwrap_or_else(|| panic!("no {kind}"));
        let x = e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0;
        let id = self.state.shell_surfaces.iter().find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn).map(|(id, _)| *id).unwrap();
        let g = self.state.shell_surfaces[&id].geometry;
        for button in [None, Some((0x110, true)), Some((0x110, false))] {
            self.sock.send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + 14.0, button);
        }
    }
    /// The launcher is on screen: mapped, shown and drawn.
    fn launcher_shown(&self) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == "sankasi-launcher" && s.visible && s.client_pixels.is_some())
    }
    fn launcher_exists(&self) -> bool {
        self.state.shell_surfaces.values().any(|s| s.namespace == "sankasi-launcher")
    }
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("bl2011-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("wayland-bl2011-{tag}"));
    let out = OutputConfig { name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();
    let bar = Command::new(native_top_bar_bin())
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("HOME", &tmp)
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("top-bar.log")).unwrap())
        .spawn()
        .expect("spawn sankasi-top-bar");
    let mut f = Fixture { sock, state, _bar: Kill(bar), tmp, frame: 0 };
    assert!(f.until(30, |f| f.state.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)), "the bar appeared");
    // let the bar settle its layout before a click is aimed at the file
    let mut last = (std::fs::read_to_string(f.tmp.join("rt/sankasi/top-bar-layout.json")).ok(), Instant::now());
    f.until(20, |f| {
        let now = std::fs::read_to_string(f.tmp.join("rt/sankasi/top-bar-layout.json")).ok();
        if now != last.0 {
            last = (now, Instant::now());
        }
        last.1.elapsed() > Duration::from_millis(1500)
    });
    f
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn opening_the_overview_unmaps_the_launcher_in_the_same_frame_and_moves_the_keyboard_to_the_overview() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("forward");
    f.click_bar_button("appgrid");
    assert!(f.until(10, |f| f.launcher_shown()), "the launcher opens");
    f.until(1, |_| false);
    assert!(f.sock.ondemand_focus_id().is_some(), "the launcher (its search field) holds the keyboard");

    // the overview opens in this frame (Super+Tab at the input layer), then the frame's shell work runs, as in the main loop
    f.frame += 1;
    overview::open(&mut f.state);
    let map_frame = f.frame;
    f.sock.poll_clients(&mut f.state).unwrap();
    f.sock.apply_overview_dismissal(&mut f.state);
    overview::reconcile_popovers(&mut f.state);
    let unmap_frame = if f.launcher_shown() { None } else { Some(f.frame) };
    assert!(overview::is_open(&f.state), "the overview is open");
    assert_eq!(unmap_frame, Some(map_frame), "the launcher unmapped in the frame the overview mapped (map {map_frame}, unmap {unmap_frame:?})");
    assert!(f.sock.ondemand_focus_id().is_none(), "no popover keeps the keyboard");
    // the keys now go to the overview's own filter, not the launcher's search field
    assert!(overview::key(&mut f.state, 30, "a", false), "the overview takes the key");
    assert_eq!(f.state.overview.as_ref().unwrap().query, "a");
    // and the bar really closes its popover afterwards
    assert!(f.until(10, |f| !f.launcher_exists()), "the bar destroyed the dismissed launcher");
    assert!(overview::is_open(&f.state), "the overview stayed open throughout");
}

#[test]
fn a_launcher_that_maps_while_the_overview_is_up_closes_the_overview_in_the_same_frame() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("reverse");
    overview::open(&mut f.state);
    f.until(1, |_| false);
    assert!(overview::is_open(&f.state), "the overview is up");
    assert!(!f.launcher_shown());
    f.click_bar_button("appgrid");
    let mut map_frame = None;
    let mut close_frame = None;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) && (map_frame.is_none() || close_frame.is_none()) {
        f.step();
        if map_frame.is_none() && f.launcher_shown() {
            map_frame = Some(f.frame);
        }
        if close_frame.is_none() && f.state.overview.as_ref().is_none_or(|o| o.closing.is_some()) {
            close_frame = Some(f.frame);
        }
    }
    assert!(map_frame.is_some(), "the launcher mapped");
    assert_eq!(close_frame, map_frame, "the overview closed in the frame the launcher mapped (launcher {map_frame:?}, overview {close_frame:?})");
    assert!(f.launcher_shown(), "the launcher stays");
    assert!(f.sock.ondemand_focus_id().is_some(), "and holds the keyboard for its search field");
}
