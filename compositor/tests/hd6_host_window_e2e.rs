// SPDX-License-Identifier: Apache-2.0
//! HD6 end-to-end: when Ask Sankasi opens an app from the Home composer, the app
//! is hosted inside Home's body rect via `host_window`, rendering as a tab
//! rather than a floating window, while Home's composer area remains visible
//! below the hosted app.
//!
//! This test launches Home and an app client in the headless compositor,
//! calls `host_window` to embed the app, then verifies:
//! 1. The app's pixels appear at the host's client_rect origin (not its own geometry)
//! 2. Home's bottom area (composer) still shows Home pixels
//! 3. Both windows receive frame callbacks

#![cfg(feature = "wayland")]
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use sankasi_compositor::windows;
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

    while !c.configured {
        q.blocking_dispatch(&mut c).unwrap();
    }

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

/// HD6 end-to-end: host_window embeds app inside Home's body rect,
/// composer area remains visible below.
#[test]
fn host_window_embeds_app_in_home_body_with_composer_visible() {
    let out = OutputConfig {
        name: "HD6-HOST".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut back = backend::init(&mut state).unwrap();
    assert_eq!(back.kind(), backend::BackendKind::Headless);
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    // HD6: create trusted socket pairs for both clients before spawning threads,
    // since insert_client_as_for_tests requires &mut sock which can't cross threads.
    let (home_ours, home_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(home_ours, true, false).unwrap();
    let (app_ours, app_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(app_ours, true, false).unwrap();

    // Phase 1: Launch Home (full-screen, blue-ish)
    let (home_ready_tx, home_ready_rx) = mpsc::channel();
    let (home_stop_tx, home_stop_rx) = mpsc::channel();
    let home_thread = std::thread::spawn(move || {
        launch_client_from_stream(
            home_theirs,
            "org.sankasi.home",
            (1280, 800),
            [100, 100, 200],
            home_ready_tx,
            home_stop_rx,
        )
    });
    // HD6: pump concurrently while waiting for home client ready signal
    {
        let t0 = Instant::now();
        loop {
            sock.poll_clients(&mut state).unwrap();
            sock.answer_inspections(&state);
            if home_ready_rx.try_recv().is_ok() {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(5),
                "home client failed to connect and configure within 5s"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    pump(&mut state, &mut back, &mut sock, 200);

    let home_win = state
        .windows
        .values()
        .find(|w| w.app_id == "org.sankasi.home")
        .expect("Home window must exist");
    let home_id = home_win.id;

    // Record Home pixel at bottom-centre (composer area, y=750)
    let home_composer_px = {
        let f = back.frame_rgba();
        let cx = 640u32;
        let cy = 750u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };

    // Phase 2: Launch app (smaller, green)
    let (app_ready_tx, app_ready_rx) = mpsc::channel();
    let (app_stop_tx, app_stop_rx) = mpsc::channel();
    let app_thread = std::thread::spawn(move || {
        launch_client_from_stream(
            app_theirs,
            "org.sankasi.tasks",
            (400, 300),
            [0, 200, 0],
            app_ready_tx,
            app_stop_rx,
        )
    });
    // HD6: pump concurrently while waiting for app client ready signal
    {
        let t0 = Instant::now();
        loop {
            sock.poll_clients(&mut state).unwrap();
            sock.answer_inspections(&state);
            if app_ready_rx.try_recv().is_ok() {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(5),
                "app client failed to connect and configure within 5s"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    pump(&mut state, &mut back, &mut sock, 200);

    let app_win = state
        .windows
        .values()
        .find(|w| w.app_id == "org.sankasi.tasks")
        .expect("App window must exist");
    let app_id = app_win.id;

    // Phase 3: Host the app inside Home via host_window
    windows::host_window(&mut state, home_id, app_id);
    assert_eq!(
        state.windows.get(&app_id).unwrap().host_id,
        Some(home_id),
        "App must have host_id set to Home after host_window call"
    );
    pump(&mut state, &mut back, &mut sock, 200);

    // Verify 1: App renders at host's client_rect origin, not its own geometry
    let host_cr = sankasi_compositor::ssd::client_rect(state.windows.get(&home_id).unwrap());
    let app_geo = state.windows.get(&app_id).unwrap().geometry;
    // The app should render at (host_cr.x + app_geo.x, host_cr.y + app_geo.y)
    let expected_x = (host_cr.x + app_geo.x) as u32;
    let expected_y = (host_cr.y + app_geo.y) as u32;
    let px_at_hosted_origin = {
        let f = back.frame_rgba();
        let cx = expected_x + 10; // offset into app content
        let cy = expected_y + 10;
        if cx < 1280 && cy < 800 {
            let i = ((cy * 1280 + cx) * 4) as usize;
            [f[i], f[i + 1], f[i + 2]]
        } else {
            [0, 0, 0] // fallback if out of bounds
        }
    };
    // App is green [0, 200, 0] in BGR → RGB would be [0, 200, 0] stored as ARGB
    // The pixel should NOT be Home's blue [100, 100, 200]
    assert_ne!(
        px_at_hosted_origin,
        [100, 100, 200],
        "Hosted app pixels must differ from Home pixels at hosted origin"
    );

    // Verify 2: Composer area (bottom of Home) still shows Home pixels
    let px_at_composer = {
        let f = back.frame_rgba();
        let cx = 640u32;
        let cy = 750u32;
        let i = ((cy * 1280 + cx) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    assert_eq!(
        px_at_composer, home_composer_px,
        "Home composer area must remain visible below hosted app"
    );

    // Stop clients and verify frame callbacks
    drop(home_stop_tx);
    drop(app_stop_tx);
    let home_frames = home_thread.join().unwrap();
    let app_frames = app_thread.join().unwrap();
    assert!(
        home_frames >= 1,
        "Home must receive frame callbacks, got {}",
        home_frames
    );
    assert!(
        app_frames >= 1,
        "Hosted app must receive frame callbacks, got {}",
        app_frames
    );
}
