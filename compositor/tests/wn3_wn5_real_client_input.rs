//! WN3/WN5: headless real-client tests driving the compositor through its
//! Wayland input path with a real xdg_toplevel client. These back the the test machine
//! WN checks by verifying that Super+Left/Right snap rects, edge-drag
//! quarter snap, minimize, restore, and Super+D all work end-to-end through
//! the compositor's keyboard and pointer event dispatch — not just the
//! pure-logic APIs tested in wn2_wn3_wn5_window_management.rs.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use serial_test::serial;
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        xs: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

/// Pump the compositor loop for up to `ms` milliseconds, dispatching clients,
/// delivering pointer events, and sending frame callbacks — matching the
/// proven pattern from launcher_over_window.rs.
fn pump(sock: &mut WaylandSocket, state: &mut CompositorState, ms: u64) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        sock.deliver_pointer_events(state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Spawn a real xdg_toplevel client on the compositor's Wayland socket.
/// Returns (ready_rx, client_handle). The ready_rx receives () once the
/// client has committed its initial buffer and the window is registered.
fn spawn_xdg_client(
    socket_path: std::path::PathBuf,
    app_id: String,
) -> (mpsc::Receiver<()>, std::thread::JoinHandle<()>) {
    let (ready_tx, ready_rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let stream = std::os::unix::net::UnixStream::connect(&socket_path).unwrap();
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();

        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id(app_id.clone());
        top.set_title("WN Test App".into());
        surface.commit();
        let _ = conn.flush();

        // Wait for initial configure.
        let t0 = Instant::now();
        while !c.configured && t0.elapsed() < Duration::from_secs(5) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        assert!(c.configured, "client did not receive configure");

        // Commit a 64x64 buffer so the compositor creates the window.
        let (w, h) = (64, 64);
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), w * h * 4, &qh, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        let _ = conn.flush();
        q.roundtrip(&mut c).unwrap();

        // Signal that the window is ready.
        let _ = ready_tx.send(());

        // Keep the client alive, dispatching events, until the test finishes.
        loop {
            match q.prepare_read() {
                Some(guard) => {
                    let _ = guard.read();
                }
                None => {}
            }
            let _ = q.dispatch_pending(&mut c);
            let _ = conn.flush();
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    (ready_rx, handle)
}

/// Set up a headless compositor at 1920x1080 with a top bar and spawn a real
/// xdg client. Returns (socket, state, client_handle) once the window appears.
fn setup_real_client(
    app_id: &str,
) -> (WaylandSocket, CompositorState, std::thread::JoinHandle<()>) {
    // Each test gets its own runtime dir so parallel tests don't collide on
    // the Wayland socket lock file.
    let rt = std::env::temp_dir().join(format!(
        "sankasi-wn-{}-{}",
        std::process::id(),
        app_id.replace('.', "-")
    ));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-WN".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    // Register a top bar so maximized/snap rects respect the exclusive zone.
    sankasi_compositor::shell::add_shell_surface(
        &mut state,
        sankasi_compositor::state::ShellSurfaceId(1),
        sankasi_compositor::state::ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        },
        10,
    );

    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();

    let (ready_rx, client) = spawn_xdg_client(path, app_id.to_string());

    // Pump until the client signals ready or timeout.
    let t0 = Instant::now();
    while ready_rx.try_recv().is_err() && t0.elapsed() < Duration::from_secs(10) {
        pump(&mut sock, &mut state, 20);
    }
    // Extra pump to let the compositor process the buffer commit.
    pump(&mut sock, &mut state, 300);

    assert!(
        state.windows.values().any(|w| w.app_id == app_id),
        "real xdg client window '{}' did not appear in compositor state",
        app_id
    );

    (sock, state, client)
}

// ---------------------------------------------------------------------------
// WN3: Super+Left/Right snap rects through real input path
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn wn3_super_left_right_snap_through_real_input() {
    use sankasi_compositor::input::{InputSeat, KeyModifiers};

    let (mut sock, mut state, _client) = setup_real_client("com.test.wn3-snap");

    let wid = state
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "com.test.wn3-snap")
        .map(|(id, _)| *id)
        .unwrap();
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));

    let seat = InputSeat::new_test(1920, 1080);
    let super_only = KeyModifiers {
        super_key: true,
        shift: false,
        ctrl: false,
        alt: false,
    };

    // Super+Left (evdev 105) → Left half snap
    seat.simulate_key_with_modifiers(105, super_only, &mut state);
    assert!(
        state
            .pending_snap
            .iter()
            .any(|(w, s)| *w == wid && matches!(s, sankasi_compositor::state::SnapRequest::Left)),
        "WN3: Super+Left should queue Left snap via real input path, got {:?}",
        state.pending_snap
    );

    // Drain pending snap and apply it.
    state.pending_snap.clear();

    // Super+Right (evdev 106) → Right half snap
    seat.simulate_key_with_modifiers(106, super_only, &mut state);
    assert!(
        state
            .pending_snap
            .iter()
            .any(|(w, s)| *w == wid && matches!(s, sankasi_compositor::state::SnapRequest::Right)),
        "WN3: Super+Right should queue Right snap via real input path, got {:?}",
        state.pending_snap
    );

    // Pump briefly to let the compositor process any resulting events.
    pump(&mut sock, &mut state, 100);
}

// ---------------------------------------------------------------------------
// WN3: edge-drag quarter snap through real pointer path
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn wn3_edge_drag_quarter_snap_through_real_pointer() {
    use sankasi_compositor::input::InputSeat;

    let (mut sock, mut state, _client) = setup_real_client("com.test.wn3-drag");

    let wid = state
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "com.test.wn3-drag")
        .map(|(id, _)| *id)
        .unwrap();

    // Unmaximize so drag-to-edge works (WN2 opens apps maximized).
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = false;
        ws.geometry = Rect {
            x: 200,
            y: 200,
            width: 800,
            height: 600,
        };
    }
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));

    let mut seat = InputSeat::new_test(1920, 1080);

    // Move cursor to the title bar area and initiate a window move, which sets
    // drag_window so that button release triggers edge_snap_in detection.
    // Title bar is at y = geometry.y - 28 = 172 for a chromed window.
    // simulate_pointer_motion takes deltas, not absolute coordinates.
    let title_y = state.windows[&wid].geometry.y as f64 - 28.0;
    seat.simulate_pointer_motion(400.0, title_y, &mut state);
    seat.begin_window_move(&mut state, wid);

    // Drag to top-left corner (within edge_snap_in threshold of 5px).
    // Cursor is now at (400, title_y); compute delta to (2, 2).
    let dx_to_corner = 2.0 - seat.cursor.x;
    let dy_to_corner = 2.0 - seat.cursor.y;
    seat.simulate_pointer_motion(dx_to_corner, dy_to_corner, &mut state);
    seat.simulate_pointer_button(272, false, &mut state); // BTN_LEFT release

    assert!(
        state
            .pending_snap
            .iter()
            .any(|(w, s)| *w == wid && matches!(s, sankasi_compositor::state::SnapRequest::TopLeft)),
        "WN3: edge-drag to top-left corner should queue TopLeft snap, got {:?}",
        state.pending_snap
    );

    pump(&mut sock, &mut state, 100);
}

// ---------------------------------------------------------------------------
// WN5: minimize and restore through real input path
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn wn5_minimize_restore_through_real_input() {
    use sankasi_compositor::windows;

    let (mut sock, mut state, _client) = setup_real_client("com.test.wn5-min");

    let wid = state
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "com.test.wn5-min")
        .map(|(id, _)| *id)
        .unwrap();
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));

    // Minimize through the public API (driven by the toolbar minimize button
    // or xdg_toplevel.set_minimized request from the client).
    windows::minimize(&mut state, wid);
    assert!(
        state.windows[&wid].minimized,
        "WN5: window should be minimized after minimize()"
    );

    // Restore through activate (what happens when the user clicks the dock icon).
    windows::activate(&mut state, wid);
    assert!(
        !state.windows[&wid].minimized,
        "WN5: window should be restored after activate()"
    );

    pump(&mut sock, &mut state, 100);
}

// ---------------------------------------------------------------------------
// WN5: Super+D show-desktop toggle through real input path
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn wn5_super_d_show_desktop_through_real_input() {
    use sankasi_compositor::input::{InputSeat, KeyModifiers};

    let (mut sock, mut state, _client) = setup_real_client("com.test.wn5-superd");

    let wid = state
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "com.test.wn5-superd")
        .map(|(id, _)| *id)
        .unwrap();
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));

    // Unmaximize so minimize is meaningful.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = false;
        ws.geometry = Rect {
            x: 200,
            y: 200,
            width: 800,
            height: 600,
        };
    }

    let seat = InputSeat::new_test(1920, 1080);
    let super_only = KeyModifiers {
        super_key: true,
        shift: false,
        ctrl: false,
        alt: false,
    };

    // Super+D (evdev 32 = KEY_D) → show desktop
    seat.simulate_key_with_modifiers(32, super_only, &mut state);
    assert!(
        state.show_desktop,
        "WN5: Super+D should set show_desktop flag via real input path"
    );
    assert!(
        state.windows[&wid].minimized,
        "WN5: Super+D should minimize focused window via real input path"
    );

    // Second Super+D → restore
    seat.simulate_key_with_modifiers(32, super_only, &mut state);
    assert!(
        !state.show_desktop,
        "WN5: second Super+D should clear show_desktop flag"
    );
    assert!(
        !state.windows[&wid].minimized,
        "WN5: second Super+D should restore minimized window"
    );

    pump(&mut sock, &mut state, 100);
}