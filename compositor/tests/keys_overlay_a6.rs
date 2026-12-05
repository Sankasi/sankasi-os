//! A6 (keyboard typing reaches Ask Sankasi and apps), headless with two real clients on the compositor's socket: an app window
//! has the keys; an overlay that asks for exclusive keyboard (Ask Sankasi, the launcher: `sankasi-ui wl --role overlay --kbd
//! exclusive`) takes them from it while it is open, the window getting none; and when the overlay goes the window has them
//! again, with no click in between.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

// XDG_RUNTIME_DIR is process-wide, so the real-socket tests cannot change it concurrently.
static WAYLAND_ENV: Mutex<()> = Mutex::new(());
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    configured: bool,
    keys: Vec<String>,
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
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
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
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure { serial, .. } = e {
            ls.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = e
        {
            s.keys.push(format!("key {key}"));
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
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

/// Connect via a pre-created trusted socket pair instead of the public socket.
/// A6 fix: xdg_toplevel and layer-shell clients connecting via the public socket
/// are untrusted and get their protocol requests silently dropped. Tests must use
/// insert_client_as_for_tests with UnixStream::pair() so the compositor trusts
/// the client from the start.
fn connect_from_stream(
    stream: std::os::unix::net::UnixStream,
) -> (Connection, wayland_client::EventQueue<Client>, Client) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, c)
}

fn buffer(c: &Client, qh: &QueueHandle<Client>) -> (wl_buffer::WlBuffer, std::fs::File) {
    let (w, h) = (64, 48);
    let f = tempfile::tempfile().unwrap();
    f.set_len((w * h * 4) as u64).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, qh, ());
    (
        pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, qh, ()),
        f,
    )
}

fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn pump_until<T>(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    rx: &mpsc::Receiver<T>,
) -> T {
    let got = std::cell::RefCell::new(None);
    assert!(
        pump(sock, state, |_| {
            if got.borrow().is_none() {
                if let Ok(v) = rx.try_recv() {
                    *got.borrow_mut() = Some(v);
                }
            }
            got.borrow().is_some()
        }),
        "the client did not get there"
    );
    got.into_inner().unwrap()
}

/// What the test tells a client to do.
enum Go {
    /// report the keys seen so far
    Report,
    /// close the overlay (destroy it) and report
    Destroy,
    Quit,
}

/// A real layer-shell client with a keyboard, for the focus-routing tests.
/// Takes a pre-connected trusted stream (from UnixStream::pair + insert_client_as_for_tests)
/// instead of a socket path, so the compositor trusts the client from the start.
fn layer_client(
    stream: std::os::unix::net::UnixStream,
    layer: shell::Layer,
    anchor: lsurf::Anchor,
    namespace: &str,
    keyboard: lsurf::KeyboardInteractivity,
) -> (
    mpsc::Sender<Go>,
    mpsc::Receiver<Vec<String>>,
    std::thread::JoinHandle<()>,
) {
    let (go_tx, go_rx) = mpsc::channel::<Go>();
    let (tx, rx) = mpsc::channel::<Vec<String>>();
    let namespace = namespace.to_string();
    let thread = std::thread::spawn(move || {
        let (_conn, mut q, mut c) = connect_from_stream(stream);
        let qh = q.handle();
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = c.layer_shell.clone().unwrap().get_layer_surface(
            &surface,
            None,
            layer,
            namespace,
            &qh,
            (),
        );
        l.set_anchor(anchor);
        l.set_size(64, 24);
        l.set_exclusive_zone(0);
        l.set_keyboard_interactivity(keyboard);
        c.seat.as_ref().unwrap().get_keyboard(&qh, ());
        surface.commit();
        while !c.configured {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (buf, _f) = buffer(&c, &qh);
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        tx.send(vec![]).unwrap();
        loop {
            match go_rx.recv() {
                Ok(Go::Report) => {}
                Ok(Go::Destroy) => {
                    l.destroy();
                    surface.destroy();
                }
                _ => break,
            }
            q.roundtrip(&mut c).unwrap();
            q.roundtrip(&mut c).unwrap();
            tx.send(c.keys.clone()).unwrap();
        }
    });
    (go_tx, rx, thread)
}

#[test]
fn keys_go_to_an_exclusive_overlay_while_it_is_open_and_back_to_the_window_after() {
    let _serial = WAYLAND_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("sankasi-a6-{}", std::process::id()));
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

    // A6 fix: create trusted socket pairs before spawning client threads.
    let (win_ours, win_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(win_ours, true, false).unwrap();

    // the app window, with its keyboard
    let (w_go_tx, w_go_rx) = mpsc::channel::<Go>();
    let (w_tx, w_rx) = mpsc::channel::<Vec<String>>();
    let win = {
        std::thread::spawn(move || {
            let (_conn, mut q, mut c) = connect_from_stream(win_theirs);
            let qh = q.handle();
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id("com.example.app".into());
            c.seat.as_ref().unwrap().get_keyboard(&qh, ());
            surface.commit();
            while !c.configured {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (buf, _f) = buffer(&c, &qh);
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            w_tx.send(vec![]).unwrap();
            while let Ok(Go::Report | Go::Destroy) = w_go_rx.recv() {
                q.roundtrip(&mut c).unwrap();
                q.roundtrip(&mut c).unwrap();
                w_tx.send(c.keys.clone()).unwrap();
            }
        })
    };
    pump_until(&mut sock, &mut state, &w_rx);
    let wid = *state.windows.keys().next().expect("the app window");
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));

    // 1. the window has the keys
    sock.send_keyboard_key(30, true, state.focused_window, &mut state);
    sock.send_keyboard_key(30, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    let seen = pump_until(&mut sock, &mut state, &w_rx);
    assert_eq!(seen, vec!["key 30"], "the focused window gets the key");

    // 2. an overlay that asks for the keyboard takes it
    let (overlay_ours, overlay_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(overlay_ours, true, false).unwrap();
    let (o_go_tx, o_go_rx) = mpsc::channel::<Go>();
    let (o_tx, o_rx) = mpsc::channel::<Vec<String>>();
    let overlay = {
        std::thread::spawn(move || {
            let (_conn, mut q, mut c) = connect_from_stream(overlay_theirs);
            let qh = q.handle();
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let l = c.layer_shell.clone().unwrap().get_layer_surface(
                &surface,
                None,
                shell::Layer::Overlay,
                "ask".into(),
                &qh,
                (),
            );
            l.set_anchor(
                lsurf::Anchor::Top
                    | lsurf::Anchor::Bottom
                    | lsurf::Anchor::Left
                    | lsurf::Anchor::Right,
            );
            l.set_size(0, 0);
            l.set_exclusive_zone(-1);
            l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::Exclusive);
            c.seat.as_ref().unwrap().get_keyboard(&qh, ());
            surface.commit();
            while !c.configured {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (buf, _f) = buffer(&c, &qh);
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            o_tx.send(vec![]).unwrap();
            loop {
                match o_go_rx.recv() {
                    Ok(Go::Report) => {}
                    Ok(Go::Destroy) => {
                        l.destroy();
                        surface.destroy();
                    }
                    _ => break,
                }
                q.roundtrip(&mut c).unwrap();
                q.roundtrip(&mut c).unwrap();
                o_tx.send(c.keys.clone()).unwrap();
            }
        })
    };
    pump_until(&mut sock, &mut state, &o_rx);
    assert!(sock.has_keyboard_layer(), "the overlay holds the keyboard");
    sock.send_keyboard_key(31, true, state.focused_window, &mut state);
    sock.send_keyboard_key(31, false, state.focused_window, &mut state);
    o_go_tx.send(Go::Report).unwrap();
    let overlay_keys = pump_until(&mut sock, &mut state, &o_rx);
    w_go_tx.send(Go::Report).unwrap();
    let window_keys = pump_until(&mut sock, &mut state, &w_rx);
    assert!(
        overlay_keys.contains(&"key 31".to_string()),
        "the overlay gets the key: {overlay_keys:?}"
    );
    assert_eq!(
        window_keys,
        vec!["key 30"],
        "and the window gets nothing while the overlay has the keyboard"
    );

    // 3. the overlay goes: the window has the keys again, with no click
    o_go_tx.send(Go::Destroy).unwrap();
    pump_until(&mut sock, &mut state, &o_rx);
    let t0 = Instant::now();
    while sock.has_keyboard_layer() && t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!sock.has_keyboard_layer(), "the keyboard layer is gone");
    sock.send_keyboard_key(32, true, state.focused_window, &mut state);
    sock.send_keyboard_key(32, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    let after = pump_until(&mut sock, &mut state, &w_rx);
    assert_eq!(
        after,
        vec!["key 30", "key 32"],
        "the window has the keys back"
    );

    drop(o_go_tx);
    drop(w_go_tx);
    let _ = o_go_rx;
    overlay.join().unwrap();
    win.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = Go::Quit;
}

/// DG2: F10 from an app goes to the shell's top bar even though the dock started first and also takes the keyboard on
/// demand. When the bar closes, the app has the keys again without a click.
#[test]
fn f10_takes_the_keyboard_from_an_app_to_the_top_bar_not_the_dock() {
    let _serial = WAYLAND_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("sankasi-dg2-f10-{}", std::process::id()));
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

    // DG2 fix: create trusted socket pairs before spawning client threads.
    let (win_ours, win_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(win_ours, true, false).unwrap();

    let (w_go_tx, w_go_rx) = mpsc::channel::<Go>();
    let (w_tx, w_rx) = mpsc::channel::<Vec<String>>();
    let win = {
        std::thread::spawn(move || {
            let (_conn, mut q, mut c) = connect_from_stream(win_theirs);
            let qh = q.handle();
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id("com.example.app".into());
            c.seat.as_ref().unwrap().get_keyboard(&qh, ());
            surface.commit();
            while !c.configured {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (buf, _f) = buffer(&c, &qh);
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            w_tx.send(vec![]).unwrap();
            while let Ok(Go::Report | Go::Destroy) = w_go_rx.recv() {
                q.roundtrip(&mut c).unwrap();
                q.roundtrip(&mut c).unwrap();
                w_tx.send(c.keys.clone()).unwrap();
            }
        })
    };
    pump_until(&mut sock, &mut state, &w_rx);
    let wid = *state.windows.keys().next().expect("the app window");
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));
    sock.send_keyboard_key(30, true, state.focused_window, &mut state);
    sock.send_keyboard_key(30, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    assert_eq!(pump_until(&mut sock, &mut state, &w_rx), vec!["key 30"]);

    // DG2 fix: create trusted socket pairs for dock and bar layer clients.
    let (dock_ours, dock_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(dock_ours, true, false).unwrap();
    let (dock_go, dock_rx, dock) = layer_client(
        dock_theirs,
        shell::Layer::Bottom,
        lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right,
        "dock",
        lsurf::KeyboardInteractivity::OnDemand,
    );
    pump_until(&mut sock, &mut state, &dock_rx);
    let (bar_ours, bar_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(bar_ours, true, false).unwrap();
    let (bar_go, bar_rx, bar) = layer_client(
        bar_theirs,
        shell::Layer::Top,
        lsurf::Anchor::Top | lsurf::Anchor::Left | lsurf::Anchor::Right,
        "top-bar",
        lsurf::KeyboardInteractivity::OnDemand,
    );
    pump_until(&mut sock, &mut state, &bar_rx);

    sock.focus_top_bar();
    sock.send_keyboard_key(68, true, state.focused_window, &mut state); // evdev F10
    sock.send_keyboard_key(68, false, state.focused_window, &mut state);
    bar_go.send(Go::Report).unwrap();
    assert_eq!(pump_until(&mut sock, &mut state, &bar_rx), vec!["key 68"]);
    dock_go.send(Go::Report).unwrap();
    assert!(
        pump_until(&mut sock, &mut state, &dock_rx).is_empty(),
        "F10 is not the dock's search key"
    );
    w_go_tx.send(Go::Report).unwrap();
    assert_eq!(
        pump_until(&mut sock, &mut state, &w_rx),
        vec!["key 30"],
        "the app never sees F10"
    );

    bar_go.send(Go::Destroy).unwrap();
    pump_until(&mut sock, &mut state, &bar_rx);
    let t0 = Instant::now();
    while sock.has_keyboard_layer() && t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        !sock.has_keyboard_layer(),
        "the closed bar released the keyboard"
    );
    sock.send_keyboard_key(32, true, state.focused_window, &mut state);
    sock.send_keyboard_key(32, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    assert_eq!(
        pump_until(&mut sock, &mut state, &w_rx),
        vec!["key 30", "key 32"]
    );

    drop(bar_go);
    drop(dock_go);
    drop(w_go_tx);
    bar.join().unwrap();
    dock.join().unwrap();
    win.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// S14: after a consent question closes, the keys go back to the app window even when the top bar's menu had them.
#[test]
fn after_a_consent_question_the_app_has_the_keys_not_the_top_bar() {
    let _serial = WAYLAND_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("sankasi-s14-refocus-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    // S14 fix: create trusted socket pairs before spawning client threads.
    let (win_ours, win_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(win_ours, true, false).unwrap();

    let (w_go_tx, w_go_rx) = mpsc::channel::<Go>();
    let (w_tx, w_rx) = mpsc::channel::<Vec<String>>();
    let win = {
        std::thread::spawn(move || {
            let (_conn, mut q, mut c) = connect_from_stream(win_theirs);
            let qh = q.handle();
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id("com.example.app".into());
            c.seat.as_ref().unwrap().get_keyboard(&qh, ());
            surface.commit();
            while !c.configured {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (buf, _f) = buffer(&c, &qh);
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            w_tx.send(vec![]).unwrap();
            while let Ok(Go::Report | Go::Destroy) = w_go_rx.recv() {
                q.roundtrip(&mut c).unwrap();
                q.roundtrip(&mut c).unwrap();
                w_tx.send(c.keys.clone()).unwrap();
            }
        })
    };
    pump_until(&mut sock, &mut state, &w_rx);
    let wid = *state.windows.keys().next().expect("the app window");
    sankasi_compositor::windows::set_focus(&mut state, Some(wid));
    sock.send_keyboard_key(30, true, state.focused_window, &mut state);
    sock.send_keyboard_key(30, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    assert_eq!(pump_until(&mut sock, &mut state, &w_rx), vec!["key 30"]);

    // S14 fix: create trusted socket pairs for dock and bar layer clients.
    let (dock_ours, dock_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(dock_ours, true, false).unwrap();
    let (dock_go, dock_rx, dock) = layer_client(
        dock_theirs,
        shell::Layer::Bottom,
        lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right,
        "dock",
        lsurf::KeyboardInteractivity::OnDemand,
    );
    pump_until(&mut sock, &mut state, &dock_rx);
    let (bar_ours, bar_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(bar_ours, true, false).unwrap();
    let (bar_go, bar_rx, bar) = layer_client(
        bar_theirs,
        shell::Layer::Top,
        lsurf::Anchor::Top | lsurf::Anchor::Left | lsurf::Anchor::Right,
        "top-bar",
        lsurf::KeyboardInteractivity::OnDemand,
    );
    pump_until(&mut sock, &mut state, &bar_rx);

    // the person was in the top bar's menu (it holds the keys on demand) when a question about the app came up
    sock.focus_top_bar();
    sock.send_keyboard_key(68, true, state.focused_window, &mut state);
    sock.send_keyboard_key(68, false, state.focused_window, &mut state);
    bar_go.send(Go::Report).unwrap();
    assert_eq!(pump_until(&mut sock, &mut state, &bar_rx), vec!["key 68"]);
    sock.blur_for_consent();
    // the question is answered: the window has the keys again, the bar does not
    let back = sock.restore_focus_after_consent(&mut state);
    assert_eq!(back, Some(wid));
    sock.send_keyboard_key(32, true, state.focused_window, &mut state);
    sock.send_keyboard_key(32, false, state.focused_window, &mut state);
    w_go_tx.send(Go::Report).unwrap();
    assert_eq!(
        pump_until(&mut sock, &mut state, &w_rx),
        vec!["key 30", "key 32"],
        "the next key goes to the app window"
    );
    bar_go.send(Go::Report).unwrap();
    assert_eq!(
        pump_until(&mut sock, &mut state, &bar_rx),
        vec!["key 68"],
        "and not to the top bar"
    );

    drop(bar_go);
    drop(dock_go);
    drop(w_go_tx);
    bar.join().unwrap();
    dock.join().unwrap();
    win.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
