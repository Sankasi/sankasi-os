//! BL1884: one popover at a time, on the real `sankasi-top-bar` binary against a headless compositor. Opening Calendar while Power
//! is open unmaps Power in the same batch that maps Calendar (they are never both on screen); and a press outside the open popover
//! closes it without being handed to a client (the press is marked as swallowed by the input path; the socket must then deliver
//! neither it nor its release).

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::{WaylandSocket, CLIENT_BUTTONS};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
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
}

impl Fixture {
    fn pump(&mut self, secs: u64, mut done: impl FnMut(&CompositorState) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done(&self.state) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    }

    fn top_bar_id(&self) -> ShellSurfaceId {
        self.state.shell_surfaces.iter().find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn).map(|(id, _)| *id).expect("top bar")
    }

    fn click_bar(&mut self, x: f64, y: f64) {
        let id = self.top_bar_id();
        let g = self.state.shell_surfaces[&id].geometry;
        let (px, py) = (g.x as f64 + x, g.y as f64 + y);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, true)));
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, false)));
    }
}

fn has(st: &CompositorState, ns: &str) -> bool {
    st.shell_surfaces.values().any(|s| s.namespace == ns)
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("bl1884-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("wayland-bl1884-{tag}"));
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();
    let bin = native_top_bar_bin();
    let bar = Command::new(&bin)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("HOME", &tmp)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("top-bar.log")).unwrap())
        .spawn()
        .expect("spawn sankasi-top-bar");
    let mut f = Fixture { sock, state, _bar: Kill(bar), tmp };
    assert!(f.pump(30, |st| st.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)), "the bar appeared");
    f.pump(2, |_| false);
    f
}

fn button_x(rt: &PathBuf, kind: &str) -> f64 {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(rt.join("sankasi").join("top-bar-layout.json")).expect("bar layout file")).unwrap();
    v.as_array().unwrap().iter().find(|e| e["kind"] == kind).map(|e| e["x"].as_f64().unwrap() + e["w"].as_f64().unwrap() / 2.0).unwrap_or_else(|| panic!("no {kind} in the bar layout"))
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn opening_calendar_unmaps_power_in_the_same_batch_that_maps_it() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("one");
    let rt = f.tmp.join("rt");
    let (px, dx) = (button_x(&rt, "power"), button_x(&rt, "datetime"));
    f.click_bar(px, 14.0);
    assert!(f.pump(8, |st| has(st, "sankasi-battery-menu")), "the Power popover opens");
    f.pump(1, |_| false);
    f.click_bar(dx, 14.0);
    let mut both = false;
    let calendar = f.pump(8, |st| {
        both |= has(st, "sankasi-battery-menu") && has(st, "sankasi-calendar");
        has(st, "sankasi-calendar")
    });
    assert!(calendar, "the Calendar popover opens");
    assert!(!both, "Power and Calendar were never mapped together");
    assert!(!has(&f.state, "sankasi-battery-menu"), "Power is gone in the very batch Calendar mapped in");
}

#[test]
fn a_press_outside_the_open_popover_closes_it_and_no_client_is_handed_the_button() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("outside");
    let rt = f.tmp.join("rt");
    f.click_bar(button_x(&rt, "datetime"), 14.0);
    assert!(f.pump(8, |st| has(st, "sankasi-calendar")), "the Calendar popover opens");
    f.pump(1, |_| false);
    let before = CLIENT_BUTTONS.load(Ordering::Relaxed);
    // the input path marks a press outside an open popover as one that only closes it (input unit test); the socket then closes the
    // popover and hands the press and its release to nobody
    f.state.popover_press_swallowed = Some(0x110);
    f.sock.send_pointer_button(0x110, true, 700.0, 700.0, None, &mut f.state);
    f.sock.send_pointer_button(0x110, false, 700.0, 700.0, None, &mut f.state);
    assert!(f.pump(8, |st| !has(st, "sankasi-calendar")), "the press outside closes the popover");
    assert_eq!(CLIENT_BUTTONS.load(Ordering::Relaxed), before, "no client was handed the press or the release");
    assert_eq!(f.state.popover_press_swallowed, None, "the release cleared the mark");
    // with no popover open the same press goes to the client as ever
    f.sock.send_pointer_button(0x110, true, 700.0, 700.0, None, &mut f.state);
    f.sock.send_pointer_button(0x110, false, 700.0, 700.0, None, &mut f.state);
    assert_eq!(CLIENT_BUTTONS.load(Ordering::Relaxed), before + 2, "a press with nothing open is delivered");
}
