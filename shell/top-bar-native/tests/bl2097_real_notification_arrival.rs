//! BL2097: real notification arrival stability. The real `sankasi-notifications` daemon on a private session bus, the real bar under a
//! headless compositor, notifications sent over D-Bus (`org.freedesktop.Notifications.Notify`, as notify-send does) while the centre is
//! open: scrolled, the rows being read stay where they are; at the top, the rows shift once by what was added.
use sankasi_compositor::{
    inspect::A11y,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ScrollEvent, ScrollSource, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const W: u32 = 1280;
const H: u32 = 1080;
const BACK: ShellSurfaceId = ShellSurfaceId(2097000);
static SERIAL: Mutex<()> = Mutex::new(());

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

fn repo() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The real notification daemon binary (built here: it is another package's binary).
fn daemon_bin() -> std::path::PathBuf {
    let st = Command::new(env!("CARGO"))
        .args(["build", "-j", "8", "--quiet", "-p", "sankasi-notifications", "--bin", "sankasi-notifications"])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-notifications");
    assert!(st.success(), "cargo build sankasi-notifications");
    let target = std::env::var("CARGO_TARGET_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| repo().join("target"));
    target.join("debug").join("sankasi-notifications")
}

struct Live {
    bar_child: Process,
    _daemon: Process,
    _bus: Process,
    bus_address: String,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    sent: usize,
    _env: Environment,
}

impl Live {
    fn new(reduce_motion: bool) -> Option<Self> {
        // a private session bus
        let mut bus = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut line = String::new();
        {
            use std::io::BufRead;
            std::io::BufReader::new(bus.stdout.take().unwrap()).read_line(&mut line).ok()?;
        }
        let bus_address = line.trim().to_string();
        let bus = Process(bus);
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(["XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND", "HOME", "DBUS_SESSION_BUS_ADDRESS"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &bus_address);
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({"theme_mode":"dark","reduce_motion":reduce_motion,"theme":{"reduce_motion":reduce_motion},"pinned_apps":[]}).to_string(),
        )
        .unwrap();
        let daemon = Command::new(daemon_bin())
            .env("HOME", root.path())
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("DBUS_SESSION_BUS_ADDRESS", &bus_address)
            .env("SANKASI_NOTIFICATIONS_SOCKET", runtime.join("sankasi-notifications.sock"))
            .env("WAYLAND_DISPLAY", "no-such-display")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("daemon.log")).unwrap())
            .spawn()
            .ok()?;
        let cfg = OutputConfig { name: "BL2097".into(), physical_size: (W, H), scale: 1.0, ..Default::default() };
        let mut state = CompositorState::new(cfg.clone());
        state.display_modes.reduced_motion = reduce_motion;
        state.cursor_position = (10.0, H as f64 - 10.0);
        sankasi_compositor::layer_shell::register_layer_surface(&mut state, BACK, ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 0, 0, None, String::new());
        sankasi_compositor::layer_shell::set_layer_buffer(&mut state, BACK, ClientBufferPixels { width: W, height: H, scale: 1, pixels: [40, 52, 64, 255].repeat((W * H) as usize) });
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let bar_child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("HOME", root.path())
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", &bus_address)
            .env("SANKASI_TOPBAR_DEBUG", "1")
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { bar_child: Process(bar_child), _daemon: Process(daemon), _bus: bus, bus_address, socket, state, root, bar: BACK, sent: 0, _env: env };
        live.wait(|l| l.state.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()));
        live.bar = live.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).unwrap().id;
        // the daemon is up when it owns its name
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let ok = Command::new("busctl").args(["--address", &live.bus_address, "--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "GetServerInformation"]).output().map(|o| o.status.success()).unwrap_or(false);
            if ok {
                break;
            }
            assert!(Instant::now() < end, "the notification daemon never took its name: {}", std::fs::read_to_string(live.root.path().join("daemon.log")).unwrap_or_default());
            live.pump();
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(live)
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(self.bar_child.0.try_wait().unwrap().is_none(), "bar exited: {}", self.log());
    }
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(Instant::now() < until, "never ready: {}", self.log());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn settle(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// notify-send over the private bus: one notification from `app`.
    fn notify(&mut self, app: &str, summary: &str) {
        self.sent += 1;
        let out = Command::new("busctl")
            .args(["--address", &self.bus_address, "--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", "susssasa{sv}i", app, "0", "", summary, "A line of body text", "0", "0", "600000"])
            .output()
            .expect("busctl");
        assert!(out.status.success(), "Notify failed: {}", String::from_utf8_lossy(&out.stderr));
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
        self.settle(800);
    }
    fn wheel(&mut self, v: f64) {
        let id = self.panel().unwrap().id;
        let r = self.state.shell_surfaces[&id].geometry;
        // the pointer must be over the popup (an enter and a motion) before the wheel counts for it
        self.socket.send_pointer_to_layer(id, (r.x, r.y), r.x as f64 + 200.0, r.y as f64 + 200.0, None);
        self.settle(100);
        let ev = ScrollEvent { source: ScrollSource::Finger, v: Some(v), h: None, v120: None, h120: None };
        self.socket.send_axis_to_layer(id, (r.x, r.y), r.x as f64 + 200.0, r.y as f64 + 200.0, &ev);
        self.settle(300);
    }
    fn pixels(&self) -> ClientBufferPixels {
        self.panel().unwrap().client_pixels.clone().unwrap()
    }
}

/// The popup's pixels between rows `y0..y1` (full width).
fn save(name: &str, p: &ClientBufferPixels) {
    let Ok(dir) = std::env::var("BL2097_EVIDENCE_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut enc = png::Encoder::new(std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap(), p.width, p.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let rgba: Vec<u8> = p.pixels.chunks_exact(4).flat_map(|q| { let a = q[3] as u32; let c = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 }; [c(q[0]), c(q[1]), c(q[2]), q[3]] }).collect();
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

/// Whether two bands are the same picture: the mean absolute channel difference is under 1/255 (anti-aliasing is stable, a moved row is not).
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / (a.len() as f64) < 1.0
}

fn band(p: &ClientBufferPixels, y0: u32, y1: u32) -> Vec<u8> {
    p.pixels[((y0.min(p.height) * p.width) * 4) as usize..((y1.min(p.height) * p.width) * 4) as usize].to_vec()
}

/// The centre scrolled 80 px (a touchpad scroll through the bar's real input path: the pointer over the popup, then a finger axis), three
/// notifications arrive through the real daemon: the rows being read have not moved.
/// (The arrival's settle animation has no motion token yet: it waits on design, so only the positions are asserted.)
#[test]

fn bl2097_three_notifications_over_dbus_do_not_move_the_rows_being_read() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut live) = Live::new(true) else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    // a list that scrolls: twenty-six apps, two notifications each (collapsed groups: 38 px each, more than the panel shows)
    for app in 0..26 {
        for n in 0..2 {
            live.notify(&format!("App {app}"), &format!("Item {app}.{n}"));
        }
    }
    live.settle(1500); // the bar polls the daemon
    live.open_notifications();
    let top = live.pixels();
    save("scroll-top.png", &top);
    let (w, h) = (top.width, top.height);
    // scroll the list down 80 px with the wheel (a touchpad scroll through the bar's real input path)
    live.wheel(80.0);
    live.settle(700);
    let scrolled = live.pixels();
    save("scrolled.png", &scrolled);
    let dbg = std::fs::read_to_string(live.root.path().join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default();
    assert!(band(&scrolled, 0, h) != band(&top, 0, h), "the wheel scrolled the list; wheel lines: {:?}", dbg.lines().filter(|l| l.contains("wheel")).collect::<Vec<_>>());
    // the list area, under the header: the rows being read
    let list_top = (h / 4).max(150);
    let before = band(&scrolled, list_top, h - 8);
    // three notifications arrive through the real daemon, from apps already in the list and from a new one
    live.notify("App 3", "Arrived 1");
    live.notify("App 6", "Arrived 2");
    live.notify("Brand new app", "Arrived 3");
    live.settle(1500);
    let after = live.pixels();
    assert_eq!((after.width, after.height), (w, h), "the panel keeps its size");
    // the rows being read are where they were: the whole list viewport is the same pixels
    assert!(same(&band(&after, list_top, h - 8), &before), "the visible rows moved after three arrivals");
}

#[test]
fn bl2097_at_the_top_the_rows_shift_once() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut live) = Live::new(true) else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    for app in 0..26 {
        for n in 0..2 {
            live.notify(&format!("App {app}"), &format!("Item {app}.{n}"));
        }
    }
    live.settle(1500);
    live.open_notifications();
    let top = live.pixels();
    let (w, h) = (top.width, top.height);
    live.notify("Brand new app", "Arrived at the top");
    live.settle(1500);
    let after = live.pixels();
    save("top-before.png", &top);
    save("top-after.png", &after);
    let list_top = (h / 4).max(150);
    let probe = 36u32;
    // the first group header before the arrival now sits lower by one constant shift d, and so does a row further down
    let header_before = band(&top, list_top + 4, list_top + 4 + probe);
    let lower_before = band(&top, list_top + 140, list_top + 140 + probe);
    let shifts: Vec<u32> = (20..260u32).filter(|d| same(&band(&after, list_top + 4 + d, list_top + 4 + d + probe), &header_before)).collect();
    assert!(!shifts.is_empty(), "the old first header is below the new row after the arrival");
    let d = shifts[0];
    assert!(same(&band(&after, list_top + 140 + d, list_top + 140 + d + probe), &lower_before), "a row further down moved by the same {d} px: the list shifted once");
    assert_eq!(d, 38, "by the height of the group that arrived");
    let _ = w;
}
