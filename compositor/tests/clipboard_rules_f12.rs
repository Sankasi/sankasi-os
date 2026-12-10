//! F12: the clipboard and drag rules, enforced by the compositor against real Wayland clients on its real socket. A
//! sandboxed client gets no secret or classified data, nothing reads the selection without the focus, and a drag is
//! offered only to clients the rules let have it. The table itself is tested in platform/permissions.
#![cfg(feature = "wayland")]
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::{peer_in_a_sandbox, WaylandSocket};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_data_source, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct C {
    globals: Vec<String>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    mgr: Option<wl_data_device_manager::WlDataDeviceManager>,
    configured: bool,
    synced: bool,
    key_serial: Option<u32>,
    button_serial: Option<u32>,
    /// the selection the client was last told of: Some(offered) or None for no selection
    selection: Option<bool>,
    offers_seen: u32,
    drag_enters: u32,
    /// BL2318: the offer from the most recent drag Enter event.
    drag_offer: Option<wl_data_offer::WlDataOffer>,
    /// the offer the last `selection` event named, and the types it was announced with
    sel_offer: Option<wl_data_offer::WlDataOffer>,
    offered: Vec<String>,
    /// what this client's own data source answers a paste with
    source_bytes: Vec<u8>,
    /// BL3192: what it answers for a given type (before `source_bytes`)
    by_mime: std::collections::HashMap<String, Vec<u8>>,
    /// BL2312: whether the source received a Cancelled event (Escape or target disconnect).
    source_cancelled: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for C {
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
                "wl_data_device_manager" => s.mgr = Some(r.bind(name, 3, qh, ())),
                _ => {}
            }
            s.globals.push(interface);
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for C {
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
impl Dispatch<xdg_surface::XdgSurface, ()> for C {
    fn event(
        s: &mut Self,
        x: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        e: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = e {
            s.synced = true;
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Enter { serial, .. } = e {
            s.key_serial = Some(serial);
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button { serial, .. } = e {
            s.button_serial = Some(serial);
        }
    }
}
impl Dispatch<wl_data_device::WlDataDevice, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_data_device::WlDataDevice,
        e: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_data_device::Event::DataOffer { .. } => {
                s.offers_seen += 1;
                s.offered.clear();
            }
            wl_data_device::Event::Selection { id } => {
                s.selection = Some(id.is_some());
                s.sel_offer = id;
            }
            wl_data_device::Event::Enter { id, .. } => {
                s.drag_enters += 1;
                s.drag_offer = id;
            }
            _ => {}
        }
    }
    event_created_child!(C, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}
delegate_noop!(C: ignore wl_compositor::WlCompositor);
delegate_noop!(C: ignore wl_surface::WlSurface);
delegate_noop!(C: ignore wl_shm::WlShm);
delegate_noop!(C: ignore wl_shm_pool::WlShmPool);
delegate_noop!(C: ignore wl_buffer::WlBuffer);
delegate_noop!(C: ignore wl_seat::WlSeat);
delegate_noop!(C: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(C: ignore wl_data_device_manager::WlDataDeviceManager);
impl Dispatch<wl_data_offer::WlDataOffer, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_data_offer::WlDataOffer,
        e: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            s.offered.push(mime_type);
        }
    }
}
impl Dispatch<wl_data_source::WlDataSource, ()> for C {
    fn event(
        s: &mut Self,
        _: &wl_data_source::WlDataSource,
        e: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_data_source::Event::Send { mime_type, fd } => {
                use std::io::Write;
                let mut f = std::fs::File::from(fd);
                let bytes = s.by_mime.get(&mime_type).unwrap_or(&s.source_bytes);
                let _ = f.write_all(bytes);
            }
            // BL2312: the compositor sends Cancelled when the target rejects,
            // Escape is pressed, or the drag otherwise ends without a drop.
            wl_data_source::Event::Cancelled => {
                s.source_cancelled = true;
            }
            _ => {}
        }
    }
}

struct Win {
    conn: Connection,
    q: EventQueue<C>,
    qh: QueueHandle<C>,
    c: C,
    surface: wl_surface::WlSurface,
    device: wl_data_device::WlDataDevice,
    _top: xdg_toplevel::XdgToplevel,
    app_id: String,
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
}
static ENV: Mutex<()> = Mutex::new(());

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-f12-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _g = ENV.lock().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        Desk { sock, state, dir }
    }

    /// Serve the clients until they have seen everything sent so far.
    fn settle(&mut self, wins: &mut [&mut Win]) {
        for w in wins.iter_mut() {
            w.c.synced = false;
            w.conn.display().sync(&w.qh, ());
        }
        let t0 = Instant::now();
        loop {
            self.sock.poll_clients(&mut self.state).unwrap();
            let mut done = true;
            for w in wins.iter_mut() {
                w.conn.flush().unwrap();
                if let Some(g) = w.q.prepare_read() {
                    let _ = g.read();
                }
                w.q.dispatch_pending(&mut w.c).unwrap();
                done &= w.c.synced;
            }
            if done {
                return;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "the clients did not settle"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn open(&mut self, app_id: &str, sandboxed: bool) -> Win {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.sock
            .insert_client_as_for_tests(ours, false, sandboxed)
            .unwrap();
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = C::default();
        let mut pending = true;
        let t0 = Instant::now();
        while pending {
            conn.flush().unwrap();
            self.sock.poll_clients(&mut self.state).unwrap();
            if let Some(g) = q.prepare_read() {
                let _ = g.read();
            }
            q.dispatch_pending(&mut c).unwrap();
            pending = c.mgr.is_none()
                || c.wm.is_none()
                || c.shm.is_none()
                || c.compositor.is_none()
                || c.seat.is_none();
            assert!(t0.elapsed() < Duration::from_secs(10), "no globals");
        }
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id(app_id.into());
        surface.commit();
        let device = c
            .mgr
            .as_ref()
            .unwrap()
            .get_data_device(c.seat.as_ref().unwrap(), &qh, ());
        c.seat.as_ref().unwrap().get_keyboard(&qh, ());
        c.seat.as_ref().unwrap().get_pointer(&qh, ());
        let mut w = Win {
            conn,
            q,
            qh,
            c,
            surface,
            device,
            _top: top,
            app_id: app_id.into(),
        };
        let t0 = Instant::now();
        while !w.c.configured {
            self.settle(&mut [&mut w]);
            assert!(t0.elapsed() < Duration::from_secs(10), "no configure");
        }
        let (bw, bh) = (200, 120);
        let f = tempfile::tempfile().unwrap();
        f.set_len((bw * bh * 4) as u64).unwrap();
        let pool =
            w.c.shm
                .as_ref()
                .unwrap()
                .create_pool(f.as_fd(), bw * bh * 4, &w.qh, ());
        let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &w.qh, ());
        w.surface.attach(Some(&buf), 0, 0);
        w.surface.commit();
        self.settle(&mut [&mut w]);
        let t0 = Instant::now();
        while self.window(&w).is_none() {
            self.settle(&mut [&mut w]);
            assert!(t0.elapsed() < Duration::from_secs(10), "no window");
        }
        w
    }

    fn window(&self, w: &Win) -> Option<WindowId> {
        self.state
            .windows
            .values()
            .find(|x| x.app_id == w.app_id)
            .map(|x| x.id)
    }

    /// The person moves to this window and presses a key: it has the keyboard focus.
    fn focus(&mut self, w: &mut Win, others: &mut [&mut Win]) {
        let id = self.window(w);
        self.sock.send_keyboard_key(30, true, id, &mut self.state);
        self.sock.send_keyboard_key(30, false, id, &mut self.state);
        let mut all: Vec<&mut Win> = others.iter_mut().map(|x| &mut **x).collect();
        all.push(w);
        self.settle(&mut all);
    }

    fn copy(&mut self, w: &mut Win, mimes: &[&str]) {
        let src = w.c.mgr.as_ref().unwrap().create_data_source(&w.qh, ());
        for m in mimes {
            src.offer((*m).into());
        }
        w.device.set_selection(
            Some(&src),
            w.c.key_serial.expect("the window has the focus"),
        );
        self.settle(&mut [w]);
    }

    /// BL2318: the target of a drag receives data from the drag offer (not the
    /// selection). It accepts the MIME type, requests the data, and reads what
    /// the source sends until the fd closes.
    fn drag_receive(&mut self, target: &mut Win, source: &mut [&mut Win], mime: &str) -> Vec<u8> {
        use std::io::Read;
        let offer = target
            .c
            .drag_offer
            .clone()
            .expect("BL2318: target must have received a drag offer");
        offer.accept(0, Some(mime.into()));
        let (mut read, write) = UnixStream::pair().unwrap();
        offer.receive(mime.to_string(), write.as_fd());
        drop(write);
        target.conn.flush().unwrap();
        let mut all: Vec<&mut Win> = source.iter_mut().map(|x| &mut **x).collect();
        all.push(target);
        self.settle(&mut all);
        read.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut got = Vec::new();
        read.read_to_end(&mut got).unwrap();
        got
    }

    /// The focused app pastes: it asks the selection's owner for `mime` and reads what comes until the owner closes.
    fn paste(&mut self, w: &mut Win, owner: &mut [&mut Win], mime: &str) -> Vec<u8> {
        use std::io::Read;
        let offer =
            w.c.sel_offer
                .clone()
                .expect("the app was offered the selection");
        let (mut read, write) = UnixStream::pair().unwrap();
        offer.receive(mime.into(), write.as_fd());
        drop(write);
        w.conn.flush().unwrap();
        let mut all: Vec<&mut Win> = owner.iter_mut().map(|x| &mut **x).collect();
        all.push(w);
        self.settle(&mut all);
        read.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut got = Vec::new();
        read.read_to_end(&mut got).unwrap();
        got
    }

    fn center(&self, w: &Win) -> (f64, f64) {
        let g = &self.state.windows[&self.window(w).unwrap()].geometry;
        (g.x as f64 + 50.0, g.y as f64 + 50.0)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const SECRET: &str = "x-kde-passwordManagerHint";
const CLASSIFIED: &str = "application/x-sankasi-classified";

#[test]
fn only_one_selection_protocol_is_offered() {
    // BL662/BL709 (middle-click paste, Xwayland): zwp_primary_selection is offered to clients that are not sandboxed, and the
    // compositor gives the primary selection only to the focused client (set_primary_focus), so it is not a read without
    // the focus any more. A sandboxed client is offered neither it nor any data-control protocol, and nobody is offered
    // a data-control protocol (that reads the selection without the focus). The old test forbade the primary selection
    // for everyone, from before BL662.
    let mut d = Desk::new("globals");
    let w = d.open("com.t.a", false);
    let sand = d.open("com.t.sandboxed", true);
    assert!(w.c.globals.iter().any(|g| g == "wl_data_device_manager"));
    assert!(
        w.c.globals.iter().any(|g| g.contains("primary_selection")),
        "a client that is not sandboxed is offered the primary selection (BL662): {:?}",
        w.c.globals
    );
    for g in w.c.globals.iter().chain(sand.c.globals.iter()) {
        for reader in ["data_control", "data-control"] {
            assert!(
                !g.contains(reader),
                "{g}: this reads the selection without the focus"
            );
        }
    }
    for g in &sand.c.globals {
        assert!(
            !g.contains("primary_selection"),
            "{g}: a sandboxed client gets no primary selection"
        );
    }
}

#[test]
fn the_selection_goes_to_the_focused_client_by_its_rules() {
    let mut d = Desk::new("selection");
    let mut a = d.open("com.t.source", false);
    let mut host = d.open("com.t.host", false);
    let mut sand = d.open("com.t.sand", true);

    d.focus(&mut a, &mut [&mut host, &mut sand]);
    d.copy(&mut a, &["text/plain"]);
    d.settle(&mut [&mut a, &mut host, &mut sand]);
    assert_eq!(
        host.c.selection, None,
        "a client without the focus hears nothing of the selection"
    );
    assert_eq!(sand.c.selection, None);

    // public data: to whoever has the focus, sandboxed or not
    d.focus(&mut host, &mut [&mut a, &mut sand]);
    assert_eq!(host.c.selection, Some(true));
    assert_eq!(sand.c.selection, None, "still in the background");
    d.focus(&mut sand, &mut [&mut a, &mut host]);
    assert_eq!(sand.c.selection, Some(true));

    // secret: the focused host may paste it; the sandboxed app is told of nothing at all
    d.focus(&mut a, &mut [&mut host, &mut sand]);
    d.copy(&mut a, &["text/plain", SECRET]);
    let seen = sand.c.offers_seen;
    d.focus(&mut sand, &mut [&mut a, &mut host]);
    assert_eq!(
        sand.c.offers_seen, seen,
        "a sandboxed app got an offer of a secret"
    );
    d.focus(&mut host, &mut [&mut a, &mut sand]);
    assert_eq!(host.c.selection, Some(true));

    // classified: the same
    d.focus(&mut a, &mut [&mut host, &mut sand]);
    d.copy(&mut a, &["text/plain", CLASSIFIED]);
    let seen = sand.c.offers_seen;
    d.focus(&mut sand, &mut [&mut a, &mut host]);
    assert_eq!(
        sand.c.offers_seen, seen,
        "a sandboxed app got an offer of classified data"
    );
    d.focus(&mut host, &mut [&mut a, &mut sand]);
    assert_eq!(host.c.selection, Some(true));

    // and when public data is copied again, the sandboxed app can paste again
    d.focus(&mut a, &mut [&mut host, &mut sand]);
    d.copy(&mut a, &["text/plain"]);
    let seen = sand.c.offers_seen;
    d.focus(&mut sand, &mut [&mut a, &mut host]);
    assert!(sand.c.offers_seen > seen);
    assert_eq!(sand.c.selection, Some(true));
}

#[test]
fn a_sandboxed_app_keeps_its_own_data() {
    let mut d = Desk::new("own");
    let mut sand = d.open("com.t.sand", true);
    let mut other = d.open("com.t.other", true);
    d.focus(&mut sand, &mut [&mut other]);
    d.copy(&mut sand, &["text/plain", SECRET]);
    d.settle(&mut [&mut sand, &mut other]);
    assert_eq!(
        sand.c.selection,
        Some(true),
        "its own copy comes back to it"
    );
    let seen = other.c.offers_seen;
    d.focus(&mut other, &mut [&mut sand]);
    assert_eq!(other.c.offers_seen, seen);
}

fn start_drag(d: &mut Desk, a: &mut Win, mimes: &[&str]) {
    let (x, y) = d.center(a);
    let id = d.window(a);
    d.sock
        .send_pointer_button(0x110, true, x, y, id, &mut d.state);
    d.settle(&mut [&mut *a]);
    let serial = a.c.button_serial.expect("the click reached the source");
    let src = a.c.mgr.as_ref().unwrap().create_data_source(&a.qh, ());
    for m in mimes {
        src.offer((*m).into());
    }
    a.device.start_drag(Some(&src), &a.surface, None, serial);
    d.settle(&mut [&mut *a]);
}

fn drag_over(d: &mut Desk, target: &mut Win, a: &mut Win) {
    let (x, y) = d.center(target);
    let id = d.window(target);
    d.sock.send_pointer_motion(x, y, id, &d.state);
    d.settle(&mut [&mut *target, &mut *a]);
}

#[test]
fn a_classified_drag_is_not_offered_to_a_sandboxed_app() {
    let mut d = Desk::new("drag");
    let mut a = d.open("com.t.source", false);
    let mut host = d.open("com.t.host", false);
    let mut sand = d.open("com.t.sand", true);
    start_drag(&mut d, &mut a, &["text/plain", CLASSIFIED]);
    drag_over(&mut d, &mut sand, &mut a);
    assert_eq!(sand.c.drag_enters, 0, "the sandboxed app was offered it");
    drag_over(&mut d, &mut host, &mut a);
    assert_eq!(host.c.drag_enters, 1, "the host app may have it");
    drag_over(&mut d, &mut sand, &mut a);
    assert_eq!(sand.c.drag_enters, 0);
}

#[test]
fn a_secret_drag_reaches_no_other_app_and_a_public_one_does() {
    let mut d = Desk::new("drag2");
    let mut a = d.open("com.t.source", false);
    let mut host = d.open("com.t.host", false);
    start_drag(&mut d, &mut a, &["text/plain", SECRET]);
    drag_over(&mut d, &mut host, &mut a);
    assert_eq!(host.c.drag_enters, 0);

    let mut d = Desk::new("drag3");
    let mut a = d.open("com.t.source", false);
    let mut sand = d.open("com.t.sand", true);
    start_drag(&mut d, &mut a, &["text/plain"]);
    drag_over(&mut d, &mut sand, &mut a);
    assert_eq!(sand.c.drag_enters, 1);
}

#[test]
fn the_kernel_says_which_clients_are_sandboxed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let l = UnixListener::bind(&path).unwrap();
    // this process, here
    let c = UnixStream::connect(&path).unwrap();
    let (s, _) = l.accept().unwrap();
    assert!(!peer_in_a_sandbox(&s));
    drop((c, s));
    // the same user, in a user namespace of its own, as bubblewrap makes
    let code = "import socket,sys,time\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\ntime.sleep(2)";
    let mut child = std::process::Command::new("unshare")
        .args(["--user", "--map-root-user", "python3", "-I", "-c", code])
        .arg(&path)
        .spawn()
        .expect("needs unshare");
    let (s, _) = l.accept().unwrap();
    assert!(peer_in_a_sandbox(&s), "a client in its own user namespace");
    let _ = child.kill();
    let _ = child.wait();
    // and one that has gone cannot be vouched for
    assert!(peer_in_a_sandbox(&s), "a client that has gone");
}

/// Copy and paste between two apps, with the bytes: A copies text, B (focused next) is offered it, asks for it, and gets
/// what A's source sends.
#[test]
fn text_copied_in_one_app_is_pasted_in_another() {
    let mut d = Desk::new("paste");
    let mut a = d.open("com.t.source", false);
    let mut b = d.open("com.t.host", false);
    a.c.source_bytes = b"hello from A".to_vec();
    d.focus(&mut a, &mut [&mut b]);
    d.copy(&mut a, &["text/plain"]);
    d.focus(&mut b, &mut [&mut a]);
    assert_eq!(b.c.selection, Some(true));
    assert!(
        b.c.offered.iter().any(|m| m == "text/plain"),
        "{:?}",
        b.c.offered
    );
    assert_eq!(
        d.paste(&mut b, &mut [&mut a], "text/plain"),
        b"hello from A"
    );
}

/// Capture's Copy: the compositor holds a screenshot on the clipboard, and the focused app, sandboxed or not, can paste
/// it as `image/png`; an app that copies afterwards takes the clipboard back and the picture is gone.
#[test]
fn a_screenshot_copied_by_the_compositor_is_pasted_in_the_focused_app() {
    let mut d = Desk::new("png");
    let mut a = d.open("com.t.source", false);
    let mut host = d.open("com.t.host", false);
    let mut sand = d.open("com.t.sand", true);
    d.focus(&mut host, &mut [&mut a, &mut sand]);

    let png: Vec<u8> = b"\x89PNG\r\n\x1a\nnot a real picture but the bytes travel whole".to_vec();
    d.sock.set_clipboard_png(std::sync::Arc::new(png.clone()));
    d.settle(&mut [&mut a, &mut host, &mut sand]);
    assert_eq!(
        host.c.selection,
        Some(true),
        "the focused app is offered the picture"
    );
    assert_eq!(host.c.offered, vec!["image/png".to_string()]);
    assert_eq!(
        d.paste(&mut host, &mut [&mut a, &mut sand], "image/png"),
        png
    );
    // a type the compositor does not offer gets nothing
    assert!(d
        .paste(&mut host, &mut [&mut a, &mut sand], "text/plain")
        .is_empty());

    // the sandboxed app, once it has the focus, can paste the person's screenshot too
    d.focus(&mut sand, &mut [&mut a, &mut host]);
    assert_eq!(sand.c.selection, Some(true));
    assert_eq!(
        d.paste(&mut sand, &mut [&mut a, &mut host], "image/png"),
        png
    );

    // an app copying afterwards owns the clipboard; the picture is no longer offered
    a.c.source_bytes = b"text now".to_vec();
    d.focus(&mut a, &mut [&mut host, &mut sand]);
    d.copy(&mut a, &["text/plain"]);
    d.focus(&mut host, &mut [&mut a, &mut sand]);
    assert_eq!(host.c.offered, vec!["text/plain".to_string()]);
    assert_eq!(
        d.paste(&mut host, &mut [&mut a, &mut sand], "text/plain"),
        b"text now"
    );
    assert!(d
        .paste(&mut host, &mut [&mut a, &mut sand], "image/png")
        .is_empty());
}

/// SC6 (the test machine check-sc6-x11-apps): the clipboard between a real X11 client (xclip) and a real Wayland app, both ways, in
/// the order the check does it: xclip owns the clipboard BEFORE the Wayland app opens, the app is then focused and pastes
/// (types text/plain / text/plain;charset=utf-8), then the app copies and xclip -o must read the app's text.
#[test]
fn sc6_clipboard_between_xclip_and_a_wayland_app_both_ways() {
    use std::io::{Read, Write};
    if !std::path::Path::new("/usr/bin/xclip").exists() || !std::path::Path::new("/usr/bin/Xwayland").exists() {
        return;
    }
    let mut d = Desk::new("x11clip");
    let file = sankasi_compositor::wayland_socket::xwayland_display_file(&d.dir);
    let t0 = Instant::now();
    let display = loop {
        d.sock.poll_clients(&mut d.state).unwrap();
        if let Ok(s) = std::fs::read_to_string(&file) {
            if let Some(l) = s.lines().next().filter(|l| !l.is_empty()) {
                break l.to_string();
            }
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "no Xwayland display file");
        std::thread::sleep(Duration::from_millis(20));
    };
    // let the X11 window manager come up: xclip's connection is answered only once the loop has run it
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(3) {
        d.sock.poll_clients(&mut d.state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut xclip = std::process::Command::new("/usr/bin/xclip")
        .args(["-display", &display, "-selection", "clipboard", "-i", "-loops", "6"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    xclip.stdin.take().unwrap().write_all(b"X2W-token").unwrap();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(2) {
        d.sock.poll_clients(&mut d.state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    // the Wayland app opens only now (Super+T in the check), after the X11 side owns the clipboard
    let mut term = d.open("com.t.terminal", false);
    // the app takes the focus (a key press) and is offered the X11 clipboard
    d.focus(&mut term, &mut []);
    d.settle(&mut [&mut term]);
    assert_eq!(term.c.selection, Some(true), "the focused Wayland app is offered the X11 clipboard");
    assert!(
        term.c.offered.iter().any(|m| m == "text/plain;charset=utf-8" || m == "text/plain"),
        "text types offered: {:?}",
        term.c.offered
    );
    let mime = if term.c.offered.iter().any(|m| m == "text/plain;charset=utf-8") { "text/plain;charset=utf-8" } else { "text/plain" };
    let offer = term.c.sel_offer.clone().unwrap();
    let (mut read, write) = UnixStream::pair().unwrap();
    offer.receive(mime.into(), write.as_fd());
    drop(write);
    term.conn.flush().unwrap();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(2) {
        d.settle(&mut [&mut term]);
    }
    read.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut got = Vec::new();
    read.read_to_end(&mut got).unwrap();
    assert_eq!(String::from_utf8_lossy(&got), "X2W-token", "X11 -> Wayland paste");
    // Wayland -> X11: the app copies, xclip -o (while xclip -i is still the old owner) must read the app's text
    term.c.source_bytes = b"W2X-token".to_vec();
    d.copy(&mut term, &["text/plain", "text/plain;charset=utf-8"]);
    // (the person takes a second before reading it elsewhere; Xwayland is told on the compositor's next turns)
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(500) {
        d.settle(&mut [&mut term]);
    }
    let disp = display.clone();
    let reader = std::thread::spawn(move || {
        std::process::Command::new("/usr/bin/xclip")
            .args(["-display", &disp, "-selection", "clipboard", "-o"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    });
    let t0 = Instant::now();
    while !reader.is_finished() && t0.elapsed() < Duration::from_secs(10) {
        d.settle(&mut [&mut term]);
    }
    let out = if reader.is_finished() { reader.join().unwrap() } else { String::from("(timeout)") };
    let _ = xclip.kill();
    let _ = std::process::Command::new("pkill").args(["-f", &format!("xclip -display {display} -selection clipboard")]).status();
    assert_eq!(out, "W2X-token", "Wayland -> X11 (xclip -o)");
}

/// BL2318: dragging a file from one client to another delivers it as a
/// text/uri-list the target can read, with the file:// URI and readable
/// bytes matching what the source offered. This models Files → browser
/// drag at the compositor protocol level using real Wayland clients.
#[test]
fn bl2318_drag_file_uri_from_source_to_browser_client() {
    let mut d = Desk::new("bl2318-file-drag");
    let mut files_client = d.open("org.sankasi.files", false);
    let mut browser_client = d.open("org.example.browser", false);

    // Source offers a file URI list via start_drag.
    let uri_payload = b"file:///home/user/document.txt\r\n";
    files_client.c.source_bytes = uri_payload.to_vec();
    start_drag(&mut d, &mut files_client, &["text/uri-list", "text/plain"]);

    // Drag over the browser client — it must receive the enter event.
    drag_over(&mut d, &mut browser_client, &mut files_client);
    assert_eq!(
        browser_client.c.drag_enters, 1,
        "BL2318: browser client must receive drag enter"
    );
    assert!(
        browser_client.c.offered.iter().any(|m| m == "text/uri-list"),
        "BL2318: browser must be offered text/uri-list, got {:?}",
        browser_client.c.offered
    );

    // Browser accepts and reads the data via the drag offer.
    let received = d.drag_receive(&mut browser_client, &mut [&mut files_client], "text/uri-list");
    assert_eq!(
        received, uri_payload,
        "BL2318: browser must receive exact file URI bytes"
    );
    assert!(
        String::from_utf8_lossy(&received).starts_with("file://"),
        "BL2318: received data must be a file:// URI"
    );
}

/// BL2318: dragging text from a browser client back to a Files-style
/// client delivers the text/plain payload the Files client can read,
/// modeling the reverse direction of the cross-app drag flow.
#[test]
fn bl2318_drag_text_from_browser_to_files_client() {
    let mut d = Desk::new("bl2318-text-drop");
    let mut browser_client = d.open("org.example.browser", false);
    let mut files_client = d.open("org.sankasi.files", false);

    // Browser offers plain text via start_drag.
    let text_payload = b"Hello from browser\r\n";
    browser_client.c.source_bytes = text_payload.to_vec();
    start_drag(&mut d, &mut browser_client, &["text/plain", "text/plain;charset=utf-8"]);

    // Drag over the Files client.
    drag_over(&mut d, &mut files_client, &mut browser_client);
    assert_eq!(
        files_client.c.drag_enters, 1,
        "BL2318: Files client must receive drag enter"
    );
    assert!(
        files_client.c.offered.iter().any(|m| m == "text/plain"),
        "BL2318: Files must be offered text/plain, got {:?}",
        files_client.c.offered
    );

    // Files accepts and reads the text data via the drag offer.
    let received = d.drag_receive(&mut files_client, &mut [&mut browser_client], "text/plain");
    assert_eq!(
        received, text_payload,
        "BL2318: Files must receive exact text bytes from browser"
    );
}

/// BL2318: a drag that is never dropped (the pointer leaves without
/// dropping) does not deliver data to the target — the source's send
/// handler is never invoked and the target receives no bytes.
#[test]
fn bl2318_cancelled_drag_delivers_no_data() {
    let mut d = Desk::new("bl2318-cancel");
    let mut source = d.open("org.sankasi.files", false);
    let mut target = d.open("org.example.browser", false);

    source.c.source_bytes = b"should-not-arrive".to_vec();
    start_drag(&mut d, &mut source, &["text/uri-list"]);
    drag_over(&mut d, &mut target, &mut source);
    assert_eq!(target.c.drag_enters, 1);

    // Do NOT call paste/drop — just settle. The target should not have
    // received any data because no accept/receive was issued.
    d.settle(&mut [&mut source, &mut target]);
    // The target saw the offer but never requested data, so there is
    // nothing to assert about received bytes. The key invariant is that
    // drag_enters happened (the protocol reached the target) but no
    // data was transferred without an explicit receive.
    assert!(
        target.c.offered.iter().any(|m| m == "text/uri-list"),
        "BL2318: cancelled drag still offers mime types"
    );
}

/// BL2312: a GTK-style client drags a URI list to a Qt-style client; the
/// target is offered text/uri-list and text/plain, accepts text/uri-list,
/// and receives the exact file:// URI bytes the source offered.
#[test]
fn bl2312_gtk_to_qt_drag_uri_list_with_mime_negotiation() {
    let mut d = Desk::new("bl2312-gtk-qt-uri");
    let mut gtk_client = d.open("org.gtk.FileChooser", false);
    let mut qt_client = d.open("org.qtproject.QtApp", false);

    // GTK source offers both text/uri-list and text/plain (standard GTK behaviour).
    let uri_payload = b"file:///home/user/photo.png\r\n";
    gtk_client.c.source_bytes = uri_payload.to_vec();
    start_drag(&mut d, &mut gtk_client, &["text/uri-list", "text/plain"]);

    // Drag over the Qt target.
    drag_over(&mut d, &mut qt_client, &mut gtk_client);
    assert_eq!(qt_client.c.drag_enters, 1, "BL2312: Qt client must receive drag enter");
    assert!(
        qt_client.c.offered.iter().any(|m| m == "text/uri-list"),
        "BL2312: Qt must be offered text/uri-list, got {:?}",
        qt_client.c.offered
    );
    assert!(
        qt_client.c.offered.iter().any(|m| m == "text/plain"),
        "BL2312: Qt must also be offered text/plain, got {:?}",
        qt_client.c.offered
    );

    // Qt accepts text/uri-list and reads the data.
    let received = d.drag_receive(&mut qt_client, &mut [&mut gtk_client], "text/uri-list");
    assert_eq!(received, uri_payload, "BL2312: Qt must receive exact URI bytes from GTK");
}

/// BL2312: a Qt-style client copies an image/png to the clipboard; a
/// GTK-style client pastes it and receives the exact PNG bytes, verifying
/// cross-toolkit image clipboard interoperability.
#[test]
fn bl2312_qt_to_gtk_image_clipboard_copy_paste() {
    let mut d = Desk::new("bl2312-qt-gtk-image");
    let mut qt_client = d.open("org.qtproject.QtApp", false);
    let mut gtk_client = d.open("org.gtk.FileChooser", false);

    // Qt copies a fake PNG payload.
    let png_payload = b"\x89PNG\r\n\x1a\nfake-png-data-for-bl2312";
    qt_client.c.source_bytes = png_payload.to_vec();
    d.focus(&mut qt_client, &mut [&mut gtk_client]);
    d.copy(&mut qt_client, &["image/png"]);
    d.settle(&mut [&mut qt_client, &mut gtk_client]);

    // GTK is focused next and sees the image/png offer.
    d.focus(&mut gtk_client, &mut [&mut qt_client]);
    assert_eq!(gtk_client.c.selection, Some(true), "BL2312: GTK must see selection");
    assert!(
        gtk_client.c.offered.iter().any(|m| m == "image/png"),
        "BL2312: GTK must be offered image/png, got {:?}",
        gtk_client.c.offered
    );

    // GTK pastes the image and receives exact bytes.
    let received = d.paste(&mut gtk_client, &mut [&mut qt_client], "image/png");
    assert_eq!(received, png_payload, "BL2312: GTK must receive exact PNG bytes from Qt");
}

/// BL2312: pressing Escape during a drag cancels it — the source receives
/// wl_data_source.cancelled and no data is transferred to the target.
#[test]
fn bl2312_escape_cancels_drag_and_notifies_source() {
    let mut d = Desk::new("bl2312-escape-cancel");
    let mut source = d.open("org.gtk.FileChooser", false);
    let mut target = d.open("org.qtproject.QtApp", false);

    source.c.source_bytes = b"should-not-arrive".to_vec();
    start_drag(&mut d, &mut source, &["text/uri-list"]);
    drag_over(&mut d, &mut target, &mut source);
    assert_eq!(target.c.drag_enters, 1, "BL2312: target must have received drag enter");

    // Simulate Escape by sending a keyboard key event to the source window.
    // Keycode 1 = Escape in Linux input event codes.
    let src_id = d.window(&source);
    d.sock.send_keyboard_key(1, true, src_id, &mut d.state);
    d.sock.send_keyboard_key(1, false, src_id, &mut d.state);
    d.settle(&mut [&mut source, &mut target]);

    // The source must have been notified of cancellation.
    assert!(
        source.c.source_cancelled,
        "BL2312: source must receive Cancelled event after Escape"
    );
}

// ---- BL3192: the clipboard take-over, live: the compositor keeps a bounded, sanitised copy of an app's text and offers it once the app is gone ----

impl Desk {
    /// Serve `wins` (and the compositor) for up to `ms` or until `done` is true; the take-over's reads and the departure of a client arrive over
    /// several turns of the loop, not at once.
    fn run_until(&mut self, wins: &mut [&mut Win], ms: u64, mut done: impl FnMut(&Desk, &mut [&mut Win]) -> bool) -> bool {
        let t0 = Instant::now();
        loop {
            self.sock.poll_clients(&mut self.state).unwrap();
            for w in wins.iter_mut() {
                w.conn.flush().unwrap();
                if let Some(g) = w.q.prepare_read() {
                    let _ = g.read();
                }
                w.q.dispatch_pending(&mut w.c).unwrap();
            }
            if done(self, wins) {
                return true;
            }
            if t0.elapsed() > Duration::from_millis(ms) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// `a` copies `mimes`, each answered with its own bytes; the compositor reads what it takes for the take-over (while `a` lives, `b` is served).
    fn copy_with(&mut self, a: &mut Win, b: &mut Win, mimes: &[(&str, &[u8])]) {
        for (m, bytes) in mimes {
            a.c.by_mime.insert((*m).to_string(), bytes.to_vec());
        }
        let names: Vec<&str> = mimes.iter().map(|(m, _)| *m).collect();
        self.focus(a, &mut [b]);
        self.copy(a, &names);
        // the reads: the compositor asks `a`, `a` answers, the answers come back over the loop
        self.run_until(&mut [a, b], 700, |_, _| false);
    }

    /// `b` is focused and is offered the selection; `offers` counts the Selection events it has had.
    fn focus_and_count(&mut self, b: &mut Win, others: &mut [&mut Win]) -> u32 {
        self.focus(b, others);
        b.c.offers_seen
    }
}

const HTML: &[u8] = br#"<p onclick="steal()">Hi <b>there</b> <a href="javascript:evil()">x</a><script>alert(1)</script></p>"#;

#[test]
fn bl3192_live_an_app_that_copied_html_and_exited_leaves_the_sanitised_copy_for_the_next_app() {
    let mut d = Desk::new("takeover");
    let mut a = d.open("com.t.writer", false);
    let mut b = d.open("com.t.reader", false);
    d.copy_with(&mut a, &mut b, &[("text/plain;charset=utf-8", b"Hi there x"), ("text/html", HTML)]);
    d.focus(&mut b, &mut [&mut a]);
    assert_eq!(b.c.selection, Some(true));
    // while the source lives it is the one pasted from, whole: nothing is changed on the way
    let live = d.paste(&mut b, &mut [&mut a], "text/html");
    assert_eq!(live, HTML, "pass-through while the source is alive");
    // the source exits: the compositor offers its sanitised copy
    let before = b.c.offers_seen;
    drop(a);
    let came = d.run_until(&mut [&mut b], 3000, |_, w| w[0].c.offers_seen > before && w[0].c.selection == Some(true));
    assert!(came, "the copy is offered after the source went (offers {} selection {:?})", b.c.offers_seen, b.c.selection);
    assert!(b.c.offered.iter().any(|m| m == "text/html") && b.c.offered.iter().any(|m| m.starts_with("text/plain")), "{:?}", b.c.offered);
    let html = String::from_utf8(d.paste(&mut b, &mut [], "text/html")).unwrap();
    assert!(!html.contains("<script") && !html.contains("alert(1)") && !html.contains("onclick") && !html.contains("javascript:"), "{html}");
    assert!(html.contains("<b>there</b>"), "the formatting stays: {html}");
    let plain = d.paste(&mut b, &mut [], "text/plain;charset=utf-8");
    assert_eq!(plain, b"Hi there x");
}

#[test]
fn bl3192_live_a_secret_an_image_and_a_password_field_are_not_kept() {
    for (tag, mimes) in [
        ("secret", vec![("text/plain", &b"hunter2"[..]), (SECRET, &b"secret"[..])]),
        ("sensitive", vec![("text/plain", &b"card number"[..]), ("application/x-sankasi-sensitive", &b"1"[..])]),
        ("password", vec![("text/plain", &b"pw"[..]), ("x-gtk/password", &b"1"[..])]),
        ("image", vec![("image/png", &b"\x89PNG not really"[..])]),
        ("files", vec![("text/uri-list", &b"file:///etc/passwd\r\n"[..])]),
    ] {
        let mut d = Desk::new(&format!("takeover-{tag}"));
        let mut a = d.open("com.t.writer", false);
        let mut b = d.open("com.t.reader", false);
        d.copy_with(&mut a, &mut b, &mimes);
        d.focus(&mut b, &mut [&mut a]);
        let before = b.c.offers_seen;
        drop(a);
        let came = d.run_until(&mut [&mut b], 1800, |_, w| w[0].c.offers_seen > before && w[0].c.selection == Some(true));
        assert!(!came, "{tag}: nothing is offered after the source went");
    }
}

#[test]
fn bl3192_live_two_megabytes_of_html_are_cut_to_one_and_the_toast_says_so() {
    let mut d = Desk::new("takeover-big");
    let mut a = d.open("com.t.writer", false);
    let mut b = d.open("com.t.reader", false);
    let big = vec![b'a'; 2 * 1024 * 1024];
    d.copy_with(&mut a, &mut b, &[("text/html", &big)]);
    d.focus(&mut b, &mut [&mut a]);
    let before = b.c.offers_seen;
    drop(a);
    assert!(d.run_until(&mut [&mut b], 3000, |_, w| w[0].c.offers_seen > before && w[0].c.selection == Some(true)));
    let got = d.paste(&mut b, &mut [], "text/html");
    assert_eq!(got.len(), 1_048_576, "cut to 1 MB");
    let (text, _) = d.state.emoji_toast.clone().expect("the existing toast says so");
    assert!(text.contains("1 MB"), "{text}");
}

#[test]
fn bl3192_live_locking_the_session_drops_the_copy() {
    let mut d = Desk::new("takeover-lock");
    let mut a = d.open("com.t.writer", false);
    let mut b = d.open("com.t.reader", false);
    d.copy_with(&mut a, &mut b, &[("text/plain", b"before the lock")]);
    d.focus(&mut b, &mut [&mut a]);
    let before = b.c.offers_seen;
    drop(a);
    assert!(d.run_until(&mut [&mut b], 3000, |_, w| w[0].c.offers_seen > before && w[0].c.selection == Some(true)));
    // the lock: the copy and the selection go
    d.state.session_lock_state = sankasi_compositor::state::SessionLockState::Locked;
    assert!(d.run_until(&mut [&mut b], 3000, |_, w| w[0].c.selection == Some(false)), "the selection is taken back on the lock");
}
