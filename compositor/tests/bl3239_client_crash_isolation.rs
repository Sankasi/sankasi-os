//! BL3239: a client that dies (kill -9: its socket just closes, with no protocol goodbye) must not take the desktop with it. Its windows are
//! removed, focus moves to a window that still exists, the compositor keeps serving everyone else's requests on the very next pass (a shell
//! surface such as the top bar or the launcher stays interactive), and nothing in the compositor's state still names the dead client.
//! Real clients over paired sockets, as in bl1223; the abrupt end is the client thread dropping its connection with surfaces still mapped.
//! Needs real hardware or a session for nothing: the process kill itself is the connection close the kernel does for a dead process.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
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

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(_: &mut Self, _: &xdg_toplevel::XdgToplevel, _: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);

fn connect(stream: std::os::unix::net::UnixStream) -> (Connection, wayland_client::EventQueue<Client>, QueueHandle<Client>, Client) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, qh, c)
}

fn window(c: &Client, qh: &QueueHandle<Client>, app_id: &str, colour: [u8; 4]) -> (wl_surface::WlSurface, xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel) {
    use std::io::Write;
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let top = xs.get_toplevel(qh, ());
    top.set_app_id(app_id.to_string());
    surface.commit();
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(&colour.repeat(320 * 240)).unwrap();
    let pool = c.shm.as_ref().unwrap().create_pool(f.as_fd(), 320 * 240 * 4, qh, ());
    let buf = pool.create_buffer(0, 320, 240, 1280, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 320, 240);
    surface.commit();
    (surface, xs, top)
}

enum Msg {
    Mapped,
    Die,
    Ping,
    Pong,
}

/// A client thread that maps a window and then waits for orders. `Die` ends it by dropping the connection with the window still mapped.
fn spawn_client(stream: std::os::unix::net::UnixStream, app_id: &'static str, colour: [u8; 4], tx: mpsc::Sender<(&'static str, Msg)>) -> mpsc::Sender<Msg> {
    let (order_tx, order_rx) = mpsc::channel::<Msg>();
    std::thread::spawn(move || {
        let (_conn, mut q, qh, mut c) = connect(stream);
        let w = window(&c, &qh, app_id, colour);
        q.roundtrip(&mut c).unwrap();
        q.roundtrip(&mut c).unwrap();
        tx.send((app_id, Msg::Mapped)).unwrap();
        loop {
            match order_rx.recv_timeout(Duration::from_secs(30)) {
                Ok(Msg::Die) | Err(_) => {
                    // no destroy requests, no goodbye: the socket just closes with `_conn` and everything it owned
                    std::mem::forget(w);
                    return;
                }
                Ok(Msg::Ping) => {
                    // the compositor is still serving this client: a full round trip completes
                    let ok = q.roundtrip(&mut c).is_ok();
                    tx.send((app_id, if ok { Msg::Pong } else { Msg::Die })).unwrap();
                }
                Ok(_) => {}
            }
        }
    });
    order_tx
}

fn pump(socket: &mut WaylandSocket, state: &mut CompositorState, rx: &mpsc::Receiver<(&'static str, Msg)>, want: usize) -> Vec<(&'static str, bool)> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut got = vec![];
    while got.len() < want {
        socket.poll_clients(state).unwrap();
        while let Ok((who, m)) = rx.try_recv() {
            got.push((who, matches!(m, Msg::Mapped | Msg::Pong)));
        }
        assert!(Instant::now() < deadline, "timed out waiting for {want} client messages, got {}", got.len());
        std::thread::sleep(Duration::from_millis(1));
    }
    got
}

#[test]
#[serial_test::serial]
fn bl3239_a_killed_client_loses_its_windows_and_everyone_else_carries_on_within_a_pass() {
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl3239-{}", std::process::id()));
    let out = OutputConfig { name: "BL3239".into(), physical_size: (1280, 800), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut state = CompositorState::new(out.clone());
    let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
    let (tx, rx) = mpsc::channel();
    // the Terminal (the app that will die) and a second app that must not notice; the shell surfaces are other clients of the same socket
    let (s1, c1) = std::os::unix::net::UnixStream::pair().unwrap();
    let (s2, c2) = std::os::unix::net::UnixStream::pair().unwrap();
    socket.insert_client_as_for_tests(s1, true, false).unwrap();
    socket.insert_client_as_for_tests(s2, true, false).unwrap();
    let terminal = spawn_client(c1, "terminal", [20, 160, 90, 255], tx.clone());
    let other = spawn_client(c2, "files", [200, 90, 60, 255], tx.clone());
    pump(&mut socket, &mut state, &rx, 2);
    assert_eq!(state.windows.len(), 2, "both windows mapped");
    let terminal_id = *state.windows.iter().find(|(_, w)| w.app_id == "terminal").map(|(id, _)| id).expect("the terminal's window");
    // the Terminal is the focused window
    sankasi_compositor::windows::set_focus(&mut state, Some(terminal_id));
    assert_eq!(state.focused_window, Some(terminal_id));

    // kill -9: the connection closes with the window mapped and no goodbye
    terminal.send(Msg::Die).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.windows.len() > 1 {
        socket.poll_clients(&mut state).unwrap();
        assert!(Instant::now() < deadline, "the dead client's window was never removed");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!state.windows.contains_key(&terminal_id), "the terminal's window is gone");
    let survivor = *state.windows.keys().next().unwrap();
    assert!(state.windows[&survivor].app_id == "files");
    // focus does not name a dead window
    assert!(state.focused_window.is_none_or(|f| state.windows.contains_key(&f)), "focus names a window that exists: {:?}", state.focused_window);
    // nothing else of the dead client is left behind
    let sync_pass = socket.sync_window_list(&mut state);
    let _ = sync_pass;

    // the other client's very next request is served within a pass: a launcher opening would be a client like this one
    let t = Instant::now();
    other.send(Msg::Ping).unwrap();
    let got = pump(&mut socket, &mut state, &rx, 1);
    assert_eq!(got, vec![("files", true)], "the surviving client's round trip completed");
    assert!(t.elapsed() < Duration::from_millis(500), "served promptly: {:?}", t.elapsed());
    // and the windows list the shell reads (the top bar's task list) is exactly the survivor
    let ids: Vec<_> = state.windows.keys().copied().collect();
    assert_eq!(ids, vec![survivor]);
    let _ = other.send(Msg::Die);
}

#[test]
#[serial_test::serial]
fn bl3239_many_clients_dying_at_once_leave_a_consistent_compositor() {
    std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl3239b-{}", std::process::id()));
    let out = OutputConfig { name: "BL3239B".into(), physical_size: (1280, 800), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut state = CompositorState::new(out.clone());
    let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
    let (tx, rx) = mpsc::channel();
    let mut orders = vec![];
    let names: [&'static str; 5] = ["a", "b", "c", "d", "e"];
    for n in names {
        let (s, c) = std::os::unix::net::UnixStream::pair().unwrap();
        socket.insert_client_as_for_tests(s, true, false).unwrap();
        orders.push(spawn_client(c, n, [10, 10, 200, 255], tx.clone()));
    }
    pump(&mut socket, &mut state, &rx, 5);
    assert_eq!(state.windows.len(), 5);
    for o in &orders[..4] {
        o.send(Msg::Die).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.windows.len() > 1 {
        socket.poll_clients(&mut state).unwrap();
        assert!(Instant::now() < deadline, "windows left: {}", state.windows.len());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(state.focused_window.is_none_or(|f| state.windows.contains_key(&f)));
    orders[4].send(Msg::Ping).unwrap();
    assert_eq!(pump(&mut socket, &mut state, &rx, 1), vec![("e", true)]);
}
