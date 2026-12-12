//! A headless seat client for compositor tests (BL1825, reused by BL1826 and BL1827): it maps one window, takes the keyboard
//! focus the test gives it, sets the clipboard selection (text, an image, extra MIME types such as a password manager's hint)
//! and reads whatever selection it is offered. Every command is answered with a report; the client keeps dispatching its
//! Wayland events (answering the compositor's reads of its selection) between commands.
use super::server;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_keyboard, wl_registry,
    wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::text_input::zv3::client::{zwp_text_input_manager_v3, zwp_text_input_v3};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// BL1758: the client side of sankasi_composition_v1, generated from the protocol file the compositor serves.
mod composition_client {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-composition-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-composition-v1.xml");
}
use composition_client::sankasi_composition_manager_v1::SankasiCompositionManagerV1;
use composition_client::sankasi_composition_v1::SankasiCompositionV1;

pub(super) enum SeatCmd {
    /// BL1758: declare the window static (true: the server composites it, the client stops drawing) or client-composed again
    DeclareStatic(bool),
    /// set the selection: offered as `mimes`, the bytes served for any of them
    Copy { mimes: Vec<String>, bytes: Vec<u8> },
    /// read the selection offered now, in this MIME type
    Paste(String),
    /// the strings the compositor committed into this client's text field since the last call
    TakeCommitted,
    /// BL5204: read how many wl_keyboard.key events this client received,
    /// used to verify that keyboard.input() actually delivered a key
    /// through the wayland protocol after focus was set via fallback.
    TakeKeysReceived,
    Quit,
}

#[derive(Debug, PartialEq)]
pub(super) enum SeatReport {
    Mapped,
    Copied,
    /// what a paste read (None: no selection offered, or nothing arrived)
    Pasted(Option<Vec<u8>>),
    Committed(Vec<String>),
    /// BL5204: how many wl_keyboard.key events the client received.
    KeysReceived(u32),
    Declared,
}

pub(super) struct SeatClient {
    pub cmd: mpsc::Sender<SeatCmd>,
    pub report: mpsc::Receiver<SeatReport>,
    pub app_id: String,
    join: Option<std::thread::JoinHandle<()>>,
}

impl SeatClient {
    pub fn copy_text(&self, text: &str) {
        self.cmd
            .send(SeatCmd::Copy { mimes: vec!["text/plain;charset=utf-8".into(), "text/plain".into()], bytes: text.as_bytes().to_vec() })
            .unwrap();
    }
    pub fn paste_text(&self) {
        self.cmd.send(SeatCmd::Paste("text/plain;charset=utf-8".into())).unwrap();
    }
    /// BL5204: ask the client how many wl_keyboard.key events it received.
    /// Returns after a roundtrip so the count reflects all dispatched keys.
    pub fn take_keys_received(&self) -> u32 {
        self.cmd.send(SeatCmd::TakeKeysReceived).unwrap();
        match self.report.recv_timeout(Duration::from_secs(5)) {
            Ok(SeatReport::KeysReceived(n)) => n,
            other => panic!("expected KeysReceived, got {:?}", other),
        }
    }
}

impl Drop for SeatClient {
    fn drop(&mut self) {
        // not joined: the client may be inside a roundtrip that only a pumping server can answer; it ends when the server
        // (and so its connection) is dropped
        let _ = self.cmd.send(SeatCmd::Quit);
        drop(self.join.take());
    }
}

#[derive(Default)]
struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    ddm: Option<wl_data_device_manager::WlDataDeviceManager>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    kbd_serial: u32,
    /// BL5204: count of wl_keyboard.key events received, used by tests to
    /// verify that keyboard.input() actually delivered a key through the
    /// wayland protocol to this client.
    keys_received: u32,
    configured: bool,
    selection: Option<wl_data_offer::WlDataOffer>,
    payloads: HashMap<u32, Vec<u8>>,
    /// zwp_text_input_v3: the manager, whether this client has a text field (it enables one when it gets the focus), what it was sent
    ti_mgr: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    want_text_input: bool,
    text_input: Option<zwp_text_input_v3::ZwpTextInputV3>,
    committed: Vec<String>,
    comp_mgr: Option<SankasiCompositionManagerV1>,
    comp: Option<SankasiCompositionV1>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => s.seat = Some(r.bind(name, version.min(5), q, ())),
                "wl_data_device_manager" => s.ddm = Some(r.bind(name, version.min(3), q, ())),
                "zwp_text_input_manager_v3" => s.ti_mgr = Some(r.bind(name, 1, q, ())),
                "sankasi_composition_manager_v1" => s.comp_mgr = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(s: &mut Self, surface: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(s: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: wayland_client::WEnum::Value(c) } = e {
            if c.contains(wl_seat::Capability::Keyboard) && s.keyboard.is_none() {
                s.keyboard = Some(seat.get_keyboard(q, ()));
            }
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(s: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Enter { serial, .. } => {
                s.kbd_serial = serial;
                // a client with a text field enables it when its window gets the keyboard focus (the compositor sends the
                // text-input enter only to an instance that is already enabled)
                if s.want_text_input {
                    if let Some(ti) = &s.text_input {
                        ti.enable();
                        ti.commit();
                    }
                }
            }
            // BL5204: track key events so tests can verify that
            // keyboard.input() actually delivered a wl_keyboard.key
            // through the wayland protocol to this client.
            wl_keyboard::Event::Key { .. } => {
                s.keys_received += 1;
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_data_device::WlDataDevice, ()> for App {
    fn event(s: &mut Self, _: &wl_data_device::WlDataDevice, e: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_device::Event::Selection { id } = e {
            s.selection = id;
        }
    }
    event_created_child!(App, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ())
    ]);
}
impl Dispatch<wl_data_source::WlDataSource, ()> for App {
    fn event(s: &mut Self, src: &wl_data_source::WlDataSource, e: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_source::Event::Send { fd, .. } = e {
            if let Some(bytes) = s.payloads.get(&src.id().protocol_id()) {
                let _ = std::fs::File::from(fd).write_all(bytes);
            }
        }
    }
}
impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for App {
    fn event(s: &mut Self, ti: &zwp_text_input_v3::ZwpTextInputV3, e: zwp_text_input_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            // the focus came to this window: a client with a text field enables it
            zwp_text_input_v3::Event::Enter { .. } if s.want_text_input => {
                ti.enable();
                ti.commit();
            }
            zwp_text_input_v3::Event::CommitString { text: Some(text) } => s.committed.push(text),
            _ => {}
        }
    }
}
delegate_noop!(App: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);
delegate_noop!(App: ignore SankasiCompositionManagerV1);
delegate_noop!(App: ignore SankasiCompositionV1);
delegate_noop!(App: ignore wl_compositor::WlCompositor);
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_shm_pool::WlShmPool);
delegate_noop!(App: ignore wl_surface::WlSurface);
delegate_noop!(App: ignore wl_buffer::WlBuffer);
delegate_noop!(App: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(App: ignore wl_data_device_manager::WlDataDeviceManager);
delegate_noop!(App: ignore wl_data_offer::WlDataOffer);

/// Start a seat client with `app_id`. It reports `Mapped` once its window is up.
pub(super) fn spawn_seat_client(server: &mut server::WaylandDisplay, app_id: &str) -> SeatClient {
    spawn_seat_client_with(server, app_id, false)
}

/// As [`spawn_seat_client`]; with `text_input` the client has a text field (zwp_text_input_v3) that it enables when it gets the
/// focus, and reports what the compositor commits into it.
pub(super) fn spawn_seat_client_with(server: &mut server::WaylandDisplay, app_id: &str, text_input: bool) -> SeatClient {
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, false, false).unwrap();
    let (rep_tx, rep_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel::<SeatCmd>();
    let id = app_id.to_string();
    let join = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut queue = conn.new_event_queue::<App>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = App::default();
        s.want_text_input = text_input;
        queue.roundtrip(&mut s).unwrap();
        queue.roundtrip(&mut s).unwrap();
        if text_input {
            s.text_input = s.ti_mgr.as_ref().map(|m| m.get_text_input(s.seat.as_ref().unwrap(), &qh, ()));
        }
        let surface = s.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xdg = s.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_app_id(id);
        surface.commit();
        while !s.configured {
            queue.roundtrip(&mut s).unwrap();
        }
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&[90u8, 120, 200, 255].repeat(128 * 96)).unwrap();
        let pool = s.shm.as_ref().unwrap().create_pool(file.as_fd(), 128 * 96 * 4, &qh, ());
        let buffer = pool.create_buffer(0, 128, 96, 128 * 4, wl_shm::Format::Argb8888, &qh, ());
        let device = s.ddm.as_ref().expect("data device manager").get_data_device(s.seat.as_ref().unwrap(), &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 128, 96);
        surface.commit();
        queue.roundtrip(&mut s).unwrap();
        rep_tx.send(SeatReport::Mapped).unwrap();
        loop {
            match cmd_rx.recv_timeout(Duration::from_millis(5)) {
                Ok(SeatCmd::Copy { mimes, bytes }) => {
                    let src = s.ddm.as_ref().unwrap().create_data_source(&qh, ());
                    for m in &mimes {
                        src.offer(m.clone());
                    }
                    s.payloads.insert(src.id().protocol_id(), bytes);
                    device.set_selection(Some(&src), s.kbd_serial);
                    let _ = queue.roundtrip(&mut s);
                    rep_tx.send(SeatReport::Copied).unwrap();
                }
                Ok(SeatCmd::Paste(mime)) => {
                    let _ = queue.roundtrip(&mut s);
                    let got = s.selection.clone().and_then(|offer| {
                        let (rd, wr) = UnixStream::pair().ok()?;
                        offer.receive(mime, wr.as_fd());
                        drop(wr);
                        let _ = conn.flush();
                        let _ = rd.set_read_timeout(Some(Duration::from_millis(200)));
                        let t0 = Instant::now();
                        let mut out = Vec::new();
                        let mut rd = rd;
                        // keep answering the compositor while the data arrives
                        while t0.elapsed() < Duration::from_secs(4) {
                            let mut buf = [0u8; 4096];
                            match rd.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => out.extend_from_slice(&buf[..n]),
                                Err(_) => {
                                    let _ = queue.roundtrip(&mut s);
                                }
                            }
                        }
                        Some(out).filter(|o| !o.is_empty())
                    });
                    rep_tx.send(SeatReport::Pasted(got)).unwrap();
                }
                Ok(SeatCmd::DeclareStatic(on)) => {
                    if s.comp.is_none() {
                        s.comp = s.comp_mgr.as_ref().map(|m| m.get_composition(&surface, &qh, ()));
                    }
                    if let Some(c) = &s.comp {
                        c.set_mode(if on { composition_client::sankasi_composition_v1::Mode::Server } else { composition_client::sankasi_composition_v1::Mode::Client });
                    }
                    let _ = queue.roundtrip(&mut s);
                    rep_tx.send(SeatReport::Declared).unwrap();
                }
                Ok(SeatCmd::TakeCommitted) => {
                    let _ = queue.roundtrip(&mut s);
                    rep_tx.send(SeatReport::Committed(std::mem::take(&mut s.committed))).unwrap();
                }
                // BL5204: report how many wl_keyboard.key events arrived,
                // so tests can verify actual key delivery through the
                // wayland protocol after focus was set via fallback.
                Ok(SeatCmd::TakeKeysReceived) => {
                    let _ = queue.roundtrip(&mut s);
                    rep_tx.send(SeatReport::KeysReceived(s.keys_received)).unwrap();
                }
                Ok(SeatCmd::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if queue.roundtrip(&mut s).is_err() {
                        return;
                    }
                }
            }
        }
    });
    SeatClient { cmd: cmd_tx, report: rep_rx, app_id: app_id.to_string(), join: Some(join) }
}

/// Dispatch the server for `ms` milliseconds (the clients answer in their own threads).
pub(super) fn pump_for(server: &mut server::WaylandDisplay, state: &mut crate::state::CompositorState, ms: u64) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Dispatch until `report` yields a value.
pub(super) fn pump_report(server: &mut server::WaylandDisplay, state: &mut crate::state::CompositorState, c: &SeatClient) -> SeatReport {
    let t0 = Instant::now();
    loop {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        if let Ok(r) = c.report.try_recv() {
            return r;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "{}: no report", c.app_id);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Map the client's window where the tests look and give it the keyboard focus; the server is pumped so the seat follows.
pub(super) fn focus(server: &mut server::WaylandDisplay, state: &mut crate::state::CompositorState, c: &SeatClient) {
    let id = state.windows.values().find(|w| w.app_id == c.app_id).expect("the client mapped").id;
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = crate::state::Rect { x: 40, y: 40, width: 128, height: 96 };
    w.chrome = false;
    w.ssd_radius = 0;
    w.maximized = false;
    state.motion.active.clear();
    crate::windows::set_focus(state, Some(id));
    pump_for(server, state, 30);
    // the seat's keyboard focus follows the window (as a click on it would): only the focused client may set the selection
    let surface = server.state.window_surfaces.get(&id).cloned();
    if let Some(keyboard) = server.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
        let serial = server.state.pointer_serial;
        keyboard.set_focus(&mut server.state, surface, serial);
    }
    pump_for(server, state, 60);
}
