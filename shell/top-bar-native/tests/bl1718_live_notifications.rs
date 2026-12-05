//! BL1718 / BL1719 / BL1742: the actual bar process under a headless compositor, with outputs of 800, 1080 and 1440 px
//! logical height and a mock notification daemon: the real popup path (size, draw, wheel and key events) is measured.
use sankasi_compositor::{
    inspect::A11y,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ScrollEvent, ScrollSource, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixListener,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
const W: u32 = 1280;
/// The tests set process-wide environment variables: one live bar at a time.
static SERIAL: Mutex<()> = Mutex::new(());
const BACK: ShellSurfaceId = ShellSurfaceId(1718000);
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
        for (k, v) in &self.0 {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}
struct Daemon {
    running: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Daemon {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}
impl Daemon {
    fn start(path: &std::path::Path, count: usize) -> Self {
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let items: Vec<serde_json::Value> = (0..count)
            .map(|i| serde_json::json!({"id":2000+i,"app_name":format!("App {i}"),"summary":format!("Notice {i}"),"body":"Fixture","icon":"","urgency":"Normal","timestamp":1,"read":true}))
            .collect();
        let items = Arc::new(Mutex::new(items));
        let running = Arc::new(AtomicBool::new(true));
        let active = running.clone();
        let thread = std::thread::spawn(move || {
            while active.load(Ordering::SeqCst) {
                let mut stream = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("accept: {e}"),
                };
                stream.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
                stream.set_write_timeout(Some(Duration::from_millis(300))).unwrap();
                let (mut bytes, mut chunk) = (Vec::new(), [0u8; 128]);
                let req = loop {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        break v;
                    }
                };
                let response = if req == "GetNotifications" {
                    serde_json::json!({"Notifications":items.lock().unwrap().clone()})
                } else if req == "GetDnd" {
                    serde_json::json!({"DndState":false})
                } else if req == "GetFocus" {
                    serde_json::json!({"Focus":{"active":null,"manual":false,"profiles":[]}})
                } else {
                    serde_json::json!("Ok")
                };
                stream.write_all(&serde_json::to_vec(&response).unwrap()).unwrap();
            }
        });
        Self { running, thread: Some(thread) }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    _daemon: Daemon,
    _env: Environment,
}
impl Live {
    fn new(output_h: u32, notifications: usize) -> Self {
        Self::with_failure(output_h, notifications, false)
    }
    /// `failure`: a failed system update is on record (BL2571), so the notification centre pins its card.
    fn with_failure(output_h: u32, notifications: usize, failure: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            ["XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "SANKASI_NO_XWAYLAND", "HOME"]
                .into_iter()
                .map(|k| (k, sankasi_env::var_os(k)))
                .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("XDG_STATE_HOME", root.path().join("state"));
        if failure {
            let path = sankasi_system_errors::failed_update::state_path();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut record = sankasi_system_errors::failed_update::State::new();
            record.record_failure("24.12.1", 28, 1);
            record.save(&path).unwrap();
        }
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}).to_string(),
        )
        .unwrap();
        let daemon = Daemon::start(&runtime.join("sankasi-notifications.sock"), notifications);
        let cfg = OutputConfig { name: format!("BL1718-{output_h}"), physical_size: (W, output_h), scale: 1.0, ..Default::default() };
        let mut state = CompositorState::new(cfg.clone());
        state.display_modes.reduced_motion = true;
        state.cursor_position = (10.0, output_h as f64 - 10.0);
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut state, BACK, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: output_h }, 0, 0, None, String::new(),
        );
        sankasi_compositor::layer_shell::set_layer_buffer(
            &mut state,
            BACK,
            ClientBufferPixels { width: W, height: output_h, scale: 1, pixels: [40, 52, 64, 255].repeat((W * output_h) as usize) },
        );
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("HOME", root.path())
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { child: Process(child), socket, state, root, bar: BACK, _daemon: daemon, _env: env };
        live.wait(|l| l.state.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()));
        live.bar = live.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).unwrap().id;
        // the bar polls the daemon every 500 ms: let it have the list before the centre opens (an empty-at-open centre is the
        // compact one, BL1742)
        live.settle();
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(self.child.0.try_wait().unwrap().is_none(), "bar exited: {}", std::fs::read_to_string(self.root.path().join("bar.log")).unwrap());
    }
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(Instant::now() < until, "never ready: {}", std::fs::read_to_string(self.root.path().join("bar.log")).unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn panel(&self) -> Option<&sankasi_compositor::state::ShellSurfaceState> {
        self.state.shell_surfaces.values().find(|s| s.visible && s.namespace == "sankasi-notifications" && s.client_pixels.is_some())
    }
    fn open_notifications(&mut self) {
        let bar = self.bar;
        let mut point = None;
        self.wait(|this| {
            let trees = this.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else { return false };
            point = tree["children"].as_array().unwrap().iter()
                .find(|n| n["key"].as_str().is_some_and(|k| k.starts_with("bar-")) && n["name"].as_str().unwrap_or("").starts_with("Notifications"))
                .map(|n| (n["x"].as_f64().unwrap() + n["w"].as_f64().unwrap() / 2.0, 14.0));
            point.is_some()
        });
        let (x, y) = point.unwrap();
        let r = self.state.shell_surfaces[&bar].geometry;
        self.socket.send_pointer_to_layer(bar, (r.x, r.y), r.x as f64 + x, r.y as f64 + y, None);
        for pressed in [true, false] {
            self.socket.send_pointer_to_layer(bar, (r.x, r.y), r.x as f64 + x, r.y as f64 + y, Some((0x110, pressed)));
        }
        self.wait(|l| l.panel().is_some());
        self.settle();
    }
    fn wheel(&mut self, v: f64) {
        let id = self.panel().unwrap().id;
        let r = self.state.shell_surfaces[&id].geometry;
        let ev = ScrollEvent { source: ScrollSource::Wheel, v: Some(v), h: None, v120: Some(if v > 0.0 { 120 } else { -120 }), h120: None };
        self.socket.send_axis_to_layer(id, (r.x, r.y), r.x as f64 + 200.0, r.y as f64 + 200.0, &ev);
        self.settle();
    }
    fn key(&mut self, code: u32) {
        self.socket.send_keyboard_key(code, true, None, &mut self.state);
        self.socket.send_keyboard_key(code, false, None, &mut self.state);
        self.settle();
    }
    /// Pump until the panel commits pixels different from `before` (a loaded machine takes its time), then let it settle.
    fn wait_changed(&mut self, before: &ClientBufferPixels, what: &str) {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if self.panel().and_then(|p| p.client_pixels.as_ref()).is_some_and(|p| p.pixels != before.pixels) {
                break;
            }
            assert!(Instant::now() < until, "the panel never repainted after {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.settle();
    }
    fn pixels(&self) -> ClientBufferPixels {
        self.panel().unwrap().client_pixels.clone().unwrap()
    }
}
fn band(p: &ClientBufferPixels, y0: u32, y1: u32) -> Vec<u8> {
    p.pixels[((y0 * p.width) * 4) as usize..((y1 * p.width) * 4) as usize].to_vec()
}

/// BL1718: the popup surface's height is 70 % of the focused output (560 / 756 / 1008) with 30 notifications, and the
/// layout the popup uses reserves no more rows than fit.
#[test]
fn bl1718_live_notification_panel_height_follows_the_output() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // BL4384: 70 % of the output, never past 720 px
    for (output_h, want) in [(800u32, 560u32), (1080, 720), (1440, 720)] {
        let mut live = Live::new(output_h, 30);
        live.open_notifications();
        let got = live.panel().unwrap().geometry.height;
        assert_eq!(got, want, "output {output_h} px: notification panel height");
    }
}

/// BL1719: with 40 notifications at 1080 px the wheel and Page Down move the list, the header band is pixel-identical at
/// every step, End reaches the end (further scrolling changes nothing), and Home returns to the top.
#[test]
fn bl1719_live_wheel_and_keys_scroll_the_list_under_a_fixed_header() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(1080, 40);
    live.open_notifications();
    let top = live.pixels();
    let list_top = list_top() as u32;
    let header0 = band(&top, 0, list_top);
    live.wheel(120.0);
    let a = live.pixels();
    assert_eq!(band(&a, 0, list_top), header0, "header band is fixed while scrolling");
    assert_ne!(band(&a, list_top, list_top + 200), band(&top, list_top, list_top + 200), "wheel moved the list");
    live.key(109); // Page Down
    let b = live.pixels();
    assert_eq!(band(&b, 0, list_top), header0, "header band is fixed after Page Down");
    assert_ne!(band(&b, list_top, list_top + 200), band(&a, list_top, list_top + 200), "Page Down moved the list");
    live.key(107); // End
    let end = live.pixels();
    live.wheel(120.0);
    let past = live.pixels();
    assert_eq!(band(&past, list_top, list_top + 300), band(&end, list_top, list_top + 300), "End is the last position");
    live.key(102); // Home
    let home = live.pixels();
    // (the first row now carries the keyboard focus ring, so compare the rows below it)
    assert_eq!(band(&home, list_top + 90, list_top + 300), band(&top, list_top + 90, list_top + 300), "Home returns to the top");
    assert_ne!(band(&home, list_top + 90, list_top + 300), band(&end, list_top + 90, list_top + 300));
}

/// BL1742: no notifications: the panel is exactly list top plus the empty state, not the 70 % cap, and the active
/// segment is at least 1.5:1 against the trough in the committed pixels.
#[test]
fn bl1742_live_empty_centre_is_compact_and_active_segment_contrasts_with_the_trough() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(1080, 0);
    live.open_notifications();
    let want = (list_top() + NOTIF_EMPTY_H).ceil() as u32;
    assert_eq!(live.panel().unwrap().geometry.height, want, "empty panel height");
    let p = live.pixels();
    let at = |x: f32, y: f32| -> [u8; 3] {
        let i = (((y as u32) * p.width + x as u32) * 4) as usize;
        let a = p.pixels[i + 3].max(1) as f32 / 255.0;
        [0, 1, 2].map(|c| (p.pixels[i + c] as f32 / a).round().min(255.0) as u8)
    };
    let (x, tw) = (crate::today_consts::TAB_SIDE, p.width as f32 - 2.0 * crate::today_consts::TAB_SIDE);
    let mid = crate::today_consts::TAB_TOP + crate::today_consts::TAB_H / 2.0;
    let pill = at(x + tw / 4.0, mid);
    let trough = at(x + tw / 4.0, crate::today_consts::TAB_TOP + 1.0);
    assert!(sankasi_ui::theme::contrast(pill, trough) >= 1.5, "segment {pill:?} vs trough {trough:?}");
}
mod today_consts {
    // mirrors of the bar's layout constants (a bin unit test, bl1718_tests, asserts they still equal the real ones)
    pub const PAD: f32 = sankasi_top_bar_native::status_menu::PAD;
    pub const TAB_SIDE: f32 = PAD;
    pub const TAB_TOP: f32 = PAD + 28.0 + sankasi_top_bar_native::status_menu::SECTION_GAP;
    pub const TAB_H: f32 = 28.0;
}
const NOTIF_EMPTY_H: f32 = 126.0;
fn list_top() -> f32 {
    let gap = sankasi_top_bar_native::status_menu::SECTION_GAP;
    let dnd_top = today_consts::TAB_TOP + today_consts::TAB_H + gap;
    dnd_top + sankasi_top_bar_native::status_menu::TOGGLE_ROW_H + gap
}

/// The bounding box (x0, y0, x1, y1) of the pixels within `tol` of `c` in `frame`, below logical row `from_y`.
fn colour_box(frame: &ClientBufferPixels, c: [u8; 3], tol: i32, from_y: u32) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for y in from_y..frame.height {
        for x in 0..frame.width {
            let i = ((y * frame.width + x) * 4) as usize;
            if (0..3).all(|k| (frame.pixels[i + k] as i32 - c[k] as i32).abs() <= tol) {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((a, bb, cc, d)) => (a.min(x), bb.min(y), cc.max(x), d.max(y)),
                });
            }
        }
    }
    b
}

fn pixel(frame: &ClientBufferPixels, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * frame.width + x) * 4) as usize;
    [frame.pixels[i], frame.pixels[i + 1], frame.pixels[i + 2]]
}

/// BL2601: on the live notification centre with a failed update on record, the Retry Update button is `accent` at rest, `accent_hover`
/// while the pointer is on it (docs/design/system-errors.md section 3.4) and back at rest when the pointer leaves.
#[test]
fn bl2601_live_retry_update_button_shows_accent_hover_under_the_pointer() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::with_failure(1080, 0, true);
    live.open_notifications();
    let theme = sankasi_ui::theme::Theme::dark();
    let accent = theme.accent;
    let hover = theme.token("accent_hover").unwrap_or_else(|| {
        let m = |a: u8| (a as f32 + (255.0 - a as f32) * 0.12).round() as u8;
        [m(accent[0]), m(accent[1]), m(accent[2])]
    });
    let idle = live.pixels();
    let (x0, y0, x1, y1) = colour_box(&idle, accent, 3, 100).expect("the idle button is drawn in the accent");
    assert!(x1 - x0 > 60 && y1 - y0 >= 24, "the button box {x0},{y0}..{x1},{y1}");
    let probe = (x0 + 3, y0 + 3);
    assert!(pixel(&idle, probe.0, probe.1).iter().zip(accent).all(|(a, b)| (*a as i32 - b as i32).abs() <= 3), "idle is accent");
    // the pointer onto the button
    let id = live.panel().unwrap().id;
    let r = live.state.shell_surfaces[&id].geometry;
    let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
    live.socket.send_pointer_to_layer(id, (r.x, r.y), r.x as f64 + cx as f64, r.y as f64 + cy as f64, None);
    live.wait_changed(&idle, "the pointer entering the button");
    let hovered = live.pixels();
    let p = pixel(&hovered, probe.0, probe.1);
    assert!((0..3).all(|k| (p[k] as i32 - hover[k] as i32).abs() <= 3), "hovered {p:?} against accent_hover {hover:?}");
    assert_ne!(p, pixel(&idle, probe.0, probe.1));
    // and away again: the header, off the button
    live.socket.send_pointer_to_layer(id, (r.x, r.y), r.x as f64 + 40.0, r.y as f64 + 6.0, None);
    live.wait_changed(&hovered, "the pointer leaving the button");
    let left = live.pixels();
    let q = pixel(&left, probe.0, probe.1);
    assert!((0..3).all(|k| (q[k] as i32 - accent[k] as i32).abs() <= 3), "left {q:?} against accent {accent:?}");
}
