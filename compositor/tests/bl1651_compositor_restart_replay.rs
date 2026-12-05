//! BL1651: the compositor restarts and replays the window manager (docs/design/fluid.md section 20, "Compositor crash").
//!
//! Two real Wayland clients (Files and Terminal) map windows on compositor A. The window manager state is persisted as it
//! changes. Compositor A is killed (its socket and state dropped); a new compositor B starts, reads the state the dead one left
//! and replays it; the two clients reconnect and create their windows again. Both windows must return with identical geometry,
//! workspace, tiling and focus within 3 s, a CompositorRestarted event must report 2 restored surfaces, and the clients must be
//! connected to B at the end (a roundtrip with each succeeds).
#![cfg(feature = "wayland")]

use sankasi_compositor::session_restore;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::telemetry::Event;
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: u32,
    /// the size the compositor last configured the toplevel to (0 x 0 until it says)
    size: (i32, i32),
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(s: &mut Self, xs: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured += 1;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(s: &mut Self, _: &xdg_toplevel::XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_toplevel::Event::Configure { width, height, .. } = e {
            if width > 0 && height > 0 {
                s.size = (width, height);
            }
        }
    }
}

/// What the main thread tells a client.
enum Cmd {
    /// the compositor died: connect to the new one over this stream and map the window again
    Reconnect(UnixStream),
    /// do a roundtrip: the client is still connected
    Ping,
    Stop,
}
/// What a client reports.
#[derive(Debug, PartialEq)]
enum Msg {
    Mapped(&'static str),
    Pong(&'static str, bool),
}

fn map_window(stream: UnixStream, app_id: &'static str) -> (Connection, wayland_client::EventQueue<Client>, Client, wl_surface::WlSurface, xdg_toplevel::XdgToplevel) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.to_string());
    surface.commit();
    q.roundtrip(&mut c).unwrap();
    // a client with something to show commits a real buffer at the size the compositor configured and draws again at every size it
    // is configured to afterwards, as a toolkit client does; it is mapped once its size has settled
    let mut committed = (0, 0);
    let mut quiet = 0;
    let mut files = Vec::new();
    for _ in 0..200 {
        let want = if c.size.0 > 0 { c.size } else { (320, 240) };
        if want != committed {
            let (w, h) = want;
            let mut f = tempfile::tempfile().unwrap();
            std::io::Write::write_all(&mut f, &[90u8, 120, 200, 255].repeat((w * h) as usize)).unwrap();
            let pool = c.shm.as_ref().unwrap().create_pool(f.as_fd(), w * h * 4, &qh, ());
            let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buf), 0, 0);
            surface.damage_buffer(0, 0, w, h);
            surface.commit();
            committed = want;
            quiet = 0;
            files.push(f);
        } else {
            quiet += 1;
            if quiet >= 5 {
                break;
            }
        }
        q.roundtrip(&mut c).unwrap();
    }
    assert!(quiet >= 5, "the window's size did not settle");
    (conn, q, c, surface, top)
}

fn spawn_client(app_id: &'static str, first: UnixStream, cmds: mpsc::Receiver<Cmd>, msgs: mpsc::Sender<Msg>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut live = map_window(first, app_id);
        msgs.send(Msg::Mapped(app_id)).unwrap();
        loop {
            match cmds.recv_timeout(Duration::from_secs(60)) {
                Ok(Cmd::Reconnect(stream)) => {
                    // the old connection is dead: drop it and map the window on the new compositor
                    drop(live);
                    live = map_window(stream, app_id);
                    msgs.send(Msg::Mapped(app_id)).unwrap();
                }
                Ok(Cmd::Ping) => {
                    let ok = live.1.roundtrip(&mut live.2).is_ok();
                    msgs.send(Msg::Pong(app_id, ok)).unwrap();
                }
                Ok(Cmd::Stop) | Err(_) => return,
            }
        }
    })
}

fn output() -> OutputConfig {
    OutputConfig {
        name: "BL1651".into(),
        physical_size: (1600, 900),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

fn pump(socket: &mut WaylandSocket, state: &mut CompositorState, mut done: impl FnMut(&CompositorState) -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(state) {
        socket.poll_clients(state).unwrap();
        // what the compositor's frame loop does every frame: tell clients their sizes
        socket.send_configures(state);
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Serve the clients until `n` messages arrived from them (a client's roundtrips need the compositor to answer).
fn serve_until_messages(socket: &mut WaylandSocket, state: &mut CompositorState, rx: &mpsc::Receiver<Msg>, n: usize) -> Vec<Msg> {
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while got.len() < n {
        socket.poll_clients(state).unwrap();
        socket.send_configures(state);
        while let Ok(m) = rx.try_recv() {
            got.push(m);
        }
        assert!(Instant::now() < deadline, "the clients did not answer: {got:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
    got
}

fn window_of(state: &CompositorState, app: &str) -> WindowId {
    *state.windows.iter().find(|(_, w)| w.app_id == app).map(|(id, _)| id).unwrap_or_else(|| panic!("no window of {app}"))
}

#[test]
#[serial_test::serial]
fn bl1651_files_and_terminal_return_after_the_compositor_is_killed_and_restarted() {
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl1651-{}", std::process::id()));
    let dir = tempfile::tempdir().unwrap();
    let wm_path = dir.path().join("wm-state.json");

    // ---- compositor A with two clients --------------------------------------------------------------------------------
    let mut a = CompositorState::new(output());
    a.restoration.set_paths(Some(wm_path.clone()), None);
    let mut sock_a = WaylandSocket::bind_with_output(&output()).unwrap();
    let apps: [&'static str; 2] = ["sankasi-files", "sankasi-terminal"];
    let (msg_tx, msg_rx) = mpsc::channel();
    let mut cmd_tx = Vec::new();
    let mut threads = Vec::new();
    for app in apps {
        let (server, client) = UnixStream::pair().unwrap();
        sock_a.insert_client_as_for_tests(server, true, false).unwrap();
        let (tx, rx) = mpsc::channel();
        cmd_tx.push(tx);
        threads.push(spawn_client(app, client, rx, msg_tx.clone()));
    }
    pump(&mut sock_a, &mut a, |s| s.windows.len() == 2, "both windows to map on A");
    let mapped = serve_until_messages(&mut sock_a, &mut a, &msg_rx, 2);
    assert!(mapped.iter().all(|m| matches!(m, Msg::Mapped(_))), "{mapped:?}");

    // the user's arrangement: Files floating at a frame of its own on workspace 1, Terminal tiled to the right on workspace 1,
    // Terminal focused, workspace 1 shown
    let (files_a, term_a) = (window_of(&a, "sankasi-files"), window_of(&a, "sankasi-terminal"));
    a.windows.get_mut(&files_a).unwrap().maximized = false;
    a.windows.get_mut(&files_a).unwrap().geometry = Rect { x: 130, y: 170, width: 640, height: 420 };
    a.windows.get_mut(&term_a).unwrap().maximized = false;
    a.windows.get_mut(&term_a).unwrap().geometry = Rect { x: 810, y: 100, width: 700, height: 640 };
    a.pane.set_tile(term_a.0, sankasi_pane::TileZone::RightHalf, Some(sankasi_pane::model::Rect { x: 700, y: 200, width: 420, height: 320 }));
    assert!(sankasi_compositor::windows::move_window_to_workspace(&mut a, files_a, 1));
    assert!(sankasi_compositor::windows::move_window_to_workspace(&mut a, term_a, 1));
    assert!(a.pane.switch_workspace(1));
    sankasi_compositor::windows::set_focus(&mut a, Some(term_a));
    let want_files = session_restore::placement_of(&a, files_a).unwrap();
    let want_term = session_restore::placement_of(&a, term_a).unwrap();
    assert_eq!(a.focused_window, Some(term_a));
    assert!(session_restore::persist_wm_state(&mut a), "the window manager state is on disk");

    // ---- the compositor is killed -------------------------------------------------------------------------------------
    drop(sock_a);
    drop(a);

    // ---- compositor B replays what A left ------------------------------------------------------------------------------
    let started = Instant::now();
    let snap = session_restore::read_wm_state(&wm_path).expect("the dead compositor left its state");
    let mut b = CompositorState::new(output());
    session_restore::arm_replay(&mut b, &snap);
    let mut sock_b = WaylandSocket::bind_with_output(&output()).unwrap();
    for tx in &cmd_tx {
        let (server, client) = UnixStream::pair().unwrap();
        sock_b.insert_client_as_for_tests(server, true, false).unwrap();
        tx.send(Cmd::Reconnect(client)).unwrap();
    }
    pump(&mut sock_b, &mut b, |s| s.windows.len() == 2 && s.restoration.restored() == 2, "both windows to return on B");
    let mapped = serve_until_messages(&mut sock_b, &mut b, &msg_rx, 2);
    assert!(mapped.iter().all(|m| matches!(m, Msg::Mapped(_))), "{mapped:?}");
    assert!(started.elapsed() < Duration::from_secs(3), "both windows are back within 3 s: {:?}", started.elapsed());

    let (files_b, term_b) = (window_of(&b, "sankasi-files"), window_of(&b, "sankasi-terminal"));
    let got_files = session_restore::placement_of(&b, files_b).unwrap();
    let got_term = session_restore::placement_of(&b, term_b).unwrap();
    assert_eq!((got_files.x, got_files.y, got_files.width, got_files.height), (want_files.x, want_files.y, want_files.width, want_files.height), "Files geometry");
    assert_eq!((got_term.x, got_term.y, got_term.width, got_term.height), (want_term.x, want_term.y, want_term.width, want_term.height), "Terminal geometry");
    assert_eq!(got_files.workspace, want_files.workspace, "Files workspace");
    assert_eq!(got_term.workspace, want_term.workspace, "Terminal workspace");
    assert_eq!(got_term.tile, want_term.tile, "Terminal tiling");
    assert_eq!(got_files.maximized, want_files.maximized);
    assert_eq!(b.pane.active_workspace(), 1, "the shown workspace");

    // the restart is reported once with the two surfaces it restored
    assert_eq!(session_restore::report_restart(&mut b), Some(2));
    assert_eq!(b.focused_window, Some(term_b), "Terminal has the focus again");
    let ev: Vec<(String, u32)> = b
        .telemetry
        .events()
        .filter_map(|e| match e {
            Event::CompositorRestarted { reason, restored_surfaces } => Some((reason.clone(), *restored_surfaces)),
            _ => None,
        })
        .collect();
    assert_eq!(ev, vec![("crash_restart".to_string(), 2)], "CompositorRestarted with restored surface count 2");

    // the clients are connected to B: each answers a roundtrip while B serves them
    for tx in &cmd_tx {
        tx.send(Cmd::Ping).unwrap();
    }
    let mut pongs = serve_until_messages(&mut sock_b, &mut b, &msg_rx, 2);
    pongs.sort_by_key(|m| format!("{m:?}"));
    assert_eq!(pongs, vec![Msg::Pong("sankasi-files", true), Msg::Pong("sankasi-terminal", true)], "clients stay connected");
    assert_eq!(b.windows.len(), 2, "no window was lost or duplicated");

    for tx in &cmd_tx {
        let _ = tx.send(Cmd::Stop);
    }
    for t in threads {
        t.join().unwrap();
    }
}
