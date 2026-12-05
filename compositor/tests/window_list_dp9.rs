//! DP9: the open windows for the desktop's own surfaces (the dock's running-app dots, the overview package), as
//! ext_foreign_toplevel_list_v1 on the compositor's real socket, headless, with real clients. A desktop client (one
//! the shell broker made trusted, CG11) sees each window with its app id and title, a title change, and the window
//! closing when its app goes. An app does not see the list at all once the desktop's clients come through the broker.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1 as handle, ext_foreign_toplevel_list_v1 as list,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

// ---- an app with one window
#[derive(Default)]
struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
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

/// An app: a window with `app_id` and `title`; then, on `go`, the title changes; on a second `go`, it quits.
fn app(
    path: std::path::PathBuf,
    app_id: &'static str,
    title: &'static str,
    go: mpsc::Receiver<()>,
    done: mpsc::Sender<()>,
) {
    let conn = Connection::from_socket(UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut a = App::default();
    q.roundtrip(&mut a).unwrap();
    let surface = a.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = a.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.into());
    top.set_title(title.into());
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
    go.recv().unwrap();
    top.set_title(format!("{title} (edited)"));
    surface.commit();
    q.roundtrip(&mut a).unwrap();
    done.send(()).unwrap();
    go.recv().unwrap();
    // quits: the connection drops
}

// ---- the desktop's client, watching the list
#[derive(Default, Clone, Debug, PartialEq)]
struct Top {
    app_id: String,
    title: String,
    closed: bool,
}
#[derive(Default)]
struct Watch {
    list: Option<list::ExtForeignToplevelListV1>,
    globals: Vec<String>,
    tops: Vec<(handle::ExtForeignToplevelHandleV1, Top, Top)>, // (handle, pending, done)
}
impl Dispatch<wl_registry::WlRegistry, ()> for Watch {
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
            if interface == "ext_foreign_toplevel_list_v1" {
                s.list = Some(r.bind(name, 1, qh, ()));
            }
            s.globals.push(interface);
        }
    }
}
impl Dispatch<list::ExtForeignToplevelListV1, ()> for Watch {
    fn event(
        s: &mut Self,
        _: &list::ExtForeignToplevelListV1,
        e: list::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let list::Event::Toplevel { toplevel } = e {
            s.tops.push((toplevel, Top::default(), Top::default()));
        }
    }
    event_created_child!(Watch, list::ExtForeignToplevelListV1, [
        list::EVT_TOPLEVEL_OPCODE => (handle::ExtForeignToplevelHandleV1, ()),
    ]);
}
impl Dispatch<handle::ExtForeignToplevelHandleV1, ()> for Watch {
    fn event(
        s: &mut Self,
        h: &handle::ExtForeignToplevelHandleV1,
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
            handle::Event::Done => t.2 = t.1.clone(),
            handle::Event::Closed => t.2.closed = true,
            _ => {}
        }
    }
}

fn open_windows(w: &Watch) -> Vec<(String, String)> {
    w.tops
        .iter()
        .filter(|t| !t.2.closed && !t.2.app_id.is_empty())
        .map(|t| (t.2.app_id.clone(), t.2.title.clone()))
        .collect()
}

#[test]
fn the_desktop_sees_the_open_windows_and_an_app_does_not() {
    let dir = std::env::temp_dir().join(format!("sankasi-dp9-list-{}", std::process::id()));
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

    // the desktop's client, through the broker (trusted)
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let (snap_tx, snap_rx) = mpsc::channel::<Vec<(String, String)>>();
    let (ask_tx, ask_rx) = mpsc::channel::<bool>();
    let watcher = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut w = Watch::default();
        q.roundtrip(&mut w).unwrap();
        assert!(
            w.list.is_some(),
            "the desktop's client is offered the list: {:?}",
            w.globals
        );
        // on each ask: read what has arrived, answer with the open windows
        while let Ok(more) = ask_rx.recv() {
            q.roundtrip(&mut w).unwrap();
            snap_tx.send(open_windows(&w)).unwrap();
            if !more {
                break;
            }
        }
    });
    let (go_tx, go_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let p = path.clone();
    let notes = std::thread::spawn(move || app(p, "org.sankasi.notes", "Notes", go_rx, done_tx));

    let mut pump_until = |state: &mut CompositorState, rx: &mpsc::Receiver<()>| {
        let t0 = Instant::now();
        loop {
            sock.poll_clients(state).unwrap();
            sock.sync_window_list(state);
            if rx.try_recv().is_ok() {
                // a few more passes so the list's events go out
                for _ in 0..5 {
                    sock.poll_clients(state).unwrap();
                    sock.sync_window_list(state);
                    std::thread::sleep(Duration::from_millis(2));
                }
                return;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let ask =
        |sock_state: &mut (WaylandSocket, CompositorState), more: bool| -> Vec<(String, String)> {
            ask_tx.send(more).unwrap();
            let t0 = Instant::now();
            loop {
                sock_state.0.poll_clients(&mut sock_state.1).unwrap();
                sock_state.0.sync_window_list(&sock_state.1);
                if let Ok(v) = snap_rx.try_recv() {
                    return v;
                }
                assert!(
                    t0.elapsed() < Duration::from_secs(10),
                    "the watcher did not answer"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };

    pump_until(&mut state, &done_rx);
    let mut both = (sock, state);
    assert_eq!(
        ask(&mut both, true),
        vec![("org.sankasi.notes".to_string(), "Notes".to_string())]
    );
    go_tx.send(()).unwrap();
    {
        let (s, st) = &mut both;
        let t0 = Instant::now();
        while done_rx.try_recv().is_err() {
            s.poll_clients(st).unwrap();
            s.sync_window_list(st);
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..10 {
            s.poll_clients(st).unwrap();
            s.sync_window_list(st);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(
        ask(&mut both, true),
        vec![("org.sankasi.notes".to_string(), "Notes (edited)".to_string())],
        "a title change"
    );
    go_tx.send(()).unwrap();
    notes.join().unwrap();
    {
        let (s, st) = &mut both;
        for _ in 0..30 {
            s.poll_clients(st).unwrap();
            s.sync_window_list(st);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(
        ask(&mut both, false),
        vec![],
        "the window is closed in the list when its app goes"
    );
    watcher.join().unwrap();

    // an app, once the desktop's clients come through the broker, is not offered the list
    let (tx, rx) = mpsc::channel();
    let p = path.clone();
    let t = std::thread::spawn(move || {
        let conn = Connection::from_socket(UnixStream::connect(p).unwrap()).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut w = Watch::default();
        q.roundtrip(&mut w).unwrap();
        tx.send(w.globals).unwrap();
    });
    let t0 = Instant::now();
    let g = loop {
        both.0.poll_clients(&mut both.1).unwrap();
        if let Ok(g) = rx.try_recv() {
            break g;
        }
        assert!(t0.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    };
    t.join().unwrap();
    assert!(
        !g.iter().any(|x| x == "ext_foreign_toplevel_list_v1"),
        "an app does not see other apps' windows: {g:?}"
    );
    assert!(g.iter().any(|x| x == "xdg_wm_base"));
    let _ = std::fs::remove_dir_all(&dir);
}
