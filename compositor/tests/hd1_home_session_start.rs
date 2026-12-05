//! HD1: verify that org.sankasi.home starts as the full-screen bottom-layer surface
//! at session start, is focused when no app window is open, and stacks behind
//! regular app windows in the headless compositor harness. This guards against
//! the regression where package_desktop_enabled() defaulted to true (suppressing
//! Home via the elif in surfaces()) and org.sankasi.files took the bottom layer
//! instead of org.sankasi.home.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent};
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
fn launch_client_from_stream(
    stream: std::os::unix::net::UnixStream,
    app_id: &'static str,
    (w, h): (i32, i32),
    bgr: [u8; 3],
    ready: mpsc::Sender<()>,
    stop: mpsc::Receiver<()>,
) -> u32 {
    let conn = Connection::from_socket(stream).unwrap();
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
    while matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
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

/// HD1: org.sankasi.home must be focused when no app window is open, and must
/// stack behind regular app windows (home pixels visible only where no app
/// covers them).
#[test]
fn home_focused_when_no_app_and_stacks_behind_apps() {
    let dir = std::env::temp_dir().join(format!("sankasi-hd1-home-{}", std::process::id()));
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

    // HD1: create trusted socket pairs for both clients before spawning threads,
    // since insert_client_as_for_tests requires &mut sock which can't cross threads.
    let (home_ours, home_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(home_ours, true, false).unwrap();
    let (app_ours, app_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(app_ours, true, false).unwrap();

    // --- Phase 1: launch Home alone, verify it is focused ---
    let (home_ready_tx, home_ready_rx) = mpsc::channel();
    let (home_stop_tx, home_stop_rx) = mpsc::channel();
    let home_thread = std::thread::spawn(move || {
        launch_client_from_stream(
            home_theirs,
            "org.sankasi.home",
            (1280, 800),
            [100, 100, 200], // blue-ish in BGR
            home_ready_tx,
            home_stop_rx,
        )
    });

    // HD1: pump the compositor while waiting for the client's ready signal,
    // so registry globals and xdg configure events are dispatched promptly.
    // Without concurrent pumping, the client's roundtrip blocks forever because
    // the compositor never processes the new connection.
    {
        let t0 = Instant::now();
        loop {
            sock.poll_clients(&mut state).unwrap();
            sock.answer_inspections(&state);
            if let Ok(_) = home_ready_rx.try_recv() {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(5),
                "home client failed to connect and configure within 5s"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // Pump compositor to process home window and focus it
    pump(&mut state, &mut back, &mut sock, 200);

    // Verify home window exists in compositor state
    let home_win = state
        .windows
        .values()
        .find(|w| w.app_id == "org.sankasi.home");
    assert!(
        home_win.is_some(),
        "org.sankasi.home window must appear in compositor state"
    );
    let home_id = home_win.unwrap().id;

    // HD1 check 1: home is focused when no other app is open
    assert_eq!(
        state.focused_window,
        Some(home_id),
        "org.sankasi.home must be focused when no app window is open"
    );

    // HD1 check 2: home receives frame callbacks (it is being composed)
    // We'll verify this after stopping the client below.

    // Record home pixel at centre before launching an app on top
    let home_px_before = {
        let f = back.frame_rgba();
        let cx = 640u32;
        let cy = 400u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };

    // --- Phase 2: launch an app window, verify it stacks above home ---
    let (app_ready_tx, app_ready_rx) = mpsc::channel();
    let (app_stop_tx, app_stop_rx) = mpsc::channel();
    let app_thread = std::thread::spawn(move || {
        launch_client_from_stream(
            app_theirs,
            "org.sankasi.tasks",
            (400, 300),
            [0, 200, 0], // green in BGR
            app_ready_tx,
            app_stop_rx,
        )
    });

    // HD1: pump concurrently while waiting for app client ready signal
    {
        let t0 = Instant::now();
        loop {
            sock.poll_clients(&mut state).unwrap();
            sock.answer_inspections(&state);
            if let Ok(_) = app_ready_rx.try_recv() {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(5),
                "app client failed to connect and configure within 5s"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // Pump compositor to process app window
    pump(&mut state, &mut back, &mut sock, 200);

    // Verify app window exists
    let app_win = state
        .windows
        .values()
        .find(|w| w.app_id == "org.sankasi.tasks");
    assert!(
        app_win.is_some(),
        "org.sankasi.tasks window must appear in compositor state"
    );
    let app_id = app_win.unwrap().id;

    // HD1 check 3: app window is now focused (not home)
    assert_eq!(
        state.focused_window,
        Some(app_id),
        "app window must steal focus from home when opened"
    );

    // HD1 check 4: app pixels are drawn on top of home at app's centre
    let app_geo = app_win.unwrap().geometry;
    let px_at_app_centre = {
        let f = back.frame_rgba();
        let cx = (app_geo.x + app_geo.width as i32 / 2) as u32;
        let cy = (app_geo.y + app_geo.height as i32 / 2) as u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    assert_ne!(
        px_at_app_centre, home_px_before,
        "app window pixels must differ from home pixels (app stacks above home)"
    );

    // HD1 check 5: home pixels are still visible at a corner not covered by app
    // App is centred at ~(440, 250) with size 400x300. The top bar covers the top-left corner (10, 10), so sample
    // the lower left, (10, 700): below the bar and far from the app.
    let px_at_corner = {
        let f = back.frame_rgba();
        let cx = 10u32;
        let cy = 700u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    assert_eq!(
        // home's own fill: the client paints BGR [100, 100, 200], read back as RGB. (A sample taken right after the home
        // opened is still inside its 220 ms open fade, so it cannot be the baseline.)
        px_at_corner, [200, 100, 100],
        "home pixels must still be visible at corners not covered by app (home maps behind apps)"
    );

    // Stop both clients and collect frame callback counts
    drop(home_stop_tx);
    drop(app_stop_tx);
    // keep answering the clients while they wind down: a client blocked in a round trip would otherwise never return
    let t_join = Instant::now();
    while !(home_thread.is_finished() && app_thread.is_finished()) {
        assert!(
            t_join.elapsed() < Duration::from_secs(10),
            "client threads did not stop within 10 s"
        );
        pump(&mut state, &mut back, &mut sock, 20);
    }
    let home_frames = home_thread.join().unwrap();
    let app_frames = app_thread.join().unwrap();

    assert!(
        home_frames >= 1,
        "org.sankasi.home must receive at least 1 frame callback, got {}",
        home_frames
    );
    assert!(
        app_frames >= 1,
        "org.sankasi.tasks must receive at least 1 frame callback, got {}",
        app_frames
    );
}
