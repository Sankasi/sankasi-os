//! DP3: the compositor offers layer shell (zwlr_layer_shell_v1) on its real socket, headless, to a real client: a
//! top bar, a dock and a launcher overlay each get their configured size and place, the bar's exclusive zone keeps
//! maximized windows below it, the overlay takes the keyboard, and a surface that goes away gives its room back.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    /// the size of each configure, by surface (the user data names it)
    configured: Vec<(&'static str, u32, u32)>,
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
        if let lsurf::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            ls.ack_configure(serial);
            s.configured.push((name, width, height));
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

/// A layer surface to make: name, layer, anchor, requested size, exclusive zone, bottom margin, keyboard.
type Spec = (
    &'static str,
    shell::Layer,
    lsurf::Anchor,
    (u32, u32),
    i32,
    i32,
    lsurf::KeyboardInteractivity,
);

/// What the client thread does next.
enum Step {
    DestroyBar,
    Quit,
}

const OUT: (u32, u32) = (1280, 800);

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

#[test]
fn panels_docks_and_overlays_are_layer_surfaces() {
    let dir = std::env::temp_dir().join(format!("sankasi-dp3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: OUT,
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let no_bar = sankasi_compositor::windows::maximized_rect(&state, false);

    // CG11: layer shell is offered only to trusted desktop clients connected through the shell
    // broker. Use a socket pair and insert_trusted so this test's client can bind zwlr_layer_shell_v1.
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();

    let (ready_tx, ready_rx) = mpsc::channel::<Vec<(&'static str, u32, u32)>>();
    let (step_tx, step_rx) = mpsc::channel::<Step>();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        let ls = c
            .layer_shell
            .clone()
            .expect("the compositor offers zwlr_layer_shell_v1");
        use lsurf::Anchor as A;
        // (name, layer, anchor, requested size, exclusive zone, bottom margin, keyboard)
        let specs: [Spec; 3] = [
            (
                "bar",
                shell::Layer::Top,
                A::Top | A::Left | A::Right,
                (0, 44),
                44,
                0,
                lsurf::KeyboardInteractivity::None,
            ),
            (
                "dock",
                shell::Layer::Top,
                A::Bottom,
                (720, 104),
                0,
                4,
                lsurf::KeyboardInteractivity::None,
            ),
            (
                "launcher",
                shell::Layer::Overlay,
                A::Top | A::Bottom | A::Left | A::Right,
                (0, 0),
                -1,
                0,
                lsurf::KeyboardInteractivity::Exclusive,
            ),
        ];
        let mut made = vec![];
        for (name, layer, anchor, (w, h), excl, mb, kb) in specs {
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let l = ls.get_layer_surface(&surface, None, layer, name.into(), &qh, name);
            l.set_anchor(anchor);
            l.set_size(w, h);
            l.set_exclusive_zone(excl);
            l.set_margin(0, 0, mb, 0);
            l.set_keyboard_interactivity(kb);
            surface.commit();
            while !c.configured.iter().any(|(n, ..)| *n == name) {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (_, cw, ch) = *c.configured.iter().find(|(n, ..)| *n == name).unwrap();
            let (bw, bh) = (cw.max(1) as i32, ch.max(1) as i32);
            let f = tempfile::tempfile().unwrap();
            f.set_len((bw * bh * 4) as u64).unwrap();
            let pool = c
                .shm
                .as_ref()
                .unwrap()
                .create_pool(f.as_fd(), bw * bh * 4, &qh, ());
            let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            made.push((surface, l, buf, f));
        }
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(c.configured.clone()).unwrap();
        while let Step::DestroyBar = step_rx.recv().unwrap() {
            let (s, l, _, _) = made.remove(0);
            l.destroy();
            s.destroy();
            q.roundtrip(&mut c).unwrap();
            ready_tx.send(vec![]).unwrap();
        }
    });

    let configured = pump_until(&mut sock, &mut state, &ready_rx);
    assert!(pump(&mut sock, &mut state, |s| s.shell_surfaces.len() >= 3));
    // each got the size the protocol gives it: the bar the output's width, the dock what it asked, the overlay all
    assert!(configured.contains(&("bar", OUT.0, 44)), "{configured:?}");
    assert!(configured.contains(&("dock", 720, 104)), "{configured:?}");
    assert!(
        configured.contains(&("launcher", OUT.0, OUT.1)),
        "{configured:?}"
    );
    let of = |k: ShellKind| {
        state
            .shell_surfaces
            .values()
            .find(|s| s.kind == k)
            .unwrap_or_else(|| panic!("no {k:?}"))
    };
    let bar = of(ShellKind::TopBar);
    assert_eq!(
        (
            bar.geometry.x,
            bar.geometry.y,
            bar.geometry.width,
            bar.geometry.height
        ),
        (0, 0, OUT.0, 44)
    );
    assert_eq!(bar.exclusive_zone_px, 44);
    let dock = of(ShellKind::Dock);
    assert_eq!(
        (dock.geometry.x, dock.geometry.width, dock.geometry.height),
        (((OUT.0 - 720) / 2) as i32, 720, 104)
    );
    assert_eq!(
        dock.geometry.y,
        (OUT.1 - 104 - 4) as i32,
        "on the bottom edge, above its margin"
    );
    let launcher = of(ShellKind::Launcher);
    assert_eq!((launcher.geometry.width, launcher.geometry.height), OUT);
    assert!(
        sock.has_keyboard_layer(),
        "the overlay that asks for the keyboard gets it"
    );
    // the bar's exclusive zone: maximized windows start below it
    assert_eq!(sankasi_compositor::windows::top_reserve(&state), 44);
    let max = sankasi_compositor::windows::maximized_rect(&state, false);
    assert_eq!(max.y, 44, "a maximized window starts below the bar");
    // DG4 (design review 7 Nov): the dock floats over the window area, so a maximised window reaches the bottom edge
    assert_eq!(
        max.y + max.height as i32,
        OUT.1 as i32,
        "and reaches the bottom edge, under the dock"
    );

    // the bar goes away: its room comes back
    step_tx.send(Step::DestroyBar).unwrap();
    pump_until(&mut sock, &mut state, &ready_rx);
    assert!(
        pump(&mut sock, &mut state, |s| !s
            .shell_surfaces
            .values()
            .any(|x| x.kind == ShellKind::TopBar)),
        "the bar is removed"
    );
    let max = sankasi_compositor::windows::maximized_rect(&state, false);
    assert_eq!(
        max.y, no_bar.y,
        "and its room at the top is given back (the dock keeps its own)"
    );
    step_tx.send(Step::Quit).unwrap();
    client.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// w140: DesktopSurface must have a lower Z-order than Dock so clicks on the dock
/// reach it, not the desktop surface behind it. Both map from Layer::Bottom; without
/// the override the higher ShellSurfaceId wins the tie in client_surface_at's
/// max_by_key, routing dock clicks to the desktop (owner PC debs b28e25).
#[test]
fn desktop_surface_z_order_below_dock() {
    use sankasi_compositor::state::{
        CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
    };

    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });

    // Register a dock at layer 10 (Bottom layer Z-order).
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(5001),
        ShellKind::Dock,
        Rect {
            x: 760,
            y: 1036,
            width: 400,
            height: 44,
        },
        10,
        0,
        None,
        String::from("test-dock"),
    );

    // Register a desktop surface — w140 fix gives it layer 5, below dock's 10.
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(5002),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        5,
        0,
        None,
        String::from("test-desktop"),
    );

    // A layer surface is hit-tested only once it has drawn (114cc74aab): these two stand for surfaces whose first buffer was committed.
    for id in [5001, 5002] {
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(id))
            .unwrap()
            .client_drawn = true;
    }
    let dock = &state.shell_surfaces[&ShellSurfaceId(5001)];
    let desktop = &state.shell_surfaces[&ShellSurfaceId(5002)];
    assert_eq!(dock.layer, 10, "dock must be at Z-order 10");
    assert!(
        desktop.layer < dock.layer,
        "w140: DesktopSurface Z-order ({}) must be below Dock Z-order ({}) so dock clicks are not routed to desktop",
        desktop.layer, dock.layer
    );

    // Verify hit-test picks dock over desktop at an overlapping point.
    let hit = sankasi_compositor::shell::client_surface_at(&state, 960.0, 1050.0);
    assert!(
        hit.is_some(),
        "hit-test must find a surface at dock coordinates"
    );
    assert_eq!(
        hit.unwrap().0,
        ShellSurfaceId(5001),
        "w140: hit-test at dock coordinates must return dock (5001), not desktop (5002)"
    );
}

/// Toast / notification banners draw above the dock so runtime errors (Settings Network, etc.)
/// are never hidden behind it on the owner PC. Toast is layer 25, Dock is layer 10; both are in
/// the System band. Hit-test at an overlapping point must pick the toast over the dock.
#[test]
fn toast_draws_above_dock() {
    use sankasi_compositor::state::{
        CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
    };

    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    });

    // Register a dock at layer 10 (Bottom layer Z-order), anchored bottom-centre.
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(6001),
        ShellKind::Dock,
        Rect {
            x: 760,
            y: 1036,
            width: 400,
            height: 44,
        },
        10,
        0,
        None,
        String::from("test-dock-6001"),
    );

    // Register a toast at layer 25, anchored bottom-right, overlapping the dock's right edge.
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(6002),
        ShellKind::Toast,
        Rect {
            x: 1060,
            y: 1020,
            width: 300,
            height: 60,
        },
        25,
        0,
        None,
        String::from("test-toast"),
    );

    // A layer surface is hit-tested only once it has drawn (114cc74aab): these two stand for surfaces whose first buffer was committed.
    for id in [6001, 6002] {
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(id))
            .unwrap()
            .client_drawn = true;
    }
    let dock = &state.shell_surfaces[&ShellSurfaceId(6001)];
    let toast = &state.shell_surfaces[&ShellSurfaceId(6002)];

    assert_eq!(dock.layer, 10, "dock must be at Z-order 10");
    assert_eq!(toast.layer, 25, "toast must be at Z-order 25");
    assert!(
        toast.layer > dock.layer,
        "toast Z-order ({}) must be above dock Z-order ({}) so error banners are never hidden behind the dock",
        toast.layer, dock.layer
    );

    // Both surfaces are in the System band.
    assert_eq!(
        dock.band,
        sankasi_compositor::state::ShellBand::System,
        "dock must be in the System band"
    );
    assert_eq!(
        toast.band,
        sankasi_compositor::state::ShellBand::System,
        "toast must be in the System band"
    );

    // Hit-test at a point covered by both surfaces must pick the toast (higher layer).
    let hit = sankasi_compositor::shell::client_surface_at(&state, 1100.0, 1040.0);
    assert!(
        hit.is_some(),
        "hit-test must find a surface at toast/dock overlap coordinates"
    );
    assert_eq!(
        hit.unwrap().0,
        ShellSurfaceId(6002),
        "hit-test at toast/dock overlap must return toast (6002), not dock (6001)"
    );
}
