//! DG9, the Wayland receiving side: files dragged from another client onto an app of the engine. A real Wayland client is
//! the drag source (a `wl_data_source` offering `text/uri-list`), the compositor is the real one on its real socket, and the
//! target is the real `sankasi-ui wl` process (`engine/src/wl.rs` `DataDeviceHandler`) running a package whose drop target
//! quits the app only when the paths arrive as the source sent them (decoded, in order). Needs cargo (it builds the
//! Wayland `sankasi-ui`, in engine/target/wl, as `dp7_top_bar_installed` does).
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::Write;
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

const LIST: &str = "text/uri-list";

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
    /// what a `send` on the source writes
    payload: String,
    sent: u32,
    /// the receiving side: the offer the drag brought, how often it entered, and the read end of the list it was asked for
    offer: Option<wl_data_offer::WlDataOffer>,
    entered: u32,
    dropped: bool,
    recv: Option<UnixStream>,
    /// the clipboard offer the client was last given
    selection: Option<wl_data_offer::WlDataOffer>,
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
            wl_data_source::Event::Send { mime_type, fd } if mime_type == LIST => {
                let mut f = std::fs::File::from(fd);
                let _ = f.write_all(s.payload.as_bytes());
                s.sent += 1;
            }
            _ => {}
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
            wl_data_device::Event::Enter { serial, id, .. } => {
                s.entered += 1;
                if let Some(offer) = id {
                    offer.accept(serial, Some(LIST.into()));
                    offer.set_actions(
                        wl_data_device_manager::DndAction::Copy,
                        wl_data_device_manager::DndAction::Copy,
                    );
                    s.offer = Some(offer);
                }
            }
            wl_data_device::Event::Selection { id } => s.selection = id,
            wl_data_device::Event::Drop => {
                s.dropped = true;
                if let Some(offer) = &s.offer {
                    let (ours, theirs) = UnixStream::pair().unwrap();
                    offer.receive(LIST.into(), theirs.as_fd());
                    ours.set_nonblocking(true).unwrap();
                    s.recv = Some(ours);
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

static ENV: Mutex<()> = Mutex::new(());

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: PathBuf,
    display: String,
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-dg9-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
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
        let display = sock
            .socket_path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        Desk {
            sock,
            state,
            dir,
            display,
        }
    }

    /// The compositor's loop for `secs` or until `done`.
    fn pump(&mut self, secs: u64, mut done: impl FnMut(&mut Desk) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock
                .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done(self) {
                return true;
            }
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
            if let Some(g) = w.q.prepare_read() {
                let _ = g.read();
            }
            w.q.dispatch_pending(&mut w.c).unwrap();
            if w.c.synced {
                return;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "the client did not settle"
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
        let mut c = C::default();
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
        c.seat.as_ref().unwrap().get_pointer(&qh, ());
        c.seat.as_ref().unwrap().get_keyboard(&qh, ());
        let mut w = Win {
            conn,
            q,
            qh,
            c,
            surface,
            device,
            _top: top,
        };
        let t0 = Instant::now();
        while !w.c.configured {
            self.settle(&mut w);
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
        self.settle(&mut w);
        let t0 = Instant::now();
        while self.window(app_id).is_none() {
            self.settle(&mut w);
            assert!(t0.elapsed() < Duration::from_secs(10), "no window");
        }
        w
    }

    fn window(&self, app_id: &str) -> Option<WindowId> {
        self.state
            .windows
            .values()
            .find(|x| x.app_id == app_id)
            .map(|x| x.id)
    }

    fn center(&self, app_id: &str) -> (f64, f64) {
        let g = &self.state.windows[&self.window(app_id).unwrap()].geometry;
        (
            g.x as f64 + g.width as f64 / 2.0,
            g.y as f64 + g.height as f64 / 2.0,
        )
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// The engine (`sankasi-ui`) lives in the monorepo, not in this split repository: its tests skip, with a message, where
/// `engine/Cargo.toml` is absent (they used to fail with a misleading "run cargo: NotFound").
fn engine_missing() -> bool {
    if repo().join("engine").join("Cargo.toml").exists() {
        return false;
    }
    eprintln!("SKIP: engine/Cargo.toml is not in this repository (the engine is built from the monorepo)");
    true
}

/// The Wayland engine the deb ships (`--features wayland`), in its own target folder.
fn wayland_engine() -> PathBuf {
    let dir = repo().join("engine");
    let st = Command::new(env!("CARGO"))
        .args([
            "build",
            "-j",
            "8",
            "--quiet",
            "--features",
            "wayland",
            "--bin",
            "sankasi-ui",
        ])
        .args(["--target-dir", "target/wl"])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .expect("run cargo");
    assert!(st.success(), "cargo build sankasi-ui --features wayland");
    dir.join("target")
        .join("wl")
        .join("debug")
        .join("sankasi-ui")
}

/// A package with one drop target filling its window. `then` runs when the files arrive as `expect` (joined by commas).
fn package(dir: &std::path::Path, expect: &str) -> PathBuf {
    let app = dir.join("com.t.dropper");
    std::fs::create_dir_all(app.join("ui")).unwrap();
    std::fs::write(
        app.join("manifest.json"),
        r#"{"id":"com.t.dropper","format":3,"kind":"app","name":"Dropper","icon":"info","version":"1.0.0","description":"DG9 test","publisher":"Sankasi OS","chrome":false,"entry_points":{"pc":"ui/app.json"},"permissions":[]}"#,
    )
    .unwrap();
    let ui = serde_json::json!({
        "state": {"seen": ""},
        "root": {"type": "stack", "dir": "v", "grow": true, "pad": true, "children": [
            {"type": "card", "grow": true, "name": "Drop here", "drop_data": {"kind": "app", "id": "x"},
             "on_drop": [
                {"set": "state.seen", "value": "{{item.data.files | join:','}}"},
                {"if": format!("{{{{item.data.files | join:',' == '{expect}'}}}}"), "then": [{"exit": true}]}
             ],
             "children": [{"type": "text", "text": "Drop files here"}]}]}
    });
    std::fs::write(
        app.join("ui/app.json"),
        serde_json::to_string_pretty(&ui).unwrap(),
    )
    .unwrap();
    app
}

fn spawn_dropper(d: &Desk, engine: &std::path::Path, app: &std::path::Path) -> Child {
    Command::new(engine)
        .args(["wl", "--app"])
        .arg(app)
        .env("WAYLAND_DISPLAY", &d.display)
        .env("XDG_RUNTIME_DIR", &d.dir)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(d.dir.join("dropper.log")).unwrap())
        .spawn()
        .unwrap()
}

/// The source presses on its own window, starts a drag offering `mimes`, moves over the target window and lets go.
fn drag_and_drop(d: &mut Desk, src: &mut Win, mimes: &[&str], payload: &str) {
    src.c.payload = payload.to_string();
    let (x, y) = d.center("com.t.source");
    let id = d.window("com.t.source");
    d.sock
        .send_pointer_button(0x110, true, x, y, id, &mut d.state);
    d.settle(src);
    let serial = src.c.button_serial.expect("the click reached the source");
    let source = src.c.mgr.as_ref().unwrap().create_data_source(&src.qh, ());
    for m in mimes {
        source.offer((*m).into());
    }
    source.set_actions(wl_data_device_manager::DndAction::Copy);
    src.device
        .start_drag(Some(&source), &src.surface, None, serial);
    d.settle(src);
    let (tx, ty) = d.center("com.t.dropper");
    let tid = d.window("com.t.dropper");
    // a few moves, as a pointer makes them, so the target has entered before the button comes up
    for k in 1..=3 {
        d.sock
            .send_pointer_motion(tx - 6.0 + 2.0 * k as f64, ty, tid, &d.state);
        d.pump(1, |_| false);
        d.settle(src);
    }
    d.sock
        .send_pointer_button(0x110, false, tx, ty, tid, &mut d.state);
    d.settle(src);
}

fn setup(tag: &str, expect: &str) -> (Desk, Win, Kill) {
    let engine = wayland_engine();
    let mut d = Desk::new(tag);
    let app = package(&d.dir, expect);
    let target = Kill(spawn_dropper(&d, &engine, &app));
    assert!(
        d.pump(60, |d| d.window("com.t.dropper").is_some()),
        "the dropper did not open: {}",
        std::fs::read_to_string(d.dir.join("dropper.log")).unwrap_or_default()
    );
    let src = d.open("com.t.source");
    // let the engine draw once, so its drop target exists
    d.pump(2, |_| false);
    (d, src, target)
}

fn running(k: &mut Kill) -> bool {
    k.0.try_wait().unwrap().is_none()
}

#[test]
fn files_dragged_from_another_client_reach_the_apps_drop_target_decoded_and_in_order() {
    if engine_missing() {
        return;
    }
    // percent-encoding and a space are decoded; two files stay two, in the order the source gave them
    let expect = "/tmp/dg9 drop/a b.txt,/tmp/dg9 drop/c.txt";
    let (mut d, mut src, mut target) = setup("ok", expect);
    drag_and_drop(
        &mut d,
        &mut src,
        &[LIST],
        "file:///tmp/dg9%20drop/a%20b.txt\r\nfile:///tmp/dg9%20drop/c.txt\r\n",
    );
    let t0 = Instant::now();
    while running(&mut target) && t0.elapsed() < Duration::from_secs(20) {
        d.pump(1, |_| false);
        d.settle(&mut src);
    }
    assert!(
        !running(&mut target),
        "the app did not take the drop (it quits when it gets {expect:?}): {}",
        std::fs::read_to_string(d.dir.join("dropper.log")).unwrap_or_default()
    );
    assert!(src.c.sent >= 1, "the app read the list off the source");
}

#[test]
fn a_drag_that_offers_no_file_list_is_not_accepted() {
    if engine_missing() {
        return;
    }
    let (mut d, mut src, mut target) = setup("text", "/tmp/never");
    drag_and_drop(&mut d, &mut src, &["text/plain"], "hello");
    d.pump(3, |_| false);
    d.settle(&mut src);
    assert!(running(&mut target), "plain text is not a file drop");
    assert_eq!(src.c.sent, 0, "nothing was read off the source");
}

#[test]
fn a_file_list_that_is_not_the_one_the_target_waits_for_leaves_the_app_running() {
    if engine_missing() {
        return;
    }
    let (mut d, mut src, mut target) = setup("other", "/tmp/expected");
    drag_and_drop(&mut d, &mut src, &[LIST], "file:///tmp/something-else\r\n");
    d.pump(4, |_| false);
    d.settle(&mut src);
    assert!(
        running(&mut target),
        "a different path must not satisfy the target"
    );
    assert!(src.c.sent >= 1, "but it was read: the drop did arrive");
}

/// A package whose one card is dragged by its place.
fn source_package(dir: &std::path::Path, path: &str) -> PathBuf {
    let app = dir.join("com.t.mover");
    std::fs::create_dir_all(app.join("ui")).unwrap();
    std::fs::write(
        app.join("manifest.json"),
        r#"{"id":"com.t.mover","format":3,"kind":"app","name":"Mover","icon":"info","version":"1.0.0","description":"DG10 test","publisher":"Sankasi OS","chrome":false,"entry_points":{"pc":"ui/app.json"},"permissions":[]}"#,
    )
    .unwrap();
    let ui = serde_json::json!({
        "state": {},
        "root": {"type": "stack", "dir": "v", "grow": true, "pad": true, "children": [
            {"type": "card", "grow": true, "name": "Folder", "drag_data": {"kind": "folder", "path": path}, "on_drag": [],
             "children": [{"type": "text", "text": "Drag me"}]}]}
    });
    std::fs::write(
        app.join("ui/app.json"),
        serde_json::to_string_pretty(&ui).unwrap(),
    )
    .unwrap();
    app
}

#[test]
fn a_folder_dragged_out_of_an_engine_window_is_dropped_on_another_client_as_a_file_list() {
    if engine_missing() {
        return;
    }
    let engine = wayland_engine();
    let mut d = Desk::new("source");
    let path = "/tmp/dg10 src/folder one";
    let app = source_package(&d.dir, path);
    let mover = Kill(
        Command::new(&engine)
            .args(["wl", "--size", "300x200", "--app"])
            .arg(&app)
            .env("WAYLAND_DISPLAY", &d.display)
            .env("XDG_RUNTIME_DIR", &d.dir)
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(d.dir.join("mover.log")).unwrap())
            .spawn()
            .unwrap(),
    );
    assert!(
        d.pump(60, |d| d.window("com.t.mover").is_some()),
        "the mover did not open"
    );
    let mut target = d.open("com.t.target");
    d.pump(2, |_| false);
    // the target goes to the side: the drag must leave the mover's window to reach it
    let tid = d.window("com.t.target").unwrap();
    {
        let w = d.state.windows.get_mut(&tid).unwrap();
        w.geometry.x = 900;
        w.geometry.y = 100;
    }
    d.pump(1, |_| false);
    d.settle(&mut target);
    // press on the mover's card, drag over the other client and let go
    let (mx, my) = d.center("com.t.mover");
    let mid = d.window("com.t.mover");
    d.sock
        .send_pointer_button(0x110, true, mx, my, mid, &mut d.state);
    d.pump(1, |_| false);
    let (tx, ty) = d.center("com.t.target");
    let target_id = d.window("com.t.target");
    // the compositor opens the mover at the size of the work area, not the 300x200 asked for, so the drag cannot leave its window by
    // crossing an edge on the way to the target: the pointer is taken out of the window's bottom edge first (the engine hands the drag to
    // the compositor once the pointer is outside its window), and the straight line to the target follows
    for _ in 0..3 {
        d.sock.send_pointer_motion(mx, 815.0, mid, &d.state);
        d.pump(1, |_| false);
        d.settle(&mut target);
    }
    for k in 0..30 {
        let f = k as f64 / 29.0;
        // over the mover's window until it reaches the other client's, then over that (the drag's focus follows the pointer)
        let (px, py) = (mx + (tx - mx) * f, my + (ty - my) * f);
        let over_target = (900.0..1100.0).contains(&px) && (100.0..220.0).contains(&py);
        d.sock
            .send_pointer_motion(px, py, if over_target { target_id } else { mid }, &d.state);
        d.pump(1, |_| false);
        d.settle(&mut target);
    }
    d.sock
        .send_pointer_button(0x110, false, tx, ty, target_id, &mut d.state);
    let t0 = Instant::now();
    let mut got = Vec::new();
    while t0.elapsed() < Duration::from_secs(10) {
        d.pump(1, |_| false);
        d.settle(&mut target);
        if let Some(r) = target.c.recv.as_mut() {
            use std::io::Read;
            let mut buf = [0u8; 512];
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(_) => {}
            }
        }
    }
    assert!(
        target.c.entered >= 1,
        "the drag entered the other client: {}",
        std::fs::read_to_string(d.dir.join("mover.log")).unwrap_or_default()
    );
    assert!(target.c.dropped, "and was dropped on it");
    assert_eq!(
        String::from_utf8(got).unwrap(),
        "file:///tmp/dg10%20src/folder%20one\r\n"
    );
    drop(mover);
}

/// A package with one text field that holds a sentence.
fn field_package(dir: &std::path::Path, text: &str) -> PathBuf {
    let app = dir.join("com.t.writer");
    std::fs::create_dir_all(app.join("ui")).unwrap();
    std::fs::write(
        app.join("manifest.json"),
        r#"{"id":"com.t.writer","format":3,"kind":"app","name":"Writer","icon":"info","version":"1.0.0","description":"clipboard test","publisher":"Sankasi OS","chrome":false,"entry_points":{"pc":"ui/app.json"},"permissions":[]}"#,
    )
    .unwrap();
    let ui = serde_json::json!({
        "state": {"t": text},
        "root": {"type": "stack", "dir": "v", "grow": true, "pad": true, "children": [
            {"type": "input", "bind": "state.t", "placeholder": "Text", "grow": true}]}
    });
    std::fs::write(
        app.join("ui/app.json"),
        serde_json::to_string_pretty(&ui).unwrap(),
    )
    .unwrap();
    app
}

/// Copy in an engine window is paste in another client: the engine's data device makes the selection and serves it.
#[test]
fn text_copied_in_an_engine_window_is_the_clipboard_of_another_client() {
    if engine_missing() {
        return;
    }
    let engine = wayland_engine();
    let mut d = Desk::new("clip");
    let app = field_package(&d.dir, "hello clip");
    let writer = Kill(
        Command::new(&engine)
            .args(["wl", "--size", "300x200", "--app"])
            .arg(&app)
            .env("WAYLAND_DISPLAY", &d.display)
            .env("XDG_RUNTIME_DIR", &d.dir)
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(d.dir.join("writer.log")).unwrap())
            .spawn()
            .unwrap(),
    );
    assert!(
        d.pump(60, |d| d.window("com.t.writer").is_some()),
        "the writer did not open"
    );
    let mut reader = d.open("com.t.reader");
    d.pump(2, |_| false);
    {
        let tid = d.window("com.t.reader").unwrap();
        let w = d.state.windows.get_mut(&tid).unwrap();
        w.geometry.x = 900;
        w.geometry.y = 100;
    }
    d.settle(&mut reader);
    // into the field, select all, copy
    let g = d.state.windows[&d.window("com.t.writer").unwrap()].geometry;
    let wid = d.window("com.t.writer");
    let (px, py) = (g.x as f64 + 60.0, g.y as f64 + 30.0);
    d.sock.send_pointer_motion(px, py, wid, &d.state);
    d.sock
        .send_pointer_button(0x110, true, px, py, wid, &mut d.state);
    d.sock
        .send_pointer_button(0x110, false, px, py, wid, &mut d.state);
    d.pump(1, |_| false);
    for (key, down) in [
        (29, true),
        (30, true),
        (30, false),
        (46, true),
        (46, false),
        (29, false),
    ] {
        d.sock.send_keyboard_key(key, down, wid, &mut d.state);
        // one turn of the loop, not a second: a key held that long repeats
        d.pump(1, |_| true);
        std::thread::sleep(Duration::from_millis(60));
        d.pump(1, |_| true);
    }
    d.pump(2, |_| false);
    // the other client takes the keyboard, and is offered the clipboard
    let rid = d.window("com.t.reader");
    d.sock.send_keyboard_key(30, true, rid, &mut d.state);
    d.pump(1, |_| true);
    d.sock.send_keyboard_key(30, false, rid, &mut d.state);
    let t0 = Instant::now();
    while reader.c.selection.is_none() && t0.elapsed() < Duration::from_secs(10) {
        d.pump(1, |_| false);
        d.settle(&mut reader);
    }
    let offer = reader.c.selection.clone().unwrap_or_else(|| {
        panic!(
            "the other client was offered the clipboard: {}",
            std::fs::read_to_string(d.dir.join("writer.log")).unwrap_or_default()
        )
    });
    let (ours, theirs) = UnixStream::pair().unwrap();
    offer.receive("text/plain;charset=utf-8".into(), theirs.as_fd());
    drop(theirs);
    ours.set_nonblocking(true).unwrap();
    let mut got = Vec::new();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        d.pump(1, |_| false);
        d.settle(&mut reader);
        use std::io::Read;
        let mut buf = [0u8; 256];
        match (&ours).read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
    }
    assert_eq!(String::from_utf8(got).unwrap(), "hello clip");
    drop(writer);
}

/// DG-TB: an app whose app bar has two buttons, the second of which ends the app.
fn toolbar_package(dir: &std::path::Path) -> PathBuf {
    let app = dir.join("com.t.toolbar");
    std::fs::create_dir_all(app.join("ui")).unwrap();
    std::fs::write(
        app.join("manifest.json"),
        r#"{"id":"com.t.toolbar","format":3,"kind":"app","name":"Toolbar","icon":"info","version":"1.0.0","description":"DG-TB test","publisher":"Sankasi OS","chrome":false,"entry_points":{"pc":"ui/app.json"},"permissions":[]}"#,
    )
    .unwrap();
    let ui = serde_json::json!({
        "state": {"n": 0},
        "root": {"type": "stack", "dir": "v", "grow": true, "children": [
            {"type": "appbar", "title": "Toolbar", "actions": [
                {"type": "button", "label": "Open", "action": [{"set": "state.n", "value": 1}]},
                {"type": "button", "label": "Finish", "icon": "check", "action": [{"exit": true}]}]},
            {"type": "text", "text": "body"}]}
    });
    std::fs::write(
        app.join("ui/app.json"),
        serde_json::to_string_pretty(&ui).unwrap(),
    )
    .unwrap();
    app
}

#[test]
fn an_apps_toolbar_reaches_the_compositor_and_a_press_in_the_title_bar_runs_it() {
    if engine_missing() {
        return;
    }
    let engine = wayland_engine();
    let mut d = Desk::new("toolbar");
    let app = toolbar_package(&d.dir);
    let mut child = Command::new(&engine)
        .args(["wl", "--size", "900x600", "--app"])
        .arg(&app)
        .env("WAYLAND_DISPLAY", &d.display)
        .env("XDG_RUNTIME_DIR", &d.dir)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(d.dir.join("toolbar.log")).unwrap())
        .spawn()
        .unwrap();
    // the window opens and its toolbar arrives: the two buttons of the app bar, in order, with what the title bar needs to draw them
    let id = {
        let mut got = None;
        d.pump(60, |d| {
            // the main loop applies what the clients asked of the windows every turn
            d.sock.apply_toplevel_requests(&mut d.state);
            got = d
                .window("com.t.toolbar")
                .filter(|w| d.state.windows[w].toolbar.len() == 2);
            got.is_some()
        });
        got.unwrap_or_else(|| {
            panic!(
                "the app's toolbar reached the compositor: windows {:?}, log {}",
                d.state
                    .windows
                    .values()
                    .map(|w| (&w.app_id, w.toolbar.len()))
                    .collect::<Vec<_>>(),
                std::fs::read_to_string(d.dir.join("toolbar.log")).unwrap_or_default()
            )
        })
    };
    let tb = &d.state.windows[&id].toolbar;
    assert_eq!(
        tb.iter()
            .map(|a| (a.id, a.label.as_str(), a.icon.as_str(), a.enabled))
            .collect::<Vec<_>>(),
        vec![(0, "Open", "", true), (1, "Finish", "check", true)]
    );
    // a press the title bar reported is told to the app, which runs the button's own action: the second one ends it
    d.state.pending_toolbar_activations.push((id, 1));
    d.sock.apply_toplevel_requests(&mut d.state);
    let ended = {
        let mut st = None;
        d.pump(20, |_| {
            st = child.try_wait().unwrap();
            st.is_some()
        });
        st
    };
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        ended.is_some_and(|s| s.success()),
        "the app ran the pressed action (it ends the app): {}",
        std::fs::read_to_string(d.dir.join("toolbar.log")).unwrap_or_default()
    );
}
