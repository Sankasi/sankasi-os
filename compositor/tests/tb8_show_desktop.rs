//! TB8: clicking the ShowDesktop button on the real sankasi-top-bar binary
//! sends `show-desktop` over the compositor's launch socket, and the
//! compositor toggles show-desktop mode (minimises all windows).
//!
//! This test spawns the real bar binary against a headless compositor,
//! maps a real xdg_toplevel window, clicks the ShowDesktop button via
//! pointer delivery through WaylandSocket, and asserts that:
//! 1. The bar process is still alive after the click.
//! 2. The window becomes minimised (show-desktop active).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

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

// --- Inline xdg_toplevel client (same pattern as tb11) ---

#[derive(Default)]
struct ToplevelClient {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ToplevelClient {
    fn event(
        s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event,
        _: &(), _: &Connection, qh: &QueueHandle<Self>,
    ) {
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

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ToplevelClient {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e { wm.pong(serial); }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for ToplevelClient {
    fn event(s: &mut Self, xs: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e { xs.ack_configure(serial); s.configured = true; }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for ToplevelClient {
    fn event(_: &mut Self, _: &xdg_toplevel::XdgToplevel, _: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(ToplevelClient: wl_compositor::WlCompositor);
delegate_noop!(ToplevelClient: wl_shm::WlShm);
delegate_noop!(ToplevelClient: wl_shm_pool::WlShmPool);
delegate_noop!(ToplevelClient: wl_buffer::WlBuffer);
delegate_noop!(ToplevelClient: wl_surface::WlSurface);
delegate_noop!(ToplevelClient: wl_callback::WlCallback);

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
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tb8-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let sock_name = format!("wayland-tb8-{}", tag);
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

/// Spawn a real xdg_toplevel window on the fixture's compositor.
fn spawn_window(f: &mut Fixture) {
    use std::os::unix::net::UnixStream;
    let socket_path = f.sock.socket_path().to_path_buf();
    let stream = UnixStream::connect(&socket_path).unwrap();
    let conn = Connection::from_socket(stream).unwrap();
    let mut client = ToplevelClient::default();
    let mut eq = conn.new_event_queue();
    let qh = eq.handle();
    conn.display().get_registry(&qh, ());
    eq.roundtrip(&mut client).unwrap();

    let comp = client.compositor.as_ref().unwrap();
    let surface = comp.create_surface(&qh, ());
    let wm = client.wm.as_ref().unwrap();
    let xdg = wm.get_xdg_surface(&surface, &qh, ());
    let tl = xdg.get_toplevel(&qh, ());
    tl.set_title("TB8 Test Window".into());
    surface.commit();
    eq.roundtrip(&mut client).unwrap();

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) {
        eq.dispatch_pending(&mut client).unwrap();
        f.sock.poll_clients(&mut f.state).unwrap();
        f.sock.answer_inspections(&f.state);
        f.sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)), &[],
        );
        if client.configured { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(client.configured, "window must be configured");

    // Create and attach a solid-colour buffer so the window is mapped.
    use std::io::Write;
    let shm_file = tempfile::tempfile().unwrap();
    let w = 64i32;
    let h = 64i32;
    let px: Vec<u8> = (0..w * h)
        .flat_map(|_| [0x44u8, 0x88u8, 0xCCu8, 255u8])
        .collect();
    (&shm_file).write_all(&px).unwrap();
    let shm = client.shm.as_ref().unwrap();
    let pool = shm.create_pool(shm_file.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, w, h);
    surface.commit();
    eq.roundtrip(&mut client).unwrap();
    f.pump(3, |_| false);
}

#[test]
fn show_desktop_button_minimises_window() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("click");

    spawn_window(&mut f);

    let has_visible = f.state.windows.values().any(|w| !w.minimized);
    assert!(has_visible, "test window must be visible before show-desktop click");

    // ShowDesktop is rightmost 28×28 button at x = 1920 - 8 - 28 = 1884, centred at (1898, 14).
    let sd_x = 1920.0 - 8.0 - 28.0 / 2.0;
    let sd_y = 28.0 / 2.0;

    f.click_bar(sd_x, sd_y);
    f.pump(3, |_| false);

    let all_minimised = f.state.windows.values().all(|w| w.minimized);
    let show_desktop_active = f.state.show_desktop;
    assert!(
        all_minimised || show_desktop_active,
        "show-desktop click must minimise windows or set show_desktop flag"
    );

    let bar_alive = f._bar.0.try_wait().unwrap().is_none();
    assert!(bar_alive, "bar process must survive show-desktop click");
}

#[test]
fn show_desktop_button_survives_without_socket() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("XDG_RUNTIME_DIR");
    let mut f = setup("no-socket");

    let sd_x = 1920.0 - 8.0 - 28.0 / 2.0;
    let sd_y = 28.0 / 2.0;
    f.click_bar(sd_x, sd_y);
    f.pump(2, |_| false);

    let bar_alive = f._bar.0.try_wait().unwrap().is_none();
    assert!(bar_alive, "bar must survive show-desktop click even without launch socket");
}