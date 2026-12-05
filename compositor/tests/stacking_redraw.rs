//! Owner PC (tester, 7 Nov, packages 0.1.2611070821): with two windows open, of 8 clicks on an X, 4 closed the window
//! underneath. A click that raised a window changed the compositor's stacking but drew no frame when the app did not
//! redraw itself, so the screen kept showing the old order; the next click went to the window the compositor had on
//! top, not the one the screen showed. Real clients on the compositor's socket and the real headless backend
//! (composing frames as the display does): after a click raises a window, the frame on screen shows it on top, and a
//! click there reaches it.
#![cfg(feature = "wayland")]
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

type Buttons = Arc<Mutex<Vec<&'static str>>>;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    configured: bool,
    buttons: Buttons,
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
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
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
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            state: WEnum::Value(st),
            ..
        } = e
        {
            s.buttons
                .lock()
                .unwrap()
                .push(if st == wl_pointer::ButtonState::Pressed {
                    "press"
                } else {
                    "release"
                });
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

/// A window of `w` x `h` in one colour (B, G, R in memory) that never redraws itself, recording its buttons.
fn client(
    path: std::path::PathBuf,
    app: &'static str,
    (w, h): (i32, i32),
    bgr: [u8; 3],
    buttons: Buttons,
    ready: mpsc::Sender<()>,
    stop: mpsc::Receiver<()>,
) {
    let conn =
        Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client {
        buttons,
        ..Client::default()
    };
    q.roundtrip(&mut c).unwrap();
    c.pointer = Some(c.seat.as_ref().unwrap().get_pointer(&qh, ()));
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app.into());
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
}

#[test]
fn the_screen_shows_the_window_a_click_raised_and_a_click_there_reaches_it() {
    let dir = std::env::temp_dir().join(format!("sankasi-stack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // the backend headless (SANKASI_TEST_OUTPUT: never a real display), composing every changed frame as DRM does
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
    let path = sock.socket_path().to_path_buf();

    // the main loop's steps that matter here
    let pump = |state: &mut CompositorState,
                back: &mut backend::BackendHandle,
                sock: &mut WaylandSocket,
                ms: u64| {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            sock.poll_clients(state).unwrap();
            if state.wayland_dirty {
                back.mark_dirty();
                state.wayland_dirty = false;
            }
            sock.deliver_pointer_events(state);
            // window motion (open, close) keeps drawing while it plays, as main.rs
            if sankasi_compositor::windows::motion::tick(state) {
                back.mark_dirty();
            }
            back.present_frame(state).unwrap();
            sock.send_frame_callbacks(Some(backend::Presented::now(0)), &[]);
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    // a big blue window, then a small red one opened over its middle (the new window on top, focused)
    let (big_b, small_b): (Buttons, Buttons) = Default::default();
    let mut threads = vec![];
    let mut stops = vec![];
    for (app, size, bgr, b) in [
        ("com.example.big", (900, 600), [255u8, 0, 0], big_b.clone()),
        (
            "com.example.small",
            (300, 200),
            [0, 0, 255],
            small_b.clone(),
        ),
    ] {
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let p = path.clone();
        threads.push(std::thread::spawn(move || {
            client(p, app, size, bgr, b, tx, stop_rx)
        }));
        stops.push(stop_tx);
        let t0 = Instant::now();
        while rx.try_recv().is_err() && t0.elapsed() < Duration::from_secs(10) {
            pump(&mut state, &mut back, &mut sock, 20);
        }
        pump(&mut state, &mut back, &mut sock, 600);
    }
    let id = |app: &str| state.windows.values().find(|w| w.app_id == app).unwrap().id;
    let (big, small) = (id("com.example.big"), id("com.example.small"));
    let g = |w: WindowId| state.windows[&w].geometry;
    let (gb, gs) = (g(big), g(small));
    let mid = (
        (gs.x + gs.width as i32 / 2) as u32,
        (gs.y + gs.height as i32 / 2) as u32,
    );
    let at = |back: &backend::BackendHandle, (x, y): (u32, u32)| {
        let f = back.frame_rgba();
        let i = ((y * 1280 + x) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    };
    assert_eq!(
        at(&back, mid),
        [255, 0, 0],
        "the small red window is on top, on the screen"
    );

    // a click on the big window's edge, outside the small one: it raises the big window (no app redraws)
    let mut seat = sankasi_compositor::input::InputSeat::new_test(1280, 800);
    let edge = ((gb.x + 30) as f64, (gb.y + gb.height as i32 - 30) as f64);
    let click = |seat: &mut sankasi_compositor::input::InputSeat,
                 state: &mut CompositorState,
                 (x, y): (f64, f64)| {
        seat.simulate_pointer_motion(x - seat.cursor.x, y - seat.cursor.y, state);
        for pressed in [true, false] {
            seat.simulate_pointer_button(272, pressed, state);
            let target = state.focused_window;
            state
                .pending_pointer_events
                .push(PendingPointerEvent::Button(272, pressed, x, y, target));
        }
    };
    click(&mut seat, &mut state, edge);
    pump(&mut state, &mut back, &mut sock, 300);
    assert_eq!(
        state.focused_window,
        Some(big),
        "the big window has the focus"
    );
    assert_eq!(
        at(&back, mid),
        [0, 0, 255],
        "the screen shows the big blue window on top of the small one now"
    );

    // a click where the small window was: the big window, on top on the screen, gets it; the small one nothing
    big_b.lock().unwrap().clear();
    click(&mut seat, &mut state, (mid.0 as f64, mid.1 as f64));
    pump(&mut state, &mut back, &mut sock, 300);
    assert_eq!(
        *big_b.lock().unwrap(),
        ["press", "release"],
        "the window on top on the screen gets the click"
    );
    assert!(
        small_b.lock().unwrap().is_empty(),
        "the window under it gets nothing: {:?}",
        small_b.lock().unwrap()
    );

    // a closed window leaves nothing behind: a third window (green) opens on top, its client goes, and once its close
    // motion has played the screen shows what was under it (owner PC: closed windows lingered as ghosts)
    let (tx, rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let p = path.clone();
    let gb: Buttons = Default::default();
    let ghost = std::thread::spawn(move || {
        client(
            p,
            "com.example.ghost",
            (300, 200),
            [0, 255, 0],
            gb,
            tx,
            stop_rx,
        )
    });
    let t0 = Instant::now();
    while rx.try_recv().is_err() && t0.elapsed() < Duration::from_secs(10) {
        pump(&mut state, &mut back, &mut sock, 20);
    }
    pump(&mut state, &mut back, &mut sock, 600);
    // away from the pointer, which the last click left at `mid`
    let off = (mid.0 - 60, mid.1 - 40);
    assert_eq!(
        at(&back, off),
        [0, 255, 0],
        "the new green window is on top"
    );
    let _ = stop_tx.send(());
    ghost.join().unwrap();
    pump(&mut state, &mut back, &mut sock, 900);
    assert!(state
        .windows
        .values()
        .all(|w| w.app_id != "com.example.ghost"));
    assert_eq!(
        at(&back, off),
        [0, 0, 255],
        "the closed window is gone from the screen, not a ghost"
    );

    for s in stops {
        let _ = s.send(());
    }
    pump(&mut state, &mut back, &mut sock, 100);
    for t in threads {
        t.join().unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
