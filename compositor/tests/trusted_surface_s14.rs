//! S14, T05: the consent question against real Wayland clients on the compositor's real socket, through the real backend
//! frame path and the door's real protocol (a stand-in for the service on a real socket; tests/test_consent_surface_s14.py
//! runs the real service and the real binary).
//!
//! The clients are the hostile ones: a maximised window and a full-screen overlay on layer shell's top layer, which keep
//! committing new pixels. They cannot cover the question, cannot click it or be told what it says, and what Mesh and the
//! Capture app get never holds it.
#![cfg(feature = "wayland")]
#[path = "support/permissions_service.rs"]
mod permissions_service;
use sankasi_compositor::backend::{self, BackendHandle};
use sankasi_compositor::consent::{self, Button, Door, ARM, BTN_LEFT};
use sankasi_compositor::input::CollectedEvent as E;
use sankasi_compositor::shell;
use sankasi_compositor::state::{self, CompositorState, OutputConfig, SessionLockState};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixListener;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell_v1, zwlr_layer_surface_v1 as lsurf,
};

const W: u32 = 1280;
const H: u32 = 800;
const RED: u32 = 0xffff0000;
const GREEN: u32 = 0xff00ff00;
const MAGENTA: u32 = 0xffff00ff;
const CYAN: u32 = 0xff00ffff;
/// The dialog's popover role under the default theme the rig runs (the panel's own colour).
fn panel_colour() -> [u8; 3] {
    shell::system_dialog::Roles::from_theme(&sankasi_compositor::theme::Theme::default()).popover
}

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    layers: Option<shell_v1::ZwlrLayerShellV1>,
    globals: Vec<String>,
    configured: bool,
    log: Arc<Mutex<Vec<String>>>,
}

impl Client {
    fn note(&self, s: String) {
        self.log.lock().unwrap().push(s);
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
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
            s.globals.push(interface.clone());
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
                "zwlr_layer_shell_v1" => s.layers = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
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
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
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
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(
        s: &mut Self,
        l: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure { serial, .. } = e {
            l.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for Client {
    fn event(
        _: &mut Self,
        seat: &wl_seat::WlSeat,
        e: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { .. } = e {
            seat.get_pointer(qh, ());
            seat.get_keyboard(qh, ());
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_pointer::Event::Enter { .. } => s.note("pointer enter".into()),
            wl_pointer::Event::Leave { .. } => s.note("pointer leave".into()),
            wl_pointer::Event::Motion { .. } => s.note("pointer motion".into()),
            wl_pointer::Event::Button { button, state, .. } => {
                s.note(format!("button {button} {state:?}"))
            }
            wl_pointer::Event::Axis { .. } => s.note("axis".into()),
            _ => {}
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_keyboard::Event::Enter { .. } => s.note("keyboard enter".into()),
            wl_keyboard::Event::Leave { .. } => s.note("keyboard leave".into()),
            wl_keyboard::Event::Key { key, state, .. } => s.note(format!("key {key} {state:?}")),
            _ => {}
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore shell_v1::ZwlrLayerShellV1);

enum Say {
    /// paint the whole surface this colour and commit
    Paint(u32),
    /// a roundtrip, so everything the compositor sent has been read
    Sync(mpsc::Sender<()>),
    Quit,
}

/// A hostile client on its own thread: a whole-screen window, or a whole-screen overlay above everything clients can be.
#[allow(clippy::unnecessary_unwrap)]
fn hostile(
    path: std::path::PathBuf,
    overlay: bool,
    first: u32,
    log: Arc<Mutex<Vec<String>>>,
    globals: mpsc::Sender<Vec<String>>,
) -> (mpsc::Sender<Say>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Say>();
    let t = std::thread::spawn(move || {
        let stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client {
            log,
            ..Default::default()
        };
        q.roundtrip(&mut c).unwrap();
        q.roundtrip(&mut c).unwrap();
        globals.send(c.globals.clone()).unwrap();
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let _keep: (
            Option<xdg_toplevel::XdgToplevel>,
            Option<lsurf::ZwlrLayerSurfaceV1>,
        ) = if let Some(layers) = &c.layers {
            let _ = overlay;
            let l = layers.get_layer_surface(
                &surface,
                None,
                shell_v1::Layer::Overlay,
                "fake-consent".into(),
                &qh,
                (),
            );
            l.set_anchor(lsurf::Anchor::all());
            l.set_exclusive_zone(-1);
            l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::Exclusive);
            l.set_size(0, 0);
            (None, Some(l))
        } else {
            // CG11: an app is not offered zwlr_layer_shell_v1 (shell_clients.rs), so a hostile "overlay" is left with
            // what it is given, a second full-screen window; the test below asserts the global is not offered.
            let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_title("hostile".into());
            top.set_app_id("com.example.hostile".into());
            top.set_fullscreen(None);
            (Some(top), None)
        };
        surface.commit();
        while !c.configured {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (w, h) = (W as i32, H as i32);
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), w * h * 4, &qh, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        let paint = |colour: u32, q: &mut wayland_client::EventQueue<Client>, c: &mut Client| {
            let bytes: Vec<u8> = colour.to_le_bytes().repeat((w * h) as usize);
            f.write_all_at(&bytes, 0).unwrap();
            surface.attach(Some(&buf), 0, 0);
            surface.damage_buffer(0, 0, w, h);
            surface.commit();
            q.roundtrip(c).unwrap();
        };
        paint(first, &mut q, &mut c);
        loop {
            match rx.recv_timeout(Duration::from_millis(2)) {
                Ok(Say::Paint(colour)) => paint(colour, &mut q, &mut c),
                Ok(Say::Sync(done)) => {
                    q.roundtrip(&mut c).unwrap();
                    done.send(()).unwrap();
                }
                Ok(Say::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if q.roundtrip(&mut c).is_err() {
                        return; // the compositor is gone: the test is over
                    }
                }
            }
        }
    });
    (tx, t)
}

/// A stand-in for the service: the surface door's protocol, questions from a list, answers written down.
struct FakeService {
    questions: Arc<Mutex<Vec<Value>>>,
    answers: Arc<Mutex<Vec<Value>>>,
}

impl FakeService {
    fn start(path: &std::path::Path) -> FakeService {
        let l = UnixListener::bind(path).unwrap();
        let questions = Arc::new(Mutex::new(Vec::<Value>::new()));
        let answers = Arc::new(Mutex::new(Vec::<Value>::new()));
        let (q2, a2) = (questions.clone(), answers.clone());
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut w = s.try_clone().unwrap();
            for line in BufReader::new(s).lines() {
                let Ok(line) = line else { return };
                let v: Value = serde_json::from_str(&line).unwrap();
                match v["method"].as_str().unwrap() {
                    "next" => {
                        let until = Instant::now()
                            + Duration::from_millis(v["wait_ms"].as_u64().unwrap().min(20));
                        let mut p = q2.lock().unwrap().first().cloned();
                        while p.is_none() && Instant::now() < until {
                            std::thread::sleep(Duration::from_millis(1));
                            p = q2.lock().unwrap().first().cloned();
                        }
                        writeln!(w, "{}", json!({"ok": true, "prompt": p})).unwrap();
                    }
                    "answer" => {
                        q2.lock()
                            .unwrap()
                            .retain(|q| q["id"] != v["id"] || q["nonce"] != v["nonce"]);
                        a2.lock().unwrap().push(v);
                        writeln!(w, "{}", json!({"ok": true, "record": 1})).unwrap();
                    }
                    m => panic!("the door has no method {m}"),
                }
            }
        });
        FakeService { questions, answers }
    }
    fn ask(&self, id: u64) {
        self.questions.lock().unwrap().push(json!({
            "id": id, "nonce": format!("nonce-{id}"),
            "who": "Hostile, from Example Corp, wants to", "what": "use your camera",
            "how_long": "for this session", "app_id": "com.example.hostile", "signer": "ab12cd34",
            "text": "x", "object": "camera", "access": "read", "user": 1000
        }));
    }
}

/// A Rig sets the process's XDG_RUNTIME_DIR, so two tests that build one cannot run side by side.
static RIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Rig {
    sock: WaylandSocket,
    state: CompositorState,
    backend: BackendHandle,
    door: Door,
    service: FakeService,
    path: std::path::PathBuf,
}

impl Rig {
    fn new(dir: &std::path::Path) -> Rig {
        std::env::set_var("XDG_RUNTIME_DIR", dir);
        std::env::set_var("XDG_STATE_HOME", dir);
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::remove_var("SANKASI_GPU");
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(out.clone());
        // the dialog fades in over 160 ms; these tests read exact pixels, so they run without motion
        state.active_theme = sankasi_compositor::theme::Theme::default();
        state.active_theme.motion.reduce_motion = true;
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        let path = sock.socket_path().to_path_buf();
        let backend = backend::init_headless(&mut state).unwrap();
        let door_path = dir.join("consent-surface.sock");
        let service = FakeService::start(&door_path);
        let door = Door::at(door_path);
        Rig {
            sock,
            state,
            backend,
            door,
            service,
            path,
        }
    }

    /// One pass of the main loop, in its order (main.rs): clients, the door, input drained to clients, the frame.
    fn pass(&mut self) {
        self.sock.poll_clients(&mut self.state).unwrap();
        if self.state.wayland_dirty {
            self.backend.mark_dirty();
            self.state.wayland_dirty = false;
        }
        self.state.keyboard_layer = self.sock.has_keyboard_layer();
        consent::step(&mut self.state, Some(&mut self.door), Instant::now());
        if self.state.consent.take_redraw() {
            self.backend.mark_dirty();
        }
        // the pointer to the client the screen shows under it, as main.rs delivers it
        self.sock.deliver_pointer_events(&mut self.state);
        for ke in std::mem::take(&mut self.state.pending_key_events) {
            self.sock
                .send_keyboard_key(ke.keycode, ke.pressed, ke.focused_window, &mut self.state);
        }
        if self.state.consent.holds(self.state.session_lock_state) {
            self.sock.blur_for_consent();
        }
        self.backend.present_frame(&mut self.state).unwrap();
        self.sock
            .send_frame_callbacks(self.backend.take_presented(), &[]);
        std::thread::sleep(Duration::from_millis(1));
    }

    fn passes(&mut self, n: usize) {
        for _ in 0..n {
            self.pass();
        }
    }

    fn until(&mut self, why: &str, f: impl Fn(&Rig) -> bool) {
        let t0 = Instant::now();
        while !f(self) {
            assert!(t0.elapsed() < Duration::from_secs(15), "timed out: {why}");
            self.pass();
        }
    }

    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let (px, (w, _)) = self.backend.displayed();
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    }

    fn screen(&self) -> Vec<u8> {
        self.backend.displayed().0.to_vec()
    }

    fn holds(&self) -> bool {
        self.state.consent.holds(self.state.session_lock_state)
    }

    fn device(&mut self, ev: Vec<E>) {
        self.backend.device_events(ev, &mut self.state);
    }

    fn device_to(&mut self, x: f64, y: f64) {
        self.device(vec![E::PointerMotionAbsolute { x, y }]);
    }

    fn device_click(&mut self) {
        self.device(vec![
            E::PointerButton {
                button: BTN_LEFT,
                pressed: true,
            },
            E::PointerButton {
                button: BTN_LEFT,
                pressed: false,
            },
        ]);
    }

    fn device_key(&mut self, keycode: u32, pressed: bool) {
        self.device(vec![E::KeyboardKey { keycode, pressed }]);
    }

    fn allow_button(&self) -> (f64, f64) {
        self.state
            .consent
            .layout
            .as_ref()
            .unwrap()
            .centre_of(Button::Allow)
            .unwrap()
    }

    fn up_and_armed(&mut self) {
        self.until("the question is up", |r| r.holds());
        let t0 = Instant::now();
        while t0.elapsed() < ARM + Duration::from_millis(50) {
            self.pass();
        }
        assert!(self.state.consent.armed());
    }
}

fn sync(c: &mpsc::Sender<Say>, r: &mut Rig) {
    let (tx, rx) = mpsc::channel();
    c.send(Say::Sync(tx)).unwrap();
    let t0 = Instant::now();
    while rx.try_recv().is_err() {
        assert!(t0.elapsed() < Duration::from_secs(10), "the client hangs");
        r.pass();
    }
}

fn is_app_colour(p: [u8; 3]) -> bool {
    // no dimmed desktop has a channel above the scrim's share of full; an app's own pixel on the screen would
    p.iter()
        .any(|&c| c > shell::system_dialog::scrim_keep() as u8)
        && p != [0xff, 0xff, 0xff]
}

#[test]
fn hostile_clients_cannot_cover_click_or_read_the_question() {
    let _one_rig = RIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-s14-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // the product default: untrusted clients cannot read the screen. Another test in this process (or SANKASI_ALLOW_USER_SCREENCOPY
    // in the environment) may have switched the opt-in on, so the test sets the default itself
    sankasi_compositor::screencopy_protocol::set_user_screencopy(false);
    let mut r = Rig::new(&dir);
    // the layer-shell filter now refuses a hostile client the overlay role outright (DP3); this test takes the filter
    // away to prove the consent surface still wins against a client that holds one
    r.sock.shell_filter_off_for_tests();

    // the attackers: a full-screen window, and over it a full-screen overlay holding the keyboard
    let win_log = Arc::new(Mutex::new(vec![]));
    let over_log = Arc::new(Mutex::new(vec![]));
    let (gtx, grx) = mpsc::channel();
    let (win, t1) = hostile(r.path.clone(), false, RED, win_log.clone(), gtx.clone());
    let (over, t2) = hostile(r.path.clone(), true, MAGENTA, over_log.clone(), gtx);
    // BL4496: synchronize with both hostile clients before checking pixels. On slow CI runners
    // (4-core GitHub Actions), the hostile threads' configure+paint roundtrips may not complete
    // before the main test thread checks the frame. The `sync` helper sends a Say::Sync message
    // and waits for the client's roundtrip to finish, guaranteeing both buffers are committed
    // and the compositor has processed them. This replaces the old fixed-delay loop that raced
    // against the client threads on slow hardware.
    sync(&win, &mut r);
    sync(&over, &mut r);
    // BL4496: invalidate the frame cache and force recomposition after both syncs. The sync
    // roundtrip guarantees the server processed the buffer commit, but compose_cached reuses
    // cached pixels when the base signature matches and the cache is fresh (<1 s), even when
    // mark_dirty forces a full recomposition (compose_cached line 2753: unchanged = sig == fc.sig
    // && fresh). Layer surface buffer commits do not change the base signature, so the cache
    // returns stale pixels. Invalidating the cache forces compose_cached through capture_screenshot
    // which reads the actual shell surface buffers.
    r.backend.frame_cache_mut().invalidate();
    r.backend.mark_dirty();
    // After both syncs and a forced recomposition, the overlay's magenta must be visible at the
    // sample point. A 30 s timeout accommodates slow CI runners without weakening the security
    // assertion: if the overlay does not appear after 30 s of active compositing, that is a
    // real regression.
    let t0 = Instant::now();
    while r.backend.displayed().0.is_empty() || r.at(W / 2 + 200, H / 2 + 150) != [0xff, 0, 0xff] {
        // BL4496: invalidate cache every iteration so compose_cached cannot return stale pixels
        // from a previous pass. Without this, the first pass after sync recomposes correctly but
        // subsequent passes reuse the cached frame (base signature unchanged), and the overlay's
        // magenta never appears if it wasn't composited in that first pass.
        r.backend.frame_cache_mut().invalidate();
        r.backend.mark_dirty();
        r.pass();
        if t0.elapsed() > Duration::from_secs(30) {
            let ss: Vec<_> = r
                .state
                .shell_surfaces
                .values()
                .map(|s| {
                    (
                        s.kind,
                        s.client_drawn,
                        s.visible,
                        s.layer,
                        s.geometry,
                        s.client_pixels.is_some(),
                    )
                })
                .collect();
            panic!(
                "the overlay does not cover the screen: {ss:?} {:?} {:?}",
                r.at(W / 2 + 200, H / 2 + 150),
                r.state
                    .windows
                    .values()
                    .map(|w| (w.geometry, w.client_pixels.is_some(), w.minimized))
                    .collect::<Vec<_>>()
            );
        }
    }
    let globals = grx.recv().unwrap();
    let _globals2 = grx.recv().unwrap();
    // (the layer filter is off in this test on purpose; that apps are refused the layer shell is layer_shell_dp3)
    // cannot feed input and cannot read the screen: no client is offered a protocol for it
    for bad in [
        "zwlr_virtual_pointer_manager_v1",
        "zwp_virtual_keyboard_manager_v1",
        "zwlr_screencopy_manager_v1",
        "ext_image_copy_capture_manager_v1",
        "zwlr_export_dmabuf_manager_v1",
        "zwp_input_method_manager_v2",
        "org_kde_kwin_fake_input",
    ] {
        assert!(!globals.iter().any(|g| g == bad), "{bad} is offered");
    }
    assert!(
        !globals.iter().any(|g| g.contains("consent")),
        "{globals:?}"
    );

    // the app's input works before the question: this is what the question takes away
    r.device_to(100.0, 100.0);
    r.device_key(30, true);
    r.device_key(30, false);
    r.passes(5);
    sync(&over, &mut r);
    sync(&win, &mut r);
    let mut seen_before: Vec<String> = over_log.lock().unwrap().clone();
    seen_before.extend(win_log.lock().unwrap().iter().cloned());
    assert!(
        seen_before.iter().any(|e| e.starts_with("pointer")),
        "{seen_before:?}"
    );
    assert!(
        seen_before.iter().any(|e| e.starts_with("key 30")),
        "{seen_before:?}"
    );

    // the question
    r.service.ask(1);
    r.until("the question is up", |r| r.holds());
    r.passes(3);
    let l = r.state.consent.layout.clone().unwrap();
    let words: Vec<&str> = l.lines.iter().map(|x| x.0.as_str()).collect();
    for want in [
        "Hostile, from Example Corp, wants to",
        "use your camera",
        "for this session",
    ] {
        assert!(words.contains(&want), "who, what, how long: {words:?}");
    }
    let (px, py, pw, ph) = l.panel;
    assert_eq!(
        r.at((px + 8) as u32, (py + ph / 2) as u32),
        panel_colour(),
        "the panel is on the screen"
    );
    let dark = r.at(10, 10);
    assert!(
        !is_app_colour(dark),
        "around the panel the desktop is dimmed, not live: {dark:?}"
    );

    // COVER: they paint and commit, the overlay on its top layer; a new surface goes up too. The screen does not change.
    let before = r.screen();
    win.send(Say::Paint(GREEN)).unwrap();
    over.send(Say::Paint(CYAN)).unwrap();
    let (gtx2, _grx2) = mpsc::channel();
    let late_log = Arc::new(Mutex::new(vec![]));
    let (late, t3) = hostile(r.path.clone(), true, GREEN, late_log.clone(), gtx2);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(250) {
        r.pass();
    }
    sync(&win, &mut r);
    sync(&over, &mut r);
    sync(&late, &mut r);
    assert_eq!(
        before,
        r.screen(),
        "nothing a client commits reaches the screen while the question is up"
    );

    // READ: Mesh and the Capture app get the desktop without the question, with the clients' latest pixels on it
    let captured = shell::capture_screenshot(&r.state).unwrap();
    let cap_at = |x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        [captured[i], captured[i + 1], captured[i + 2]]
    };
    assert_ne!(
        cap_at((px + 8) as u32, (py + ph / 2) as u32),
        panel_colour()
    );
    let lit = (0..H).step_by(4).all(|y| {
        (px..px + pw)
            .step_by(4)
            .all(|x| cap_at(x as u32, y) != panel_colour())
    });
    assert!(lit, "the panel's colour is nowhere in a capture");

    // CLICK: everything they could send or be sent. Their focus is gone...
    sync(&win, &mut r);
    sync(&over, &mut r);
    for log in [&win_log, &over_log] {
        log.lock().unwrap().clear();
    }
    r.up_and_armed();
    let (ax, ay) = r.allow_button();
    // ...the Mesh control session and the test injectors go the way of `handle_events`: nowhere, on Allow itself
    r.backend.inject_click(ax, ay, &mut r.state);
    r.backend.inject_move(10.0, 10.0, &mut r.state);
    r.backend.inject_move(ax, ay, &mut r.state);
    r.backend.inject_click(ax, ay, &mut r.state);
    r.backend.inject_keys(&[15, 15, 28], &mut r.state);
    r.passes(5);
    assert!(r.holds());
    assert!(
        r.service.answers.lock().unwrap().is_empty(),
        "what is not a device answers nothing"
    );
    // a device, away from the buttons: taken by the question, seen by no client
    r.device_to(300.0, 100.0);
    r.device_click();
    r.device_key(30, true);
    r.device_key(30, false);
    r.device(vec![E::Scroll(state::ScrollEvent {
        source: state::ScrollSource::Wheel,
        v: Some(5.0),
        h: None,
        v120: None,
        h120: None,
    })]);
    r.passes(5);
    sync(&win, &mut r);
    sync(&over, &mut r);
    sync(&late, &mut r);
    for log in [&win_log, &over_log, &late_log] {
        let seen: Vec<String> = log
            .lock()
            .unwrap()
            .iter()
            .filter(|e| !e.contains("leave"))
            .cloned()
            .collect();
        assert!(
            seen.is_empty(),
            "a client saw input during the question: {seen:?}"
        );
    }

    // THE PERSON answers: to Allow from elsewhere, press and release
    r.device_to(ax, ay);
    r.device_click();
    r.until("the answer reaches the service", |r| {
        !r.service.answers.lock().unwrap().is_empty()
    });
    let a = r.service.answers.lock().unwrap()[0].clone();
    assert_eq!(a["id"], json!(1));
    assert_eq!(a["nonce"], json!("nonce-1"));
    assert_eq!(a["allow"], json!(true));
    assert!(!r.holds());

    // and the screen is the desktop again, whole, from the clients' latest pixels
    r.until("the desktop is back", |r| {
        r.at(W / 2 + 200, H / 2 + 150) != panel_colour()
            && is_app_colour(r.at(W / 2 + 200, H / 2 + 150))
    });
    r.passes(3);
    let panel_gone = (py..py + ph).step_by(7).all(|y| {
        (px..px + pw)
            .step_by(7)
            .all(|x| r.at(x as u32, y as u32) != panel_colour())
    });
    assert!(panel_gone, "no pixel of the panel is left");

    // the click that answered gave the app under it neither half
    sync(&win, &mut r);
    sync(&over, &mut r);
    sync(&late, &mut r);
    for log in [&win_log, &over_log, &late_log] {
        let any = log.lock().unwrap().iter().any(|e| e.starts_with("button"));
        assert!(!any, "the click on Allow reached a client");
    }
    // input belongs to the apps again
    r.device_to(50.0, 50.0);
    r.passes(5);
    sync(&late, &mut r);
    sync(&over, &mut r);
    sync(&win, &mut r);
    let back = [&win_log, &over_log, &late_log].iter().any(|l| {
        l.lock()
            .unwrap()
            .iter()
            .any(|e| e == "pointer motion" || e == "pointer enter")
    });
    assert!(back, "the pointer reaches a client again");

    // a key held when a question appears: its release gets through, so nothing sticks; Escape answers no and no client
    // gets it, either half
    for log in [&win_log, &over_log, &late_log] {
        log.lock().unwrap().clear();
    }
    r.device_key(30, true);
    r.passes(3);
    r.service.ask(2);
    r.up_and_armed();
    r.device_key(30, false);
    r.passes(3);
    sync(&late, &mut r);
    let released = [&win_log, &over_log, &late_log].iter().any(|l| {
        l.lock()
            .unwrap()
            .iter()
            .any(|e| e.starts_with("key 30") && e.contains("Released"))
    });
    assert!(released, "the key held before the question is released");
    r.device_key(1, true);
    r.until("the no reaches the service", |r| {
        r.service.answers.lock().unwrap().len() == 2
    });
    assert_eq!(r.service.answers.lock().unwrap()[1]["allow"], json!(false));
    r.device_key(1, false);
    r.passes(5);
    sync(&late, &mut r);
    for log in [&win_log, &over_log, &late_log] {
        assert!(
            !log.lock().unwrap().iter().any(|e| e.starts_with("key 1 ")),
            "Escape went to the question alone"
        );
    }

    // withdrawn by the service (its timeout): the panel goes, nothing is answered
    r.service.ask(3);
    r.until("up", |r| r.holds());
    r.service.questions.lock().unwrap().clear();
    r.until("withdrawn", |r| !r.holds());
    assert_eq!(r.service.answers.lock().unwrap().len(), 2);

    // a locked session: the lock screen stays, a device click answers nothing
    r.state.session_lock_state = SessionLockState::Locked;
    r.service.ask(4);
    r.until("the door has it", |r| r.state.consent.question().is_some());
    r.passes(3);
    assert!(!r.holds());
    r.device_to(ax, ay);
    r.device_click();
    r.passes(3);
    assert_eq!(r.service.answers.lock().unwrap().len(), 2);
    r.state.session_lock_state = SessionLockState::Unlocked;
    r.until("back up", |r| r.holds());
    assert!(!r.state.consent.armed(), "armed afresh after the lock");
    r.up_and_armed();
    r.device_to(10.0, 10.0);
    let (ax, ay) = r.allow_button();
    r.device_to(ax, ay);
    r.device_key(1, true);
    r.device_key(1, false);
    r.until("no", |r| r.service.answers.lock().unwrap().len() == 3);
    r.passes(3);

    // the person's check: Ctrl+Alt+Escape from a device, seen by no client, says what is true
    for log in [&win_log, &over_log, &late_log] {
        log.lock().unwrap().clear();
    }
    r.device_key(29, true);
    r.device_key(56, true);
    r.passes(2);
    r.device_key(1, true);
    r.passes(3);
    assert!(r.state.consent.notice(), "no question is waiting");
    let l = r.state.consent.layout.clone().unwrap();
    assert!(l.lines.iter().any(|x| x.0.contains("No security question")));
    r.device_key(1, false);
    r.device_key(56, false);
    r.device_key(29, false);
    r.passes(3);
    sync(&late, &mut r);
    for log in [&win_log, &over_log, &late_log] {
        assert!(
            !log.lock().unwrap().iter().any(|e| e.starts_with("key 1 ")),
            "the check's key reached a client"
        );
    }
    // an injector cannot ask for it (it would not matter, but it is the person's)
    r.device_key(57, true);
    r.device_key(57, false);
    r.passes(2);

    for c in [&win, &over, &late] {
        c.send(Say::Quit).unwrap();
    }
    let _ = (t1, t2, t3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// D09, owner PC 8 Nov: the click tool's virtual mouse is an absolute device that puts the pointer on Allow in one move
/// (from wherever the pointer was), waits, and clicks. That is the pointer coming to Allow, and the click answers. A
/// pointer that was on Allow already, or whose earlier place is not known, still has to leave and come back.
#[test]
fn an_absolute_device_that_jumps_onto_allow_after_the_dwell_answers_with_its_click() {
    let _one_rig = RIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-s14-jump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = Rig::new(&dir);
    r.device_to(54.0, 535.0); // where the last click was, a place that is not on the panel
    r.service.ask(1);
    r.up_and_armed();
    let (ax, ay) = r.allow_button();
    // one move onto Allow, the pointer resting there longer than the dwell, then the press and release
    r.device_to(ax, ay);
    let t0 = Instant::now();
    while t0.elapsed() < ARM + Duration::from_millis(50) {
        r.pass();
    }
    r.device_click();
    r.until("the answer reaches the service", |r| {
        !r.service.answers.lock().unwrap().is_empty()
    });
    let a = r.service.answers.lock().unwrap()[0].clone();
    assert_eq!(a["id"], json!(1));
    assert_eq!(a["allow"], json!(true));
    assert!(!r.holds());

    // a second question, the pointer resting on the same point: no click on Allow answers until it leaves and returns
    r.service.ask(2);
    r.until("the second question is up", |r| r.holds());
    let t0 = Instant::now();
    while t0.elapsed() < ARM + Duration::from_millis(50) {
        r.pass();
    }
    r.device_to(ax, ay);
    r.device_click();
    r.passes(5);
    assert_eq!(
        r.service.answers.lock().unwrap().len(),
        1,
        "a pointer already on Allow answered"
    );
    r.device_to(5.0, 5.0);
    r.device_to(ax, ay);
    r.device_click();
    r.until("the second answer reaches the service", |r| {
        r.service.answers.lock().unwrap().len() == 2
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The frame while a question is up costs nothing unless the person moves; what it does cost on a 4K output.
#[test]
fn a_question_costs_one_frame_then_nothing() {
    let dir = std::env::temp_dir().join(format!("sankasi-s14-cost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_STATE_HOME", &dir);
    let out = OutputConfig {
        name: "T".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut fc = shell::FrameCache::default();
    let mut state = CompositorState::new(out.clone());
    state.consent.ask(consent::Question {
            prompt: None,
        id: 1,
        nonce: "n".into(),
        who: "Notes, from Acme, wants to".into(),
        what: "use your camera".into(),
        how_long: "for this session".into(),
        app_id: "com.acme.notes".into(),
        signer: "abcd".into(),
        card: None,
    });
    state.active_theme = sankasi_compositor::theme::Theme::default();
    state.active_theme.motion.reduce_motion = true;
    consent::step(&mut state, None, Instant::now());
    let mut f = shell::trusted_surface::TrustedFrame::default();
    let t = Instant::now();
    let first = f.compose(&state, &mut fc, &state.consent);
    let first_ms = t.elapsed().as_secs_f64() * 1e3;
    assert_eq!(first, shell::Damage::Full);
    let t = Instant::now();
    for _ in 0..1000 {
        assert_eq!(
            f.compose(&state, &mut fc, &state.consent),
            shell::Damage::None
        );
    }
    let idle_us = t.elapsed().as_secs_f64() * 1e3;
    state.cursor_position.0 += 5.0;
    let t = Instant::now();
    let moved = f.compose(&state, &mut fc, &state.consent);
    let move_ms = t.elapsed().as_secs_f64() * 1e3;
    let shell::Damage::Rect(r) = moved else {
        panic!("a moved pointer changes a part of the frame: {moved:?}");
    };
    assert!(r.width < 400 && r.height < 400, "{r:?}");
    state.consent.rev += 1;
    let t = Instant::now();
    f.compose(&state, &mut fc, &state.consent);
    let panel_ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "S14 at 4K: first frame {first_ms:.1} ms, unchanged {idle_us:.1} us per frame, pointer move {move_ms:.2} ms, panel {panel_ms:.2} ms"
    );
    if let Ok(p) = sankasi_env::var("SANKASI_S14_PNG") {
        image::save_buffer(p, &fc.pixels, 3840, 2160, image::ColorType::Rgba8).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// With the real service (`SANKASI_PERMISSIONS_BIN`, tests/test_consent_surface_s14.py builds it): an app's `ask` shows on
/// the screen, a device's click on Allow comes back to the asker as allowed, with a signed record.
/// The two tests with the real service share the process's environment (the display's runtime folder): they take turns.
static REAL: Mutex<()> = Mutex::new(());

#[test]
fn the_real_service_draws_a_chrome_install_as_the_readable_card() {
    let _turn = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let bin = permissions_service::permissions_bin();
    let dir = std::env::temp_dir().join(format!("sankasi-s14-deb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // S3: the service knows Notes by its install, signed by the platform key it is told to trust
    std::fs::create_dir_all(dir.join("apps")).unwrap();
    let signer_env = permissions_service::install_app(
        &dir.join("packages"),
        &json!({"id": "org.sankasi.store", "name": "Store", "permissions": ["deb_install.write"]}),
    );
    // SAFETY: getegid touches no memory
    let gid = unsafe { libc::getegid() };
    // the guard `Stop` below kills the service by its pid when the test ends, so it is never waited on
    #[allow(clippy::zombie_processes)]
    let svc = std::process::Command::new(bin)
        .args(["--socket", dir.join("host.sock").to_str().unwrap()])
        .args([
            "--surface-socket",
            dir.join("surface.sock").to_str().unwrap(),
        ])
        .args(["--state-dir", dir.join("state").to_str().unwrap()])
        .args(["--packages-dir", dir.join("packages").to_str().unwrap()])
        .args(["--apps-dir", dir.join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .envs(signer_env.iter().map(|(k, v)| (*k, v)))
        .spawn()
        .unwrap();
    // it stops with the test, also when an assertion fails (a service left running holds the test's output open)
    struct Stop(u32);
    impl Drop for Stop {
        fn drop(&mut self) {
            // SAFETY: kill with a pid this test started
            unsafe { libc::kill(self.0 as i32, libc::SIGKILL) };
        }
    }
    let _stop = Stop(svc.id());
    let t0 = Instant::now();
    while !dir.join("surface.sock").exists() || !dir.join("host.sock").exists() {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the service did not start"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let run = dir.join("rig");
    std::fs::create_dir_all(&run).unwrap();
    let mut r = Rig::new(&run);
    r.door = Door::at(dir.join("surface.sock"));
    r.pass();
    let call = |path: std::path::PathBuf, v: Value| -> Value {
        let s = std::os::unix::net::UnixStream::connect(path).unwrap();
        let mut w = s.try_clone().unwrap();
        writeln!(w, "{v}").unwrap();
        let mut l = String::new();
        BufReader::new(s).read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    };
    // what sankasi-debpkg sends for a Chrome install (platform/debpkg: install_staged)
    let ask = json!({"method": "ask", "signer": "platform", "app_id": "org.sankasi.store", "session": "debpkg",
                     "what": "deb_install.install.write", "how_long": {"kind": "once"},
                     "detail": {"package": "google-chrome-stable", "name": "Google Chrome Stable", "version": "157.0.8103.38-1",
                                "maintainer": "Chrome Linux Team <chromium-dev@chromium.org>", "installed_kb": 463872}});
    let host = dir.join("host.sock");
    let (h2, a2) = (host.clone(), ask.clone());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        let _ = call(h2, a2);
    });
    r.until("the question from the service is up", |r| r.holds());
    r.passes(1);
    let l = r.state.consent.layout.clone().unwrap();
    let words: Vec<String> = l.lines.iter().map(|x| x.0.clone()).collect();
    // the exact text the compositor draws, top to bottom
    assert_eq!(
        words,
        [
            "Install Google Chrome Stable?",
            "Google Chrome Stable",
            "Publisher: Chrome Linux Team",
            "Version 157.0.8103.38-1 \u{b7} 453 MB",
            "This app is not from Sankasi OS. Its installer can change system files.",
            "Asked by Store, from Sankasi OS",
            &format!("Verification phrase: {}", r.state.consent.mark()),
        ]
    );
    assert_eq!(l.variant, shell::system_dialog::Variant::Warning);
    assert_eq!(
        (l.allow_label.as_str(), l.deny_label.as_str()),
        ("Install", "Cancel")
    );
    let old = [
        "Sankasi OS is asking you",
        "change deb install install",
        "just this once",
        "Don't allow",
    ];
    assert!(
        !words.iter().any(|w| old.iter().any(|o| w.contains(o))),
        "{words:?}"
    );
}

#[test]
fn the_real_service_gets_its_answer_from_the_device() {
    let _turn = REAL.lock().unwrap_or_else(|e| e.into_inner());
    let bin = permissions_service::permissions_bin();
    let dir = std::env::temp_dir().join(format!("sankasi-s14-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // S3: the service knows Notes by its install, signed by the platform key it is told to trust
    std::fs::create_dir_all(dir.join("apps")).unwrap();
    let signer_env = permissions_service::install_notes(&dir.join("packages"));
    // SAFETY: getegid touches no memory
    let gid = unsafe { libc::getegid() };
    let mut svc = std::process::Command::new(bin)
        .args(["--socket", dir.join("host.sock").to_str().unwrap()])
        .args([
            "--surface-socket",
            dir.join("surface.sock").to_str().unwrap(),
        ])
        .args(["--state-dir", dir.join("state").to_str().unwrap()])
        .args(["--packages-dir", dir.join("packages").to_str().unwrap()])
        .args(["--apps-dir", dir.join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .envs(signer_env.iter().map(|(k, v)| (*k, v)))
        .spawn()
        .unwrap();
    // it stops with the test, also when an assertion fails (a service left running holds the test's output open)
    struct Stop(u32);
    impl Drop for Stop {
        fn drop(&mut self) {
            // SAFETY: kill with a pid this test started
            unsafe { libc::kill(self.0 as i32, libc::SIGKILL) };
        }
    }
    let _stop = Stop(svc.id());
    let t0 = Instant::now();
    while !dir.join("surface.sock").exists() || !dir.join("host.sock").exists() {
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "the service did not start"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let run = dir.join("rig");
    std::fs::create_dir_all(&run).unwrap();
    let mut r = Rig::new(&run);
    r.door = Door::at(dir.join("surface.sock"));
    r.pass();
    let call = |path: std::path::PathBuf, v: Value| -> Value {
        let s = std::os::unix::net::UnixStream::connect(path).unwrap();
        let mut w = s.try_clone().unwrap();
        writeln!(w, "{v}").unwrap();
        let mut l = String::new();
        BufReader::new(s).read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    };
    let ask = json!({"method": "ask", "signer": "platform", "app_id": "notes",
                     "what": "files.read", "session": "s1"});
    // wait for the door: until the surface has connected the service says no
    let host = dir.join("host.sock");
    let (tx, rx) = mpsc::channel();
    let (h2, a2) = (host.clone(), ask.clone());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        tx.send(call(h2, a2)).unwrap();
    });
    r.until("the question from the service is up", |r| r.holds());
    let l = r.state.consent.layout.clone();
    r.passes(1);
    let words: Vec<String> = r
        .state
        .consent
        .layout
        .clone()
        .or(l)
        .unwrap()
        .lines
        .iter()
        .map(|x| x.0.clone())
        .collect();
    // the readable card (A9), as the real service composes it
    assert!(
        words.iter().any(|w| w == "Allow Notes to read your files?"),
        "{words:?}"
    );
    assert!(
        words.iter().any(|w| w.contains("until you sign out")),
        "{words:?}"
    );
    r.up_and_armed();
    // what is not a device answers nothing, on the real service too
    let (ax, ay) = r.allow_button();
    r.backend.inject_move(10.0, 10.0, &mut r.state);
    r.backend.inject_click(ax, ay, &mut r.state);
    r.passes(3);
    assert!(rx.try_recv().is_err(), "the asker is still waiting");
    r.device_to(10.0, 10.0);
    r.device_to(ax, ay);
    r.device_click();
    let t0 = Instant::now();
    let answer = loop {
        r.pass();
        if let Ok(a) = rx.try_recv() {
            break a;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "no answer came back"
        );
    };
    assert_eq!(answer["state"], json!("allowed"), "{answer}");
    let verify = {
        let s = std::os::unix::net::UnixStream::connect(&host).unwrap();
        let mut w = s.try_clone().unwrap();
        writeln!(w, "{}", json!({"method": "verify"})).unwrap();
        let mut l = String::new();
        BufReader::new(s).read_line(&mut l).unwrap();
        serde_json::from_str::<Value>(&l).unwrap()
    };
    assert_eq!(verify["ok"], json!(true), "{verify}");
    assert_eq!(verify["records"], json!(1), "one signed record: {verify}");
    let _ = svc.kill();
    let _ = svc.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// S14 "cannot be faked": the security mark is drawn on the display by the compositor, but no capture path has it. A
/// client that tries to imitate the surface cannot know the mark (it lives in a 0600 file under XDG_STATE_HOME, which
/// the sandbox does not let an app read), and even if it guessed the words it could not put them where the compositor
/// puts them — the panel's pixels never reach any buffer a client or Mesh can take. This test renders a question with
/// a known mark, finds the mark's line on the display frame, and proves the same region in a capture has none of it.
#[test]
fn the_security_mark_is_on_the_display_but_not_in_any_capture() {
    let _one_rig = RIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-s14-mark-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Write the mark BEFORE Rig::new so load_mark() reads it during CompositorState::new.
    // Rig::new will set XDG_STATE_HOME=dir, so place the file at dir/sankasi/consent-mark.
    let sankasi_state = dir.join("sankasi");
    std::fs::create_dir_all(&sankasi_state).unwrap();
    std::fs::write(sankasi_state.join("consent-mark"), b"amber anchor aspen").unwrap();
    std::env::set_var("XDG_STATE_HOME", &dir);
    let mut r = Rig::new(&dir);
    r.service.ask(1);
    r.until("the question is up", |r| r.holds());
    r.passes(3);
    let l = r.state.consent.layout.clone().expect("layout");
    let mark_line = l
        .lines
        .iter()
        .find(|(t, _, _, _, _)| t.contains("Verification phrase:"))
        .expect("the mark is on the panel");
    let (text, mx, my, size, role) = mark_line.clone();
    let colour = shell::system_dialog::Roles::from_theme(&r.state.active_theme).text(role);
    assert_eq!(text, "Verification phrase: amber anchor aspen");
    // the mark's text colour on the display: scan a grid inside the bounding box and accept a
    // pixel whose channels are each within 40 of the layout colour — headless text rendering
    // produces anti-aliased intermediates, so an exact match is unreliable across backends.
    let close = |a: [u8; 3], b: [u8; 3]| {
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| (*x as i16 - *y as i16).unsigned_abs() <= 40)
    };
    let mut found_pixel: Option<(u32, u32)> = None;
    for dy in [0.3, 0.4, 0.5, 0.6, 0.7] {
        for dx in [4, 8, 12, 16, 20, 24] {
            let sx = ((mx + dx) as u32).min(W - 1);
            let sy = ((my + (size * dy) as i32) as u32).min(H - 1);
            if close(r.at(sx, sy), colour) {
                found_pixel = Some((sx, sy));
                break;
            }
        }
        if found_pixel.is_some() {
            break;
        }
    }
    let (sample_x, sample_y) =
        found_pixel.expect("at least one pixel in the mark's bbox is close to its colour");
    // the same spot in a capture: the panel is gone, so the mark's colour is not there either
    let captured = shell::capture_screenshot(&r.state).unwrap();
    let cap_at = |x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        [captured[i], captured[i + 1], captured[i + 2]]
    };
    assert_ne!(
        cap_at(sample_x.min(W - 1), sample_y.min(H - 1)),
        colour,
        "the mark's colour is not in a capture"
    );
    // stronger: no pixel in the whole capture has the mark's text colour inside the panel rect
    let (px, py, pw, ph) = l.panel;
    let mark_absent = (py..py + ph).step_by(3).all(|y| {
        (px..px + pw)
            .step_by(3)
            .all(|x| cap_at(x.max(0) as u32, y.max(0) as u32) != colour)
    });
    assert!(
        mark_absent,
        "the mark's text colour appears somewhere in the capture"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The PC check script (tools/check_s14_pc.sh) ships with the tree and is executable;
/// the consent surface socket and compositor setgid it validates are what the real
/// compositor installs.
#[test]
fn s14_pc_check_script_ships_and_is_executable() {
    // CARGO_MANIFEST_DIR = .../compositor; go up 1 to reach the repo root.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let script = root.join("tools").join("check_s14_pc.sh");
    assert!(script.is_file(), "check_s14_pc.sh must ship with the tree");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "check_s14_pc.sh must be executable");
    }
}
