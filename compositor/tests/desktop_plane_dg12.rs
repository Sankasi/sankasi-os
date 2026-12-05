//! DG12: one process owns the desktop plane, through a capability the compositor enforces. On the real socket,
//! headless, with real clients: a shell client that does not hold the plane has its desktop surface and its
//! background-layer surface closed before they are shown (its top bar is still a top bar); the holder's desktop surface
//! is shown; and the plane is free again when the holder disconnects. The broker side (one holder at a time, `busy`
//! for a second) is shell_clients.rs's unit test.
#![cfg(feature = "wayland")]
use sankasi_compositor::shell_clients::DESKTOP_HELD;
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    configured: Vec<&'static str>,
    closed: Vec<&'static str>,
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
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, &'static str> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        name: &&'static str,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            lsurf::Event::Configure { serial, .. } => {
                ls.ack_configure(serial);
                s.configured.push(name);
            }
            lsurf::Event::Closed => s.closed.push(name),
            _ => {}
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

/// What one client asked for and what it got: (configured, closed) names.
type Outcome = (Vec<&'static str>, Vec<&'static str>);

/// On `stream`, put up each (name, layer, anchor) surface and wait until each is either configured or closed.
fn client(
    stream: UnixStream,
    specs: Vec<(&'static str, shell::Layer, lsurf::Anchor)>,
    tx: mpsc::Sender<Outcome>,
    hold: mpsc::Receiver<()>,
) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    let ls = c
        .layer_shell
        .clone()
        .expect("a shell client gets layer shell");
    let mut keep = vec![];
    for (name, layer, anchor) in &specs {
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = ls.get_layer_surface(&surface, None, *layer, (*name).into(), &qh, *name);
        l.set_anchor(*anchor);
        l.set_size(0, if *name == "bar" { 44 } else { 0 });
        surface.commit();
        keep.push((surface, l));
    }
    while specs
        .iter()
        .any(|(n, ..)| !c.configured.contains(n) && !c.closed.contains(n))
    {
        q.blocking_dispatch(&mut c).unwrap();
    }
    tx.send((c.configured.clone(), c.closed.clone())).unwrap();
    let _ = hold.recv();
    drop(keep);
}

fn pump_until<T>(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    rx: &mpsc::Receiver<T>,
) -> T {
    let t0 = Instant::now();
    loop {
        sock.poll_clients(state).unwrap();
        if let Ok(v) = rx.try_recv() {
            return v;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the client did not get there"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn only_the_holder_of_the_desktop_plane_puts_up_the_desktop() {
    use lsurf::Anchor as A;
    let dir = std::env::temp_dir().join(format!("sankasi-dg12-{}", std::process::id()));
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
    sock.shell_filter_from_start(); // a session: the broker hands out the shell's connections
    let all = A::Top | A::Bottom | A::Left | A::Right;

    // a shell component that does not hold the plane: its top bar is fine, its desktop and background are not
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let (tx, rx) = mpsc::channel();
    let (hold_tx, hold_rx) = mpsc::channel();
    let other = std::thread::spawn(move || {
        client(
            theirs,
            vec![
                ("bar", shell::Layer::Top, A::Top | A::Left | A::Right),
                ("desktop", shell::Layer::Bottom, all),
                ("background", shell::Layer::Background, all),
            ],
            tx,
            hold_rx,
        )
    });
    let (configured, closed) = pump_until(&mut sock, &mut state, &rx);
    assert_eq!(configured, vec!["bar"], "only its top bar is laid out");
    assert_eq!(
        closed,
        vec!["desktop", "background"],
        "the plane's surfaces are closed"
    );
    assert!(pump(&mut sock, &mut state, |s| s
        .shell_surfaces
        .values()
        .any(|x| x.kind == ShellKind::TopBar)));
    assert!(!state
        .shell_surfaces
        .values()
        .any(|x| matches!(x.kind, ShellKind::DesktopSurface | ShellKind::Wallpaper)));

    // the holder: its desktop surface is the desktop
    DESKTOP_HELD.store(true, Ordering::SeqCst); // as the broker does when it grants `connect desktop`
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted_with(ours, true).unwrap();
    let (tx2, rx2) = mpsc::channel();
    let (hold2_tx, hold2_rx) = mpsc::channel();
    let holder = std::thread::spawn(move || {
        client(
            theirs,
            vec![("desktop", shell::Layer::Bottom, all)],
            tx2,
            hold2_rx,
        )
    });
    let (configured, closed) = pump_until(&mut sock, &mut state, &rx2);
    assert_eq!((configured, closed), (vec!["desktop"], vec![]));
    assert!(pump(&mut sock, &mut state, |s| s
        .shell_surfaces
        .values()
        .any(|x| x.kind == ShellKind::DesktopSurface)));

    // the holder goes: the plane is free
    hold2_tx.send(()).unwrap();
    holder.join().unwrap();
    assert!(
        pump(&mut sock, &mut state, |_| !DESKTOP_HELD
            .load(Ordering::SeqCst)),
        "the plane is free again when its holder disconnects"
    );
    hold_tx.send(()).unwrap();
    other.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
