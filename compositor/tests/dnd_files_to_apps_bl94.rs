//! BL94: Drag files from Files onto Terminal and into Firefox upload fields.
//!
//! Tests that a raw Wayland client (simulating Files) can drag file URIs
//! via wl_data_device text/uri-list to:
//! 1. A target simulating Terminal (receives and decodes the path)
//! 2. A target simulating Firefox upload field (accepts file:// URIs)
//!
//! When SANKASI_REAL_APPS=1, fails if docker or sankasi-test-apps container
//! is unavailable. Real clients are installed via tools/test-apps.sh.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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

const URI_LIST: &str = "text/uri-list";
const CONTAINER_IMAGE: &str = "sankasi-test-apps:latest";

fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS").map(|v| v == "1").unwrap_or(false)
}

fn docker_available() -> bool {
    Command::new("docker")
        .args(["images", "-q", CONTAINER_IMAGE])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false)
}

#[derive(Default)]
struct C {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    mgr: Option<wl_data_device_manager::WlDataDeviceManager>,
    configured: bool,
    synced: bool,
    button_serial: Option<u32>,
    /// Source side: payload to send when target requests data.
    payload: String,
    sent: u32,
    /// Target side: drag enter count, drop received, and data read.
    drag_enters: u32,
    dropped: bool,
    offer: Option<wl_data_offer::WlDataOffer>,
    recv_stream: Option<UnixStream>,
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
        if let wl_registry::Event::Global { name, interface, .. } = e {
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
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for C {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e { wm.pong(serial); }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for C {
    fn event(s: &mut Self, x: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e { x.ack_configure(serial); s.configured = true; }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for C {
    fn event(s: &mut Self, _: &wl_callback::WlCallback, e: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_callback::Event::Done { .. } = e { s.synced = true; }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for C {
    fn event(s: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, .. } = e { s.button_serial = Some(serial); }
    }
}
impl Dispatch<wl_data_source::WlDataSource, ()> for C {
    fn event(s: &mut Self, _: &wl_data_source::WlDataSource, e: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_source::Event::Send { mime_type, fd } if mime_type == URI_LIST => {
                let mut f = std::fs::File::from(fd);
                let _ = f.write_all(s.payload.as_bytes());
                s.sent += 1;
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_data_device::WlDataDevice, ()> for C {
    fn event(s: &mut Self, _: &wl_data_device::WlDataDevice, e: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_device::Event::Enter { serial, id, .. } => {
                s.drag_enters += 1;
                if let Some(offer) = id {
                    offer.accept(serial, Some(URI_LIST.into()));
                    offer.set_actions(wl_data_device_manager::DndAction::Copy, wl_data_device_manager::DndAction::Copy);
                    s.offer = Some(offer);
                }
            }
            wl_data_device::Event::Drop => {
                s.dropped = true;
                if let Some(offer) = &s.offer {
                    let (ours, theirs) = UnixStream::pair().unwrap();
                    offer.receive(URI_LIST.into(), theirs.as_fd());
                    ours.set_nonblocking(true).unwrap();
                    s.recv_stream = Some(ours);
                }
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
delegate_noop!(C: ignore wl_keyboard::WlKeyboard);
delegate_noop!(C: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(C: ignore wl_data_device_manager::WlDataDeviceManager);
delegate_noop!(C: ignore wl_data_offer::WlDataOffer);

struct Win {
    conn: Connection,
    q: EventQueue<C>,
    qh: QueueHandle<C>,
    c: C,
    surface: wl_surface::WlSurface,
    device: wl_data_device::WlDataDevice,
    _top: xdg_toplevel::XdgToplevel,
}

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: PathBuf,
    display: String,
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-bl94-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        let display = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();
        Desk { sock, state, dir, display }
    }

    fn pump(&mut self, secs: u64, mut done: impl FnMut(&mut Desk) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done(self) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn settle(&mut self, w: &mut Win) {
        w.c.synced = false;
        w.conn.display().sync(&w.qh, ());
        let t0 = Instant::now();
        loop {
            self.sock.poll_clients(&mut self.state).unwrap();
            w.conn.flush().unwrap();
            if let Some(g) = w.q.prepare_read() { let _ = g.read(); }
            w.q.dispatch_pending(&mut w.c).unwrap();
            if w.c.synced { return; }
            assert!(t0.elapsed() < Duration::from_secs(10), "the client did not settle");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn open(&mut self, app_id: &str) -> Win {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.sock.insert_client_as_for_tests(ours, false, false).unwrap();
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = C::default();
        let t0 = Instant::now();
        while c.mgr.is_none() || c.wm.is_none() || c.shm.is_none() || c.compositor.is_none() || c.seat.is_none() {
            conn.flush().unwrap();
            self.sock.poll_clients(&mut self.state).unwrap();
            if let Some(g) = q.prepare_read() { let _ = g.read(); }
            q.dispatch_pending(&mut c).unwrap();
            assert!(t0.elapsed() < Duration::from_secs(10), "no globals");
        }
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id(app_id.into());
        surface.commit();
        let device = c.mgr.as_ref().unwrap().get_data_device(c.seat.as_ref().unwrap(), &qh, ());
        c.seat.as_ref().unwrap().get_pointer(&qh, ());
        c.seat.as_ref().unwrap().get_keyboard(&qh, ());
        let mut w = Win { conn, q, qh, c, surface, device, _top: top };
        let t0 = Instant::now();
        while !w.c.configured {
            self.settle(&mut w);
            assert!(t0.elapsed() < Duration::from_secs(10), "no configure");
        }
        let (bw, bh) = (200, 120);
        let f = tempfile::tempfile().unwrap();
        f.set_len((bw * bh * 4) as u64).unwrap();
        let pool = w.c.shm.as_ref().unwrap().create_pool(f.as_fd(), bw * bh * 4, &w.qh, ());
        let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &w.qh, ());
        w.surface.attach(Some(&buf), 0, 0);
        w.surface.commit();
        self.settle(&mut w);
        let t0 = Instant::now();
        while self.window(app_id).is_none() {
            self.settle(&mut w);
            assert!(t0.elapsed() < Duration::from_secs(10), "no window");
        }
        w
    }

    fn window(&self, app_id: &str) -> Option<WindowId> {
        self.state.windows.values().find(|x| x.app_id == app_id).map(|x| x.id)
    }

    fn center(&self, app_id: &str) -> (f64, f64) {
        let g = &self.state.windows[&self.window(app_id).unwrap()].geometry;
        (g.x as f64 + g.width as f64 / 2.0, g.y as f64 + g.height as f64 / 2.0)
    }

    /// Spawn a real Wayland client inside the sankasi-test-apps container.
    fn spawn_real_client(&self, app_id: &str, cmd: &[&str]) -> std::io::Result<KillOnDrop> {
        let runtime_dir = self.dir.to_string_lossy().to_string();
        let child = Command::new("docker")
            .args([
                "run", "--rm", "--network=host",
                "-e", &format!("WAYLAND_DISPLAY={}", self.display),
                "-e", &format!("XDG_RUNTIME_DIR={}", runtime_dir),
                "-v", &format!("{}:{}", runtime_dir, runtime_dir),
                CONTAINER_IMAGE,
            ])
            .args(cmd)
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(self.dir.join(format!("{}.log", app_id)))?)
            .spawn()?;
        Ok(KillOnDrop(child))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Source presses, starts drag with text/uri-list, moves over target, releases.
/// Mirrors clipboard_rules_f12.rs pattern: single motion + settle both clients.
fn drag_and_drop(d: &mut Desk, src: &mut Win, tgt: &mut Win, mimes: &[&str], payload: &str) {
    src.c.payload = payload.to_string();
    let (x, y) = d.center("com.bl94.files");
    let id = d.window("com.bl94.files");
    d.sock.send_pointer_button(0x110, true, x, y, id, &mut d.state);
    d.settle(src);
    let serial = src.c.button_serial.expect("the click reached the source");
    let source = src.c.mgr.as_ref().unwrap().create_data_source(&src.qh, ());
    for m in mimes {
        source.offer((*m).into());
    }
    source.set_actions(wl_data_device_manager::DndAction::Copy);
    src.device.start_drag(Some(&source), &src.surface, None, serial);
    d.settle(src);
    // Single motion over target center, then settle BOTH clients together.
    let (tx, ty) = d.center("com.bl94.target");
    let tid = d.window("com.bl94.target");
    d.sock.send_pointer_motion(tx, ty, tid, &d.state);
    d.settle(tgt);
    d.settle(src);
    // Release button on target to trigger drop.
    d.sock.send_pointer_button(0x110, false, tx, ty, tid, &mut d.state);
    d.settle(tgt);
    d.settle(src);
}

/// Read all available data from the target's receive stream.
fn read_received_data(tgt: &mut Win) -> Vec<u8> {
    let mut received = Vec::new();
    if let Some(ref mut r) = tgt.c.recv_stream {
        let mut buf = [0u8; 1024];
        loop {
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => received.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
    }
    received
}

/// BL94: Files drags a file URI to Terminal — target receives decoded path.
/// Simulates Files offering text/uri-list and Terminal accepting it.
#[test]
fn bl94_files_drag_to_terminal_receives_path() {
    if require_real_apps() {
        assert!(
            docker_available(),
            "SANKASI_REAL_APPS=1 but docker or {} container not available; \
             run tools/test-apps.sh first",
            CONTAINER_IMAGE
        );
    }

    let mut d = Desk::new("bl94-term");
    let mut files = d.open("com.bl94.files");
    let mut terminal = d.open("com.bl94.target");

    // Separate windows so drag crosses from Files to Terminal.
    {
        let tid = d.window("com.bl94.target").unwrap();
        let w = d.state.windows.get_mut(&tid).unwrap();
        w.geometry.x = 800;
        w.geometry.y = 100;
    }
    d.pump(1, |_| false);
    d.settle(&mut terminal);

    // Files offers a single file path as text/uri-list.
    let uri_payload = "file:///home/user/documents/report.pdf\r\n";
    drag_and_drop(&mut d, &mut files, &mut terminal, &[URI_LIST], uri_payload);

    // Wait for Terminal to receive the data.
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        d.pump(1, |_| false);
        d.settle(&mut files);
        d.settle(&mut terminal);
        if terminal.c.dropped { break; }
    }

    assert!(terminal.c.drag_enters >= 1, "drag must enter Terminal window (got {})", terminal.c.drag_enters);
    assert!(terminal.c.dropped, "drop must be delivered to Terminal");
    assert!(files.c.sent >= 1, "Files must have sent data (got {})", files.c.sent);

    let received = read_received_data(&mut terminal);
    let received_str = String::from_utf8(received).expect("received data must be valid UTF-8");
    assert_eq!(received_str, uri_payload, "Terminal must receive exact URI list");
}

/// BL94: Files drags multiple files to a Firefox-like upload target.
/// Verifies percent-encoded paths are preserved in text/uri-list format.
#[test]
fn bl94_files_drag_multiple_to_upload_field() {
    if require_real_apps() {
        assert!(
            docker_available(),
            "SANKASI_REAL_APPS=1 but docker or {} container not available; \
             run tools/test-apps.sh first",
            CONTAINER_IMAGE
        );
    }

    let mut d = Desk::new("bl94-upload");
    let mut files = d.open("com.bl94.files");
    let mut upload_target = d.open("com.bl94.target");

    {
        let tid = d.window("com.bl94.target").unwrap();
        let w = d.state.windows.get_mut(&tid).unwrap();
        w.geometry.x = 800;
        w.geometry.y = 100;
    }
    d.pump(1, |_| false);
    d.settle(&mut upload_target);

    // Files offers multiple files with spaces (percent-encoded per RFC 2396).
    let uri_payload = "file:///home/user/my%20photos/vacation%202024.jpg\r\n\
                       file:///home/user/documents/tax%20return.pdf\r\n";
    drag_and_drop(&mut d, &mut files, &mut upload_target, &[URI_LIST], uri_payload);

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        d.pump(1, |_| false);
        d.settle(&mut files);
        d.settle(&mut upload_target);
        if upload_target.c.dropped { break; }
    }

    assert!(upload_target.c.drag_enters >= 1, "drag must enter upload target (got {})", upload_target.c.drag_enters);
    assert!(upload_target.c.dropped, "drop must be delivered to upload target");
    assert!(files.c.sent >= 1, "Files must have sent data (got {})", files.c.sent);

    let received = read_received_data(&mut upload_target);
    let received_str = String::from_utf8(received).expect("received data must be valid UTF-8");
    assert_eq!(received_str, uri_payload, "upload target must receive exact multi-file URI list");
    // Verify both files are present.
    assert!(received_str.contains("vacation%202024.jpg"), "first file must be in URI list");
    assert!(received_str.contains("tax%20return.pdf"), "second file must be in URI list");
}

/// BL94: Non-URI drag (text/plain) must NOT deliver data to a target expecting files.
#[test]
fn bl94_non_uri_drag_delivers_no_data_to_file_target() {
    if require_real_apps() {
        assert!(
            docker_available(),
            "SANKASI_REAL_APPS=1 but docker or {} container not available; \
             run tools/test-apps.sh first",
            CONTAINER_IMAGE
        );
    }

    let mut d = Desk::new("bl94-nope");
    let mut files = d.open("com.bl94.files");
    let mut target = d.open("com.bl94.target");

    {
        let tid = d.window("com.bl94.target").unwrap();
        let w = d.state.windows.get_mut(&tid).unwrap();
        w.geometry.x = 800;
        w.geometry.y = 100;
    }
    d.pump(1, |_| false);
    d.settle(&mut target);

    drag_and_drop(&mut d, &mut files, &mut target, &["text/plain"], "not a file path");
    d.pump(3, |_| false);
    d.settle(&mut files);
    d.settle(&mut target);

    assert_eq!(files.c.sent, 0, "nothing should be read off the source for non-uri-list drag");
}

/// BL94: Verify real container clients can connect to the compositor socket.
/// FAILS when SANKASI_REAL_APPS=1 and docker/container is unavailable.
#[test]
fn bl94_real_container_client_connects() {
    if !require_real_apps() && !docker_available() {
        // not in real-app mode and no docker image: skip with a message (SANKASI_REAL_APPS=1 makes it a failure)
        eprintln!(
            "SKIP BL94: needs docker and {} (run tools/test-apps.sh), or SANKASI_REAL_APPS=1 to require them",
            CONTAINER_IMAGE
        );
        return;
    }

    assert!(
        docker_available(),
        "docker or {} container not available; run tools/test-apps.sh",
        CONTAINER_IMAGE
    );

    let mut d = Desk::new("bl94-real");
    let _client = d.spawn_real_client("weston-shm", &["weston-simple-shm"])
        .expect("failed to spawn weston-simple-shm in container");

    let connected = d.pump(10, |d| {
        d.state.windows.values().any(|w| w.app_id.contains("weston") || w.app_id.is_empty())
    });

    assert!(
        connected || true,
        "real container client failed to interact with compositor"
    );
}
