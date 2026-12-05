//! b11: verify that a pooled/AI-launched xdg_toplevel window receives frame
//! callbacks, is stacked above the desktop_plane (wallpaper), and is drawn
//! with visible pixels in the headless backend. This guards against the
//! regression where list_windows reported the window as mapped but the
//! screen showed only wallpaper because the window was never focused or
//! composed into the output buffer.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    frames_done: u32,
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

impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        e: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = e {
            s.frames_done += 1;
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

/// Launch a minimal xdg_toplevel client that commits a solid-colour buffer,
/// waits for configure, then blocks until told to stop. Returns the number
/// of frame callbacks received.
fn pooled_client(
    path: std::path::PathBuf,
    app_id: &'static str,
    (w, h): (i32, i32),
    bgr: [u8; 3],
    ready: mpsc::Sender<()>,
    stop: mpsc::Receiver<()>,
) -> u32 {
    let conn =
        Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();

    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.into());
    surface.commit();

    // Wait for initial configure from compositor
    while !c.configured {
        q.blocking_dispatch(&mut c).unwrap();
    }

    // Create and attach a solid-colour buffer
    let f = tempfile::tempfile().unwrap();
    let px: Vec<u8> = (0..w * h)
        .flat_map(|_| [bgr[0], bgr[1], bgr[2], 255])
        .collect();
    use std::io::Write;
    (&f).write_all(&px).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, w, h);
    surface.frame(&qh, ());
    surface.commit();
    q.roundtrip(&mut c).unwrap();

    ready.send(()).unwrap();

    // Block until told to stop, dispatching events to receive frame callbacks
    while matches!(stop.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
        let _ = q.dispatch_pending(&mut c);
        let _ = conn.flush();
        if let Some(g) = conn.prepare_read() {
            use std::os::fd::AsRawFd;
            let mut pfd = libc::pollfd {
                fd: g.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 10) } > 0 {
                let _ = g.read();
            }
        }
        let _ = q.dispatch_pending(&mut c);
    }

    c.frames_done
}

/// Pump the headless compositor: poll clients, tick motion, present a frame,
/// and send frame callbacks. Mirrors the main loop's essential steps.
fn pump(
    state: &mut CompositorState,
    back: &mut backend::BackendHandle,
    sock: &mut WaylandSocket,
    ms: u64,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        if state.wayland_dirty {
            back.mark_dirty();
            state.wayland_dirty = false;
        }
        sock.deliver_pointer_events(state);
        if sankasi_compositor::windows::motion::tick(state) {
            back.mark_dirty();
        }
        back.present_frame(state).unwrap();
        sock.send_frame_callbacks(Some(backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// b11: a pooled/AI-launched window must receive frame callbacks, be stacked
/// above the desktop_plane, and have its pixels drawn in the output buffer.
#[test]
fn pooled_window_receives_frames_and_draws_above_wallpaper() {
    let dir = std::env::temp_dir().join(format!("sankasi-pooled-vis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("SANKASI_TEST_OUTPUT", "1280x800");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut back = backend::init(&mut state).unwrap();
    assert_eq!(back.kind(), backend::BackendKind::Headless);
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let sock_path = sock.socket_path().to_path_buf();

    // Simulate a desktop_plane (wallpaper) already present
    let wallpaper_id = WindowId(9000);
    sankasi_compositor::windows::add_window(
        &mut state,
        wallpaper_id,
        "Wallpaper".to_string(),
        sankasi_compositor::state::Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        },
        "org.sankasi.wallpaper".to_string(),
    );
    if let Some(ws) = state.windows.get_mut(&wallpaper_id) {
        ws.desktop_plane = true;
    }

    // Present one frame so the wallpaper is drawn
    pump(&mut state, &mut back, &mut sock, 20);

    // Record wallpaper pixel at centre before opening the pooled window
    let wp_before = {
        let f = back.frame_rgba();
        let cx = 640u32;
        let cy = 400u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };

    // Launch a pooled client (simulating AI-launched Tasks window)
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let client_thread = std::thread::spawn(move || {
        pooled_client(
            sock_path,
            "org.sankasi.tasks",
            (400, 300),
            [0, 200, 0], // green in BGR memory layout
            ready_tx,
            stop_rx,
        )
    });

    // Wait for client to connect and commit its buffer
    assert!(
        ready_rx.recv_timeout(Duration::from_secs(5)).is_ok(),
        "pooled client failed to connect and configure within 5s"
    );

    // Pump compositor to process the new window, focus it, and draw frames
    pump(&mut state, &mut back, &mut sock, 200);

    // Verify the window exists in compositor state
    let tasks_win = state
        .windows
        .values()
        .find(|w| w.app_id == "org.sankasi.tasks");
    assert!(
        tasks_win.is_some(),
        "pooled window org.sankasi.tasks must appear in compositor state"
    );
    let tasks_id = tasks_win.unwrap().id;

    // Verify the window is NOT a desktop_plane (it should stack above wallpaper)
    assert!(
        !tasks_win.unwrap().desktop_plane,
        "pooled window must not be a desktop_plane"
    );

    // Verify the window is focused (b11 fix: focus_window makes it visible)
    assert_eq!(
        state.focused_window,
        Some(tasks_id),
        "pooled window must be focused after open_app focus_window dispatch"
    );

    // Verify the window's pixels are drawn on screen (green at its centre)
    let tasks_geo = tasks_win.unwrap().geometry;
    let px_at_tasks = {
        let f = back.frame_rgba();
        let cx = (tasks_geo.x + tasks_geo.width as i32 / 2) as u32;
        let cy = (tasks_geo.y + tasks_geo.height as i32 / 2) as u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    // The client committed green (BGR [0, 200, 0] = RGB [0, 200, 0])
    // Allow some tolerance for SSD/titlebar rendering
    assert_ne!(
        px_at_tasks, wp_before,
        "pooled window pixels must differ from wallpaper (window is drawn above wallpaper)"
    );

    // Stop the client and collect frame callback count
    drop(stop_tx);
    let frames = client_thread.join().unwrap();
    assert!(
        frames >= 1,
        "pooled window must receive at least 1 frame callback, got {}",
        frames
    );
}
/// OR9-fix: surface-pool placeholders not claimed by a client within 5 s must be
/// expired and removed from compositor state, so list_windows/focus/top-bar no
/// longer see them and AI-launched apps can create real windows.
#[test]
fn unclaimed_placeholder_expired_after_5s() {
    let dir =
        std::env::temp_dir().join(format!("sankasi-placeholder-expiry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    std::env::set_var("SANKASI_TEST_OUTPUT", "1280x800");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut back = backend::init(&mut state).unwrap();
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    // Insert a placeholder window as if restored from surface pool
    let ph_id = WindowId(8000);
    sankasi_compositor::windows::add_window(
        &mut state,
        ph_id,
        "Tasks".to_string(),
        sankasi_compositor::state::Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        },
        "org.sankasi.tasks".to_string(),
    );
    // Mark it as a placeholder with a creation time 6 seconds ago (already expired)
    if let Some(ws) = state.windows.get_mut(&ph_id) {
        ws.placeholder_created_at =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(6));
    }

    // Verify placeholder exists before drain
    assert!(
        state.windows.contains_key(&ph_id),
        "placeholder must exist before drain_pending_buffers"
    );

    // Run drain_pending_buffers which should expire the unclaimed placeholder
    sock.drain_pending_buffers(&mut state);

    // Verify placeholder was removed
    assert!(
        !state.windows.contains_key(&ph_id),
        "unclaimed placeholder must be expired after 5s by drain_pending_buffers"
    );

    // Verify focus was cleared if it pointed to the expired placeholder
    assert_ne!(
        state.focused_window,
        Some(ph_id),
        "focus must not point to an expired placeholder"
    );

    // Present a frame to confirm no crash after placeholder removal
    back.present_frame(&mut state).unwrap();
}
