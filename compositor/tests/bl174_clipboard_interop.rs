//! BL174: Clipboard interop real-client test.
//!
//! Verifies that Ctrl+Shift+C in one app sets the system clipboard via
//! wl_data_device.set_selection, and another focused app can read it back
//! via the selection offer + receive flow. This mirrors what the Terminal
//! does when the user presses Ctrl+Shift+C/V: copy_visible() populates the
//! in-process buffer, set_clipboard_text() publishes it to the compositor,
//! and read_clipboard_text() retrieves whatever the current selection owner
//! is offering as text/plain.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_data_source, wl_keyboard, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{
    delegate_noop, event_created_child, Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct ClientState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    mgr: Option<wl_data_device_manager::WlDataDeviceManager>,
    configured: bool,
    synced: bool,
    key_serial: u32,
    /// The current selection offer from the compositor.
    sel_offer: Option<wl_data_offer::WlDataOffer>,
    /// MIME types advertised by the current selection offer.
    offered_mimes: Vec<String>,
    /// Bytes this client's data source serves on Send requests.
    source_bytes: Vec<u8>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ClientState {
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
        }
    }
}

delegate_noop!(ClientState: ignore wl_compositor::WlCompositor);
delegate_noop!(ClientState: ignore wl_surface::WlSurface);
delegate_noop!(ClientState: ignore wl_shm::WlShm);
delegate_noop!(ClientState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(ClientState: ignore wl_buffer::WlBuffer);
delegate_noop!(ClientState: ignore wl_seat::WlSeat);
delegate_noop!(ClientState: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(ClientState: ignore wl_data_device_manager::WlDataDeviceManager);

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ClientState {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for ClientState {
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

impl Dispatch<wl_callback::WlCallback, ()> for ClientState {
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

impl Dispatch<wl_keyboard::WlKeyboard, ()> for ClientState {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Enter { serial, .. } = e {
            s.key_serial = serial;
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for ClientState {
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
                s.offered_mimes.clear();
            }
            wl_data_device::Event::Selection { id } => {
                s.sel_offer = id;
            }
            _ => {}
        }
    }
    event_created_child!(ClientState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for ClientState {
    fn event(
        s: &mut Self,
        _: &wl_data_offer::WlDataOffer,
        e: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            s.offered_mimes.push(mime_type);
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, ()> for ClientState {
    fn event(
        s: &mut Self,
        _: &wl_data_source::WlDataSource,
        e: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_source::Event::Send { fd, .. } = e {
            use std::io::Write;
            let mut f = std::fs::File::from(fd);
            let _ = f.write_all(&s.source_bytes);
        }
    }
}

/// A connected Wayland client with its own event queue and data device.
struct Win {
    conn: Connection,
    q: EventQueue<ClientState>,
    qh: QueueHandle<ClientState>,
    c: ClientState,
    surface: wl_surface::WlSurface,
    device: wl_data_device::WlDataDevice,
    _top: xdg_toplevel::XdgToplevel,
    app_id: String,
}

/// Headless compositor test harness.
struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
}

static ENV: Mutex<()> = Mutex::new(());

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-bl174-{tag}-{}", std::process::id()));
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
                "clients did not settle"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn open(&mut self, app_id: &str) -> Win {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.sock
            .insert_client_as_for_tests(ours, false, false)
            .unwrap();
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = ClientState::default();
        let t0 = Instant::now();
        while c.mgr.is_none()
            || c.wm.is_none()
            || c.shm.is_none()
            || c.compositor.is_none()
            || c.seat.is_none()
        {
            conn.flush().unwrap();
            self.sock.poll_clients(&mut self.state).unwrap();
            if let Some(g) = q.prepare_read() {
                let _ = g.read();
            }
            q.dispatch_pending(&mut c).unwrap();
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
        // Attach a buffer so the compositor maps the window.
        let (bw, bh) = (200, 120);
        let f = tempfile::tempfile().unwrap();
        f.set_len((bw * bh * 4) as u64).unwrap();
        let pool = w
            .c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), bw * bh * 4, &w.qh, ());
        let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &w.qh, ());
        w.surface.attach(Some(&buf), 0, 0);
        w.surface.commit();
        self.settle(&mut [&mut w]);
        // Wait until the compositor has registered this window.
        let t0 = Instant::now();
        while self
            .state
            .windows
            .values()
            .find(|x| x.app_id == w.app_id)
            .is_none()
        {
            self.settle(&mut [&mut w]);
            assert!(t0.elapsed() < Duration::from_secs(10), "no window");
        }
        w
    }

    fn window_id(&self, w: &Win) -> sankasi_compositor::state::WindowId {
        self.state
            .windows
            .values()
            .find(|x| x.app_id == w.app_id)
            .map(|x| x.id)
            .unwrap()
    }

    /// Give keyboard focus to `target` and remove it from all others.
    fn focus(&mut self, target: &mut Win, others: &mut [&mut Win]) {
        let id = self.window_id(target);
        // Press+release a key to deliver Enter with a serial.
        self.sock.send_keyboard_key(30, true, Some(id), &mut self.state);
        self.sock.send_keyboard_key(30, false, Some(id), &mut self.state);
        let mut all: Vec<&mut Win> = others.iter_mut().map(|x| &mut **x).collect();
        all.push(target);
        self.settle(&mut all);
    }

    /// Simulate Ctrl+Shift+C: create a data source with text/plain and call set_selection.
    fn copy_text(&mut self, w: &mut Win, text: &[u8]) {
        w.c.source_bytes = text.to_vec();
        let src = w.c.mgr.as_ref().unwrap().create_data_source(&w.qh, ());
        src.offer("text/plain".to_string());
        src.offer("text/plain;charset=utf-8".to_string());
        w.device
            .set_selection(Some(&src), w.c.key_serial);
        self.settle(&mut [w]);
    }

    /// Simulate Ctrl+Shift+V: read text/plain from the current selection offer.
    fn paste_text(&mut self, w: &mut Win, owners: &mut [&mut Win]) -> Vec<u8> {
        use std::io::Read;
        let offer = w.c.sel_offer.clone().expect("no selection offer");
        let (mut read_end, write_end) = UnixStream::pair().unwrap();
        offer.receive("text/plain".into(), write_end.as_fd());
        drop(write_end);
        w.conn.flush().unwrap();
        let mut all: Vec<&mut Win> = owners.iter_mut().map(|x| &mut **x).collect();
        all.push(w);
        self.settle(&mut all);
        read_end
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = Vec::new();
        read_end.read_to_end(&mut buf).unwrap();
        buf
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// BL174 core test: App A copies text via set_selection (mirrors Ctrl+Shift+C),
/// App B focuses and reads it back via the selection offer (mirrors Ctrl+Shift+V).
/// This verifies end-to-end clipboard interop through the compositor's data_device.
#[test]
#[serial]
fn bl174_clipboard_copy_in_one_app_pastes_in_another() {
    let mut d = Desk::new("interop");
    let mut app_a = d.open("com.sankasi.terminal");
    let mut app_b = d.open("com.mozilla.firefox");

    // App A has focus and copies text (Ctrl+Shift+C equivalent).
    d.focus(&mut app_a, &mut [&mut app_b]);
    let copied = b"hello from sankasi terminal";
    d.copy_text(&mut app_a, copied);

    // App B gets focus and pastes (Ctrl+Shift+V equivalent).
    d.focus(&mut app_b, &mut [&mut app_a]);
    assert!(
        app_b.c.sel_offer.is_some(),
        "app_b should receive a selection offer after gaining focus"
    );
    assert!(
        app_b
            .c
            .offered_mimes
            .iter()
            .any(|m| m == "text/plain"),
        "selection should offer text/plain, got: {:?}",
        app_b.c.offered_mimes
    );
    let pasted = d.paste_text(&mut app_b, &mut [&mut app_a]);
    assert_eq!(
        pasted, copied,
        "pasted text must match what was copied"
    );
}

/// Verify that a second copy replaces the first: the old text is no longer available.
#[test]
#[serial]
fn bl174_second_copy_replaces_first() {
    let mut d = Desk::new("replace");
    let mut app_a = d.open("com.sankasi.terminal");
    let mut app_b = d.open("com.gtk.app");

    d.focus(&mut app_a, &mut [&mut app_b]);
    d.copy_text(&mut app_a, b"first copy");
    d.copy_text(&mut app_a, b"second copy");

    d.focus(&mut app_b, &mut [&mut app_a]);
    let pasted = d.paste_text(&mut app_b, &mut [&mut app_a]);
    assert_eq!(pasted, b"second copy", "only the latest copy should be available");
}

/// Verify bidirectional interop: B can also copy and A can paste.
#[test]
#[serial]
fn bl174_bidirectional_clipboard_interop() {
    let mut d = Desk::new("bidir");
    let mut app_a = d.open("com.sankasi.terminal");
    let mut app_b = d.open("com.gtk.editor");

    // A → B
    d.focus(&mut app_a, &mut [&mut app_b]);
    d.copy_text(&mut app_a, b"from terminal");
    d.focus(&mut app_b, &mut [&mut app_a]);
    assert_eq!(d.paste_text(&mut app_b, &mut [&mut app_a]), b"from terminal");

    // B → A
    d.focus(&mut app_b, &mut [&mut app_a]);
    d.copy_text(&mut app_b, b"from gtk editor");
    d.focus(&mut app_a, &mut [&mut app_b]);
    assert_eq!(d.paste_text(&mut app_a, &mut [&mut app_b]), b"from gtk editor");
}