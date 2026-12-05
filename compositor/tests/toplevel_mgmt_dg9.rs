//! DG9: the dock shows each minimised window as an item of its own and brings it back. zwlr_foreign_toplevel_manager_v1
//! on the compositor's real socket, headless, with real clients (compositor/src/toplevel_mgmt.rs): a desktop client
//! (trusted through the shell broker, CG11) sees a window with its app id, title and state; minimising the window
//! shows as its minimised state; the client's activate brings it back and gives it the focus, its set_minimized
//! minimises it; an app is never offered the global once the desktop's clients come through the broker.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1 as handle, zwlr_foreign_toplevel_manager_v1 as manager,
};

// ---- an app with one window, open until told to quit
#[derive(Default)]
struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    globals: Vec<String>,
    configured: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for App {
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
            s.globals.push(interface);
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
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
impl Dispatch<xdg_surface::XdgSurface, ()> for App {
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
delegate_noop!(App: ignore wl_compositor::WlCompositor);
delegate_noop!(App: ignore wl_surface::WlSurface);
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_shm_pool::WlShmPool);
delegate_noop!(App: ignore wl_buffer::WlBuffer);
delegate_noop!(App: ignore xdg_toplevel::XdgToplevel);

fn app(path: std::path::PathBuf, quit: mpsc::Receiver<()>, done: mpsc::Sender<()>) {
    let conn = Connection::from_socket(UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut a = App::default();
    q.roundtrip(&mut a).unwrap();
    let surface = a.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = a.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id("org.sankasi.notes".into());
    top.set_title("Meeting notes".into());
    surface.commit();
    while !a.configured {
        q.blocking_dispatch(&mut a).unwrap();
    }
    let f = tempfile::tempfile().unwrap();
    f.set_len(64 * 48 * 4).unwrap();
    let pool = a
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), 64 * 48 * 4, &qh, ());
    let buf = pool.create_buffer(0, 64, 48, 256, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    q.roundtrip(&mut a).unwrap();
    done.send(()).unwrap();
    let _ = quit.recv();
}

// ---- the desktop's client: the windows and their states, and requests on them
#[derive(Default, Clone, Debug, PartialEq)]
struct Top {
    app_id: String,
    title: String,
    states: Vec<u32>,
}
#[derive(Default)]
struct Dock {
    mgr: Option<manager::ZwlrForeignToplevelManagerV1>,
    seat: Option<wl_seat::WlSeat>,
    tops: Vec<(handle::ZwlrForeignToplevelHandleV1, Top, Top)>, // (handle, pending, done)
}
impl Dispatch<wl_registry::WlRegistry, ()> for Dock {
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
                "zwlr_foreign_toplevel_manager_v1" => s.mgr = Some(r.bind(name, 3, qh, ())),
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<manager::ZwlrForeignToplevelManagerV1, ()> for Dock {
    fn event(
        s: &mut Self,
        _: &manager::ZwlrForeignToplevelManagerV1,
        e: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = e {
            s.tops.push((toplevel, Top::default(), Top::default()));
        }
    }
    event_created_child!(Dock, manager::ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (handle::ZwlrForeignToplevelHandleV1, ()),
    ]);
}
impl Dispatch<handle::ZwlrForeignToplevelHandleV1, ()> for Dock {
    fn event(
        s: &mut Self,
        h: &handle::ZwlrForeignToplevelHandleV1,
        e: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(t) = s.tops.iter_mut().find(|t| t.0.id() == h.id()) else {
            return;
        };
        match e {
            handle::Event::AppId { app_id } => t.1.app_id = app_id,
            handle::Event::Title { title } => t.1.title = title,
            handle::Event::State { state } => {
                t.1.states = state
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_ne_bytes(*c))
                    .collect()
            }
            handle::Event::Done => t.2 = t.1.clone(),
            _ => {}
        }
    }
}
delegate_noop!(Dock: ignore wl_seat::WlSeat);

enum Cmd {
    Look,
    Activate,
    Minimize,
}

#[test]
fn the_dock_sees_a_window_s_state_and_brings_a_minimised_one_back() {
    let dir = std::env::temp_dir().join(format!("sankasi-dg9-mgmt-{}", std::process::id()));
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

    // the dock, through the broker (trusted)
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (seen_tx, seen_rx) = mpsc::channel::<Vec<Top>>();
    let dock = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut d = Dock::default();
        q.roundtrip(&mut d).unwrap();
        assert!(
            d.mgr.is_some(),
            "the desktop's client is offered the manager"
        );
        while let Ok(c) = cmd_rx.recv() {
            match c {
                Cmd::Look => {}
                Cmd::Activate => d.tops[0].0.activate(d.seat.as_ref().unwrap()),
                Cmd::Minimize => d.tops[0].0.set_minimized(),
            }
            q.roundtrip(&mut d).unwrap();
            seen_tx
                .send(d.tops.iter().map(|t| t.2.clone()).collect())
                .unwrap();
        }
    });
    let (quit_tx, quit_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let p = path.clone();
    let notes = std::thread::spawn(move || app(p, quit_rx, done_tx));

    // the main loop's steps for this: clients, requests applied, the windows' states sent
    let step = |sock: &mut WaylandSocket, state: &mut CompositorState| {
        sock.poll_clients(state).unwrap();
        sock.apply_toplevel_requests(state);
        sock.sync_window_list(state);
        std::thread::sleep(Duration::from_millis(2));
    };
    let t0 = Instant::now();
    while done_rx.try_recv().is_err() {
        step(&mut sock, &mut state);
        assert!(t0.elapsed() < Duration::from_secs(10));
    }
    let ask = |c: Cmd, sock: &mut WaylandSocket, state: &mut CompositorState| -> Vec<Top> {
        cmd_tx.send(c).unwrap();
        let t0 = Instant::now();
        loop {
            step(sock, state);
            if let Ok(v) = seen_rx.try_recv() {
                // the request (if any) is applied and its new state sent: a few more passes, then look again
                for _ in 0..10 {
                    step(sock, state);
                }
                cmd_tx.send(Cmd::Look).unwrap();
                let t1 = Instant::now();
                loop {
                    step(sock, state);
                    if let Ok(v2) = seen_rx.try_recv() {
                        let _ = v;
                        return v2;
                    }
                    assert!(t1.elapsed() < Duration::from_secs(10));
                }
            }
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "the dock did not answer"
            );
        }
    };
    let id = *state.windows.keys().next().unwrap();

    let seen = ask(Cmd::Look, &mut sock, &mut state);
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].app_id.as_str(), seen[0].title.as_str()),
        ("org.sankasi.notes", "Meeting notes")
    );
    assert!(
        !seen[0].states.contains(&1),
        "not minimised: {:?}",
        seen[0].states
    );

    // minimised (its title bar button, a key): the dock sees it
    sankasi_compositor::windows::minimize(&mut state, id);
    let seen = ask(Cmd::Look, &mut sock, &mut state);
    assert!(
        seen[0].states.contains(&1),
        "minimised: {:?}",
        seen[0].states
    );

    // the dock's item pressed: activate brings it back with the focus
    let seen = ask(Cmd::Activate, &mut sock, &mut state);
    assert!(!state.windows[&id].minimized, "brought back");
    assert_eq!(state.focused_window, Some(id), "with the focus");
    assert!(
        !seen[0].states.contains(&1) && seen[0].states.contains(&2),
        "{:?}",
        seen[0].states
    );

    // and the dock may minimise it
    ask(Cmd::Minimize, &mut sock, &mut state);
    assert!(state.windows[&id].minimized);

    drop(cmd_tx);
    dock.join().unwrap();

    // an app, once the desktop's clients come through the broker, is not offered the manager
    let conn = Connection::from_socket(UnixStream::connect(&path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    conn.display().get_registry(&q.handle(), ());
    let mut a = App::default();
    let t0 = Instant::now();
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        q.roundtrip(&mut a).unwrap();
        tx.send(a.globals).unwrap();
    });
    let globals = loop {
        step(&mut sock, &mut state);
        if let Ok(g) = rx.try_recv() {
            break g;
        }
        assert!(t0.elapsed() < Duration::from_secs(10));
    };
    t.join().unwrap();
    assert!(globals.iter().any(|g| g == "xdg_wm_base"), "{globals:?}");
    assert!(
        !globals
            .iter()
            .any(|g| g == "zwlr_foreign_toplevel_manager_v1"),
        "an app does not see the windows' states: {globals:?}"
    );
    let _ = quit_tx.send(());
    notes.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
