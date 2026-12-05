//! Window audit item 7: the dock shows the workspaces and switches between them (sankasi_workspace_v1,
//! compositor/src/workspace_mgmt.rs). On the compositor's real socket, headless, with real clients: a desktop client
//! (trusted through the shell broker, CG11) is told the strip (the shown workspace, the windows each holds), asks for
//! a workspace to be added and for another to be shown, and sees the pane model follow; an out-of-range request
//! changes nothing; an app is never offered the global.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

mod proto {
    #![allow(
        non_upper_case_globals,
        non_camel_case_types,
        unused_imports,
        missing_docs,
        clippy::all
    )]
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-workspace-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-workspace-v1.xml");
}
use proto::sankasi_workspace_manager_v1::{self as manager, SankasiWorkspaceManagerV1};

#[derive(Default)]
struct Dock {
    mgr: Option<SankasiWorkspaceManagerV1>,
    globals: Vec<String>,
    strip: Option<(u32, Vec<u32>)>,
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
            if interface == "sankasi_workspace_manager_v1" {
                s.mgr = Some(r.bind(name, 1, qh, ()));
            }
            s.globals.push(interface);
        }
    }
}
impl Dispatch<SankasiWorkspaceManagerV1, ()> for Dock {
    fn event(
        s: &mut Self,
        _: &SankasiWorkspaceManagerV1,
        e: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let manager::Event::State { active, windows } = e;
        s.strip = Some((
            active,
            windows
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_ne_bytes(*c))
                .collect(),
        ));
    }
}

enum Cmd {
    Look,
    Switch(u32),
    Add,
}

#[test]
fn the_dock_sees_the_strip_adds_a_workspace_and_switches() {
    let dir = std::env::temp_dir().join(format!("sankasi-wa7-ws-{}", std::process::id()));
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
    // two windows on the first workspace
    for i in 1..=2u64 {
        sankasi_compositor::windows::add_window(
            &mut state,
            WindowId(i),
            format!("W{i}"),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 100,
            },
            "org.sankasi.t".into(),
        );
    }

    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (seen_tx, seen_rx) = mpsc::channel::<Option<(u32, Vec<u32>)>>();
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
                Cmd::Switch(i) => d.mgr.as_ref().unwrap().switch(i),
                Cmd::Add => d.mgr.as_ref().unwrap().add(),
            }
            q.roundtrip(&mut d).unwrap();
            seen_tx.send(d.strip.clone()).unwrap();
        }
    });

    let step = |sock: &mut WaylandSocket, state: &mut CompositorState| {
        sock.poll_clients(state).unwrap();
        sock.apply_toplevel_requests(state);
        sock.sync_window_list(state);
        std::thread::sleep(Duration::from_millis(2));
    };
    // one command, then enough passes for the request to be applied and the new strip sent, then a look
    let ask = |c: Cmd, sock: &mut WaylandSocket, state: &mut CompositorState| {
        let round = |c: Cmd, sock: &mut WaylandSocket, state: &mut CompositorState| {
            cmd_tx.send(c).unwrap();
            let t0 = Instant::now();
            loop {
                step(sock, state);
                if let Ok(v) = seen_rx.try_recv() {
                    return v;
                }
                assert!(
                    t0.elapsed() < Duration::from_secs(10),
                    "the dock did not answer"
                );
            }
        };
        round(c, sock, state);
        for _ in 0..10 {
            step(sock, state);
        }
        round(Cmd::Look, sock, state)
    };

    let s = ask(Cmd::Look, &mut sock, &mut state);
    assert_eq!(s, Some((0, vec![2])), "one workspace holding both windows");

    // add: a second, empty, and shown
    let s = ask(Cmd::Add, &mut sock, &mut state);
    assert_eq!(s, Some((1, vec![2, 0])), "{s:?}");
    assert_eq!(state.pane.active_workspace(), 1);
    assert_eq!(state.pane.workspaces().len(), 2);

    // a window that opens now belongs to the shown workspace, and is not shown on the first
    sankasi_compositor::windows::add_window(
        &mut state,
        WindowId(3),
        "W3".into(),
        Rect {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        },
        "org.sankasi.t".into(),
    );
    let s = ask(Cmd::Look, &mut sock, &mut state);
    assert_eq!(s, Some((1, vec![2, 1])), "{s:?}");
    assert!(sankasi_compositor::windows::is_window_visible(
        &state,
        WindowId(3)
    ));
    assert!(!sankasi_compositor::windows::is_window_visible(
        &state,
        WindowId(1)
    ));
    // and one moved there counts there
    state.pane.set_window_workspace(1, Some(1));
    let s = ask(Cmd::Look, &mut sock, &mut state);
    assert_eq!(s, Some((1, vec![1, 2])), "{s:?}");

    // TS16: a second switch inside the first one's 500 ms transit is refused, so let it lapse before the next request
    let lapse = || std::thread::sleep(Duration::from_millis(600));
    lapse();
    // back to the first
    let s = ask(Cmd::Switch(0), &mut sock, &mut state);
    assert_eq!(s, Some((0, vec![1, 2])), "{s:?}");
    assert_eq!(state.pane.active_workspace(), 0);

    // one that does not exist changes nothing
    lapse();
    let s = ask(Cmd::Switch(9), &mut sock, &mut state);
    assert_eq!(s, Some((0, vec![1, 2])), "{s:?}");
    assert_eq!(state.pane.workspaces().len(), 2);

    drop(cmd_tx);
    dock.join().unwrap();

    // an app, once the desktop's clients come through the broker, is not offered the manager
    let conn = Connection::from_socket(UnixStream::connect(&path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    conn.display().get_registry(&q.handle(), ());
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let mut a = Dock::default();
        q.roundtrip(&mut a).unwrap();
        tx.send((a.mgr.is_some(), a.globals)).unwrap();
    });
    let t0 = Instant::now();
    let (offered, globals) = loop {
        step(&mut sock, &mut state);
        if let Ok(g) = rx.try_recv() {
            break g;
        }
        assert!(t0.elapsed() < Duration::from_secs(10));
    };
    t.join().unwrap();
    assert!(globals.iter().any(|g| g == "xdg_wm_base"), "{globals:?}");
    assert!(
        !offered,
        "an app does not see how the user arranged their windows: {globals:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_protocol_file_is_the_same_in_the_compositor_and_the_engine() {
    let ours = include_str!("../protocols/sankasi-workspace-v1.xml");
    let theirs = include_str!("../../crates/sankasi-ui/protocols/sankasi-workspace-v1.xml");
    assert_eq!(
        ours, theirs,
        "copy compositor/protocols/sankasi-workspace-v1.xml to engine/protocols"
    );
}

#[test]
fn a_move_window_request_puts_that_window_on_that_workspace_and_a_bad_one_changes_nothing() {
    use sankasi_compositor::workspace_mgmt::{Request, State};
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    for i in 1..=2u64 {
        sankasi_compositor::windows::add_window(
            &mut state,
            WindowId(i),
            format!("W{i}"),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 100,
            },
            "org.sankasi.t".into(),
        );
    }
    sankasi_compositor::windows::add_workspace(&mut state);
    let on =
        |s: &CompositorState, i: u64| sankasi_compositor::windows::window_workspace(s, WindowId(i));
    let mut ws = State::default();
    ws.requests.push(Request::MoveWindow(WindowId(2), 1));
    ws.apply(&mut state);
    assert_eq!(
        (on(&state, 1), on(&state, 2)),
        (0, 1),
        "only window 2 moved"
    );
    // a workspace past the strip and a window that is not there change nothing
    ws.requests.push(Request::MoveWindow(WindowId(1), 9));
    ws.requests.push(Request::MoveWindow(WindowId(77), 0));
    ws.apply(&mut state);
    assert_eq!((on(&state, 1), on(&state, 2)), (0, 1));
}
