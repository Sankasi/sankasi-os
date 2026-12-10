//! TB10: every top-bar menu opens and closes by keyboard and pointer.
//!
//! Each test spawns the real `sankasi-top-bar` binary against a headless test
//! compositor, delivers real pointer clicks or key events through WaylandSocket,
//! pumps until the BAR creates (or removes) its popup layer-shell surface, and
//! asserts the surface appeared/disappeared. No shortcuts: the bar must actually
//! handle the event and create/destroy the popup itself.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A real xdg_toplevel client with an app id, mapped and focused: the app menu of the bar is disabled until some app has the
/// focus ("app menu is disabled: no app is focused"), so the app-menu tests need one. It runs on its own thread, answers the
/// compositor while the test pumps, and ends when its `AppWindow` is dropped.
mod app_client {
    use std::os::fd::AsFd;
    use std::sync::mpsc;
    use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
    use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    #[derive(Default)]
    struct C {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm: Option<xdg_wm_base::XdgWmBase>,
        configured: bool,
    }
    impl Dispatch<wl_registry::WlRegistry, ()> for C {
        fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            if let wl_registry::Event::Global { name, interface, .. } = e {
                match interface.as_str() {
                    "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                    "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                    "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for C {
        fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_wm_base::Event::Ping { serial } = e {
                wm.pong(serial);
            }
        }
    }
    impl Dispatch<xdg_surface::XdgSurface, ()> for C {
        fn event(s: &mut Self, xs: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_surface::Event::Configure { serial } = e {
                xs.ack_configure(serial);
                s.configured = true;
            }
        }
    }
    delegate_noop!(C: ignore wl_compositor::WlCompositor);
    delegate_noop!(C: ignore wl_surface::WlSurface);
    delegate_noop!(C: ignore wl_shm::WlShm);
    delegate_noop!(C: ignore wl_shm_pool::WlShmPool);
    delegate_noop!(C: ignore wl_buffer::WlBuffer);
    delegate_noop!(C: ignore xdg_toplevel::XdgToplevel);

    pub struct AppWindow {
        stop: Option<mpsc::Sender<()>>,
        handle: Option<std::thread::JoinHandle<()>>,
    }
    impl Drop for AppWindow {
        fn drop(&mut self) {
            drop(self.stop.take());
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    pub fn open(socket: std::path::PathBuf, app_id: &str) -> AppWindow {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let app_id = app_id.to_string();
        let handle = std::thread::spawn(move || {
            let Ok(stream) = std::os::unix::net::UnixStream::connect(&socket) else { return };
            let Ok(conn) = Connection::from_socket(stream) else { return };
            let mut q = conn.new_event_queue::<C>();
            let qh = q.handle();
            conn.display().get_registry(&qh, ());
            let mut c = C::default();
            if q.roundtrip(&mut c).is_err() {
                return;
            }
            let (Some(comp), Some(shm), Some(wm)) = (c.compositor.clone(), c.shm.clone(), c.wm.clone()) else { return };
            let surface = comp.create_surface(&qh, ());
            let xs = wm.get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id(app_id.clone());
            top.set_title(format!("TB10 {app_id}"));
            surface.commit();
            let _ = conn.flush();
            // configure arrives while the test pumps the compositor
            let t0 = std::time::Instant::now();
            while !c.configured && t0.elapsed() < std::time::Duration::from_secs(15) {
                if q.dispatch_pending(&mut c).is_err() {
                    return;
                }
                if let Some(g) = conn.prepare_read() {
                    use std::os::fd::AsRawFd;
                    let mut pfd = libc::pollfd { fd: g.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    if unsafe { libc::poll(&mut pfd, 1, 50) } > 0 {
                        let _ = g.read();
                    }
                }
            }
            let (w, h) = (64i32, 64i32);
            let Ok(file) = tempfile::tempfile() else { return };
            let _ = file.set_len((w * h * 4) as u64);
            let pool = shm.create_pool(file.as_fd(), w * h * 4, &qh, ());
            let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            let _ = conn.flush();
            loop {
                if !matches!(stop_rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    break;
                }
                if q.dispatch_pending(&mut c).is_err() {
                    break;
                }
                if let Some(g) = conn.prepare_read() {
                    use std::os::fd::AsRawFd;
                    let mut pfd = libc::pollfd { fd: g.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    if unsafe { libc::poll(&mut pfd, 1, 50) } > 0 {
                        let _ = g.read();
                    }
                }
                let _ = conn.flush();
            }
        });
        AppWindow { stop: Some(stop_tx), handle: Some(handle) }
    }
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Build the native top bar binary and return its path.
fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args([
            "build",
            "-j",
            "8",
            "--quiet",
            "-p",
            "sankasi-top-bar-native",
            "--bin",
            "sankasi-top-bar",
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
    /// an app with the focus, for the tests of the app menu (`with_focused_app`)
    _app: Option<app_client::AppWindow>,
}

impl Fixture {
    /// Map an app window and wait until it has the focus and the bar has heard of it (the bar's app menu is enabled by
    /// the focused app's id).
    fn with_focused_app(&mut self) {
        let socket = self.sock.socket_path().to_path_buf();
        // BL2979: the bar omits the app menu of an app that publishes none, so this app publishes one (as the real apps do) before it maps
        let model = sankasi_appmenu::Model {
            groups: vec![sankasi_appmenu::Group {
                title: "File".into(),
                items: vec![sankasi_appmenu::Item { label: "New".into(), command: "new".into(), shortcut: Some("Ctrl+N".into()), separator: false, enabled: true }],
            }],
        };
        sankasi_appmenu::publish(&self.tmp.join("rt"), "com.tb10.app", &model).expect("publish the app's menu model");
        self._app = Some(app_client::open(socket, "com.tb10.app"));
        assert!(
            self.pump(20, |st| st.windows.values().any(|w| w.app_id == "com.tb10.app" && w.focused)),
            "the app window did not map with the focus"
        );
        // the bar learns the focus through the foreign-toplevel events: let it process them
        self.pump(2, |_| false);
    }

    /// Pump the compositor event loop for up to `secs` seconds, calling `done` each
    /// iteration. Returns true if `done` returned true before timeout.
    fn pump(&mut self, secs: u64, mut done: impl FnMut(&CompositorState) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            // the windows reach the bar's foreign-toplevel manager through this (the main loop does it every pass)
            self.sock.sync_window_list(&self.state);
            self.sock.send_frame_callbacks(
                Some(sankasi_compositor::backend::Presented::now(0)),
                &[],
            );
            if done(&self.state) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// Find the ShellSurfaceId of the top bar (TopBar kind, client_drawn).
    fn top_bar_id(&self) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .iter()
            .find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn)
            .map(|(id, _)| *id)
    }

    /// Count visible overlay/control-centre popup surfaces created by the bar.
    fn popup_count(&self) -> usize {
        self.state
            .shell_surfaces
            .values()
            .filter(|s| {
                matches!(s.kind, ShellKind::Launcher)
                    && s.visible
                    && s.client_drawn
            })
            .count()
    }

    /// Click at logical (x, y) on the top bar surface, delivering real pointer
    /// enter + motion + button events through the compositor. Each event is
    /// followed by a short pump so the client processes it before the next one
    /// arrives — without this the bar's event queue sees motion+button in one
    /// dispatch batch and may skip the enter/motion that sets pointer_x/y.
    fn click_bar(&mut self, x: f64, y: f64) {
        let id = self.top_bar_id().expect("top bar surface exists");
        let g = self.state.shell_surfaces[&id].geometry;
        let px = g.x as f64 + x;
        let py = g.y as f64 + y;
        // Motion / enter first.
        self.sock
            .send_pointer_to_layer(id, (g.x, g.y), px, py, None);
        self.pump(1, |_| false);
        // Button press.
        self.sock
            .send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, true)));
        self.pump(1, |_| false);
        // Button release.
        self.sock
            .send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, false)));
    }

    /// Press and release a key (evdev keycode) with no modifiers.
    fn press_key(&mut self, keycode: u32) {
        self.sock
            .send_keyboard_key(keycode, true, None, &mut self.state);
        self.sock
            .send_keyboard_key(keycode, false, None, &mut self.state);
    }
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tb10-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    // XDG_RUNTIME_DIR must be set BEFORE bind_with_output so the socket is created
    // in this directory where the bar binary will look for it.
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    // Unique socket name per test to avoid races when tests run in parallel.
    let sock_name = format!("wayland-tb10-{}", tag);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    // Disable the shell filter so the native top bar can bind zwlr_layer_shell_v1
    // without a broker connection (headless test, no session).
    sock.shell_filter_off_for_tests();
    let display = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Verify the socket file exists before spawning the bar.
    let sock_path = sock.socket_path().to_path_buf();
    assert!(
        sock_path.exists(),
        "compositor socket {:?} must exist before spawning bar",
        sock_path
    );

    // Spawn the real native top bar binary.
    let bin = native_top_bar_bin();
    let bar = Command::new(&bin)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("RUST_LOG", "sankasi_top_bar_native=debug")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("top-bar.log")).unwrap())
        .spawn()
        .expect("spawn sankasi-top-bar");

    let mut f = Fixture {
        sock,
        state,
        _bar: Kill(bar),
        tmp,
        _app: None,
    };

    // Pump the compositor WHILE the bar connects and draws its first frame.
    // The compositor must accept the connection and process registry requests
    // during this window; without pumping, the bar's connect() blocks forever.
    assert!(
        f.pump(30, |st| st
            .shell_surfaces
            .values()
            .any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)),
        "native top bar appeared on the desktop (socket={:?}, display={})",
        sock_path,
        display
    );
    // Extra settle time for layout computation.
    f.pump(2, |_| false);
    f
}

// Button centres come from the layout the bar itself writes (`$XDG_RUNTIME_DIR/sankasi/top-bar-layout.json`: kind, x, w per
// element), the same file the the test machine checks read through bar-layout.sh. The test used to recompute the layout from constants
// (edge pad 8, 28 px buttons, 4 px gaps, a 70 px clock) and every bar layout change broke it: the app menu click landed
// between buttons and the right cluster was off by a whole button.
const BAR_H: f64 = 28.0;

fn bar_centre(kind: &str) -> (f64, f64) {
    let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"))
        .join("sankasi")
        .join("top-bar-layout.json");
    let t0 = std::time::Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(e) = items.iter().find(|e| e["kind"] == kind) {
                    let (x, w) = (e["x"].as_f64().unwrap_or(0.0), e["w"].as_f64().unwrap_or(0.0));
                    return (x + w / 2.0, BAR_H / 2.0);
                }
            }
        }
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(5),
            "the bar's layout file {} has no '{kind}' element",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn grid_centre() -> (f64, f64) {
    bar_centre("appgrid")
}

fn app_menu_centre() -> (f64, f64) {
    bar_centre("appmenu")
}

fn wifi_centre() -> (f64, f64) {
    bar_centre("wifi")
}

fn notifications_centre() -> (f64, f64) {
    bar_centre("notifications")
}

fn power_centre() -> (f64, f64) {
    bar_centre("power")
}

fn user_centre() -> (f64, f64) {
    bar_centre("user")
}

#[test]
fn logo_menu_opens_and_closes_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("logo");
    let (cx, cy) = grid_centre();

    // Click app grid → bar should create a popup overlay surface.
    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking app grid opened no popup"
    );

    // Click again → bar should destroy the popup.
    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "second click on app grid did not close the popup"
    );
}

#[test]
fn app_menu_opens_and_closes_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("appmenu");
    f.with_focused_app();
    let (cx, cy) = app_menu_centre();

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking app menu button opened no popup"
    );

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "second click on app menu did not close the popup"
    );
}

#[test]
fn wifi_menu_opens_and_closes_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("wifi");
    let (cx, cy) = wifi_centre();

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking Wi-Fi button opened no popup"
    );

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "second click on Wi-Fi did not close the popup"
    );
}

#[test]
fn notifications_panel_opens_and_closes_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("notif");
    let (cx, cy) = notifications_centre();

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking notifications bell opened no popup"
    );

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "second click on notifications did not close the popup"
    );
}

#[test]
fn power_button_opens_control_centre_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("power");
    let (cx, cy) = power_centre();

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking power button opened no control centre"
    );

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "second click on power did not close control centre"
    );
}

#[test]
fn control_centre_opens_by_pointer_and_closes_by_escape() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("ctrlcentre");
    let (cx, cy) = user_centre();

    // Click user avatar → open control centre.
    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "clicking user avatar opened no control centre"
    );

    // Escape (keycode 1) → bar should close the popup.
    f.press_key(1);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "Escape did not close the control centre"
    );
}

#[test]
fn escape_closes_any_open_top_bar_menu() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("esc-any");

    // Open launcher popup via click, then close via Escape.
    let (hx, hy) = grid_centre();
    f.click_bar(hx, hy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "launcher popup did not open for Escape test"
    );
    f.press_key(1); // Escape
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "Escape did not close the launcher popup"
    );

    // Open Wi-Fi menu via click, then close via Escape.
    let (wx, wy) = wifi_centre();
    f.click_bar(wx, wy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "Wi-Fi menu did not open for Escape test"
    );
    f.press_key(1);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher) && s.visible && s.client_drawn)),
        "Escape did not close the Wi-Fi menu"
    );
}

#[test]
fn only_one_popup_open_at_a_time() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("single");

    // Open launcher popup.
    let (hx, hy) = grid_centre();
    f.click_bar(hx, hy);
    assert!(
        f.pump(10, |st| st.popup_surface_count() >= 1),
        "launcher popup did not open"
    );

    // Open Wi-Fi menu — bar must close launcher popup first (only one at a time).
    let (wx, wy) = wifi_centre();
    f.click_bar(wx, wy);
    assert!(
        f.pump(10, |st| {
            let popups: Vec<_> = st
                .shell_surfaces
                .values()
                .filter(|s| {
                    matches!(s.kind, ShellKind::Launcher)
                        && s.visible
                        && s.client_drawn
                })
                .collect();
            popups.len() == 1
        }),
        "opening Wi-Fi menu did not close launcher popup (expected exactly 1 popup)"
    );

    // Close remaining popup.
    f.click_bar(wx, wy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .filter(|s| {
                matches!(s.kind, ShellKind::Launcher)
                    && s.visible
                    && s.client_drawn
            })
            .count()
            == 0),
        "final click did not close the last popup"
    );
}

// ── Volume menu ────────────────────────────────────────────────────────

fn volume_centre() -> (f64, f64) {
    bar_centre("volume")
}

#[test]
fn volume_menu_opens_and_closes_by_pointer() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("volume");
    let (cx, cy) = volume_centre();

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher)
                && s.visible && s.client_drawn)),
        "clicking volume button opened no popup"
    );

    f.click_bar(cx, cy);
    assert!(
        f.pump(10, |st| !st
            .shell_surfaces
            .values()
            .any(|s| matches!(s.kind, ShellKind::Launcher)
                && s.visible && s.client_drawn)),
        "second click on volume did not close the popup"
    );
}

// NOTE: Super+Space keyboard shortcut is tested in input/mod.rs unit tests
// (super_space_toggles_the_launcher_package_and_nothing_of_the_compositors_own).
// The headless real-binary test cannot exercise it because package_launcher::toggle()
// spawns an external helper binary that doesn't exist in the test environment.

// ── Outside click closes popup ─────────────────────────────────────────

#[test]
fn click_outside_closes_open_popup() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("outside-click");

    // Open launcher popup.
    let (hx, hy) = grid_centre();
    f.click_bar(hx, hy);
    assert!(
        f.pump(10, |st| st.popup_surface_count() >= 1),
        "launcher popup did not open for outside-click test"
    );

    // A click outside the bar and its popup (on the desktop or a window): the compositor takes the keyboard from the bar
    // (DG2, `unfocus_top_bar`, what the main loop does on such a click), the bar hears wl_keyboard.leave and closes the
    // popup. The test used to click an empty spot of the BAR, but a click on the bar itself is a bar click (the trigger
    // buttons toggle), not an outside click.
    f.sock.unfocus_top_bar(&mut f.state);
    assert!(
        f.pump(10, |st| st.popup_surface_count() == 0),
        "clicking outside did not close the popup"
    );
}

// ── All menus respond to Escape ────────────────────────────────────────

#[test]
fn every_menu_closes_by_escape() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());

    // Test each button position: open by click, close by Escape.
    let buttons: &[(&str, fn() -> (f64, f64))] = &[
        ("appgrid", grid_centre),
        ("appmenu", app_menu_centre),
        ("wifi", wifi_centre),
        ("notif", notifications_centre),
        ("power", power_centre),
        ("user", user_centre),
        ("volume", volume_centre),
    ];

    for &(name, pos_fn) in buttons {
        let mut f = setup(&format!("esc-{}", name));
        if name == "appmenu" {
            f.with_focused_app();
        }
        let (cx, cy) = pos_fn();

        f.click_bar(cx, cy);
        assert!(
            f.pump(10, |st| st.popup_surface_count() >= 1),
            "{} menu did not open", name
        );

        f.press_key(1); // Escape
        assert!(
            f.pump(10, |st| st.popup_surface_count() == 0),
            "Escape did not close {} menu", name
        );
    }
}

// Helper trait to count popup surfaces on CompositorState without importing internals.
trait PopupCount {
    fn popup_surface_count(&self) -> usize;
}
impl PopupCount for CompositorState {
    fn popup_surface_count(&self) -> usize {
        self.shell_surfaces
            .values()
            .filter(|s| {
                matches!(s.kind, ShellKind::Launcher)
                    && s.visible
                    && s.client_drawn
            })
            .count()
    }
}
// ── BL3550: the bar gets the keyboard even when the compositor remembers it as having it ──────────────

/// A Super tap on a fresh session (nothing before it): the compositor sends the bar a Super press and release and gives it the keyboard
/// (`focus_top_bar`). The remembered on-demand focus said "the bar already has it" while the seat's keyboard focus was on nobody (a window
/// that had the keys closed, a consent question that took them: `blur_for_consent`), so the keyboard was never given and the launcher
/// opened only after a key or a click had cleared the memory. Reproduced on the test machine in the compositor log: "the Super tap went to the top
/// bar's launcher" with no "on-demand keyboard focus" line after it.
#[test]
fn bl3550_a_super_tap_opens_the_launcher_when_the_remembered_focus_is_stale() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("bl3550");
    // the bar has the keyboard (and the compositor remembers it), then the seat's focus goes to nobody without the memory being cleared
    let bar = f.top_bar_id().expect("the bar");
    f.sock.focus_top_bar();
    f.pump(1, |_| false);
    assert_eq!(f.sock.keyboard_focus_layer_id(), Some(bar), "the bar has the keyboard to begin with");
    f.sock.blur_for_consent();
    f.pump(1, |_| false);
    assert_eq!(f.sock.keyboard_focus_layer_id(), None, "the seat's focus is on nobody now, the memory still says the bar");
    // the first event of the session is a Super tap: what `super_tap` does with no Home app is `focus_top_bar` and the press and release
    f.sock.focus_top_bar();
    assert_eq!(f.sock.keyboard_focus_layer_id(), Some(bar), "the bar was given the keyboard again");
    f.sock.send_keyboard_key(125, true, None, &mut f.state);
    f.sock.send_keyboard_key(125, false, None, &mut f.state);
    assert!(
        f.pump(10, |st| st.popup_surface_count() >= 1),
        "the launcher did not open on the first Super tap"
    );
}
