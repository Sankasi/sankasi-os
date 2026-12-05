//! Owner PC (7 Nov): with an app window open, a click on a launcher tile did nothing, twice, while Enter opened the
//! app. The pointer went to a layer-shell client only where no window was under it, so with a window behind the
//! launcher (an overlay above every window on the screen) the click went to that window: it took the focus, and on
//! its title bar a click could drag or close it. Real clients on the compositor's socket: an app window and, over it,
//! a full-screen overlay layer surface with the keyboard, as the launcher package; a click on the overlay reaches the
//! overlay, never the window under it, and the window keeps its place and stays open, also where its close button
//! lies under the overlay. With the overlay gone a click reaches the window again.
#![cfg(feature = "wayland")]
use sankasi_compositor::input::InputSeat;
use sankasi_compositor::state::{CompositorState, OutputConfig, PendingPointerEvent};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as lshell, zwlr_layer_surface_v1 as lsurf,
};

type Buttons = Arc<Mutex<Vec<&'static str>>>;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    layers: Option<lshell::ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    /// the size of the last configure (a layer surface is told its size)
    configured: Option<(i32, i32)>,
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
                "zwlr_layer_shell_v1" => s.layers = Some(r.bind(name, 4, qh, ())),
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
            s.configured.get_or_insert((0, 0));
        }
    }
}
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(
        s: &mut Self,
        l: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            l.ack_configure(serial);
            s.configured = Some((width as i32, height as i32));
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
delegate_noop!(Client: ignore lshell::ZwlrLayerShellV1);

/// One client: an app window of `size`, or (`size` None) a full-screen overlay layer surface with the keyboard, as
/// the launcher package asks for. Its pixels are opaque; it records the buttons it gets until told to stop.
fn client(
    path: std::path::PathBuf,
    size: Option<(i32, i32)>,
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
    let _pointer = c.seat.as_ref().unwrap().get_pointer(&qh, ());
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let mut keep: (
        Option<lsurf::ZwlrLayerSurfaceV1>,
        Option<xdg_toplevel::XdgToplevel>,
    ) = (None, None);
    if size.is_some() {
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id("com.example.behind".into());
        keep.1 = Some(top);
    } else {
        use lsurf::Anchor as A;
        let l = c.layers.as_ref().unwrap().get_layer_surface(
            &surface,
            None,
            lshell::Layer::Overlay,
            "launcher".into(),
            &qh,
            (),
        );
        l.set_anchor(A::Top | A::Bottom | A::Left | A::Right);
        l.set_size(0, 0);
        l.set_exclusive_zone(-1);
        l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::Exclusive);
        keep.0 = Some(l);
    }
    surface.commit();
    while c.configured.is_none() {
        q.blocking_dispatch(&mut c).unwrap();
    }
    let (w, h) = size.unwrap_or(c.configured.unwrap());
    let f = tempfile::tempfile().unwrap();
    // B, G, R, A: opaque, so no part of it lets the pointer through
    let px: Vec<u8> = (0..w * h).flat_map(|_| [40u8, 30, 20, 255]).collect();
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
    if let Some(l) = keep.0 {
        l.destroy();
    }
    surface.destroy();
    let _ = conn.flush();
}

/// The main loop's steps for input: clients, then the pointer events delivered as main.rs delivers them.
fn pump(state: &mut CompositorState, sock: &mut WaylandSocket, ms: u64) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        sock.deliver_pointer_events(state);
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A click at (x, y) as the input seat makes it: the compositor's own handling, then the event for the clients.
fn click(seat: &mut InputSeat, state: &mut CompositorState, (x, y): (f64, f64)) {
    seat.simulate_pointer_motion(x - seat.cursor.x, y - seat.cursor.y, state);
    for pressed in [true, false] {
        seat.simulate_pointer_button(272, pressed, state);
        let target = state.focused_window;
        state
            .pending_pointer_events
            .push(PendingPointerEvent::Button(272, pressed, x, y, target));
    }
}

fn start(
    path: &std::path::Path,
    size: Option<(i32, i32)>,
    b: Buttons,
    state: &mut CompositorState,
    sock: &mut WaylandSocket,
) -> (std::thread::JoinHandle<()>, mpsc::Sender<()>) {
    let (tx, rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let p = path.to_path_buf();
    let t = std::thread::spawn(move || client(p, size, b, tx, stop_rx));
    let t0 = Instant::now();
    while rx.try_recv().is_err() && t0.elapsed() < Duration::from_secs(10) {
        pump(state, sock, 20);
    }
    pump(state, sock, 300);
    (t, stop_tx)
}

#[test]
fn a_click_on_the_launcher_over_a_window_reaches_the_launcher_not_the_window() {
    let dir = std::env::temp_dir().join(format!("sankasi-launch-over-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();
    let mut seat = InputSeat::new_test(1280, 800);

    // an app window, then the launcher over the whole screen
    let (win_b, launcher_b): (Buttons, Buttons) = Default::default();
    let (win_t, win_stop) = start(
        &path,
        Some((1000, 640)),
        win_b.clone(),
        &mut state,
        &mut sock,
    );
    let win = state
        .windows
        .values()
        .find(|w| w.app_id == "com.example.behind")
        .expect("the window is open")
        .id;
    // the launcher opens over a window that does not have the focus (as after a click on the desktop)
    sankasi_compositor::windows::set_focus(&mut state, None);
    let (l_t, l_stop) = start(&path, None, launcher_b.clone(), &mut state, &mut sock);
    assert!(
        state.shell_surfaces.values().any(|s| s.client_drawn
            && s.visible
            && s.layer >= sankasi_compositor::shell::ABOVE_WINDOWS),
        "the overlay is up"
    );
    let ws = state.windows[&win].clone();
    let g = ws.geometry;

    // a click on a tile, over the middle of the window
    let mid = (
        (g.x + g.width as i32 / 2) as f64,
        (g.y + g.height as i32 / 2) as f64,
    );
    click(&mut seat, &mut state, mid);
    pump(&mut state, &mut sock, 200);
    assert_eq!(
        *launcher_b.lock().unwrap(),
        ["press", "release"],
        "the launcher on top gets the click"
    );
    assert!(
        win_b.lock().unwrap().is_empty(),
        "the window under the launcher gets nothing: {:?}",
        win_b.lock().unwrap()
    );
    assert_ne!(state.focused_window, Some(win), "nor the focus");

    // a click where the window's close button lies, under the launcher: the window stays open and in place
    let x = sankasi_compositor::ssd::button_rects(&ws)[2];
    let on_x = (
        (x.x + x.width as i32 / 2) as f64,
        (x.y + x.height as i32 / 2) as f64,
    );
    assert_eq!(
        sankasi_compositor::ssd::hit_test_button(&ws, on_x.0 as i32, on_x.1 as i32),
        Some(2),
        "the point is on the window's close button"
    );
    launcher_b.lock().unwrap().clear();
    click(&mut seat, &mut state, on_x);
    pump(&mut state, &mut sock, 200);
    assert_eq!(*launcher_b.lock().unwrap(), ["press", "release"]);
    assert!(
        state.windows.contains_key(&win),
        "a click on the launcher closed the window under it"
    );
    assert_eq!(state.windows[&win].geometry, g, "nor moved it");
    assert!(win_b.lock().unwrap().is_empty());

    // the launcher goes: a click there reaches the window again
    let _ = l_stop.send(());
    l_t.join().unwrap();
    pump(&mut state, &mut sock, 300);
    launcher_b.lock().unwrap().clear();
    click(&mut seat, &mut state, mid);
    pump(&mut state, &mut sock, 200);
    assert_eq!(
        *win_b.lock().unwrap(),
        ["press", "release"],
        "without the launcher the window gets the click"
    );
    assert_eq!(state.focused_window, Some(win));
    assert!(launcher_b.lock().unwrap().is_empty());

    let _ = win_stop.send(());
    pump(&mut state, &mut sock, 100);
    win_t.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
