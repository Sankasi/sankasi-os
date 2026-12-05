//! Window placement on the real desktop. Real Wayland clients on the compositor's socket, headless, with the floating
//! dock on screen: a window larger than the work area opens inside it and is told the size that fits; DG4
//! (docs/design/desktop-checklist.md, design review 7 Nov: the dock floats over the window area) a client's own maximise
//! reaches the bottom edge under the dock, which stays drawn above it and takes the pointer there; a move begun from
//! the client's own title bar keeps the title bar above the dock, where it can be grabbed again; a resize begun from
//! its own border stops at the screen's edge; a restore lands in the work area.
#![cfg(feature = "wayland")]
use sankasi_compositor::input::InputSeat;
use sankasi_compositor::ssd::TITLEBAR_HEIGHT;
use sankasi_compositor::state::{
    CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId,
};
use sankasi_compositor::wayland_socket::WaylandSocket;
use sankasi_compositor::windows;
use std::os::fd::AsFd;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// What the client did once its window was up.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Nothing,
    Maximize,
    Move,
    ResizeBottomRight,
    /// rows 10..20 of the buffer repainted white and committed with damage for those rows only
    DamageRows,
    /// BL73 Firefox pattern: rows 100..110 repainted white (the content changed) but only rows 0..5 (the chrome) damaged
    ChromeDamageOnly,
}

/// Every toplevel configure a client got: width, height, states.
type Seen = Arc<Mutex<Vec<(i32, i32, Vec<u32>)>>>;

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    configured: bool,
    /// every toplevel configure: size and states (shared with the test)
    seen: Seen,
    pointer: Option<wl_pointer::WlPointer>,
    /// the pointer buttons this client received ("press" / "release"), shared with the test
    buttons: Buttons,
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
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                "wl_seat" => s.seat = Some(r.bind(name, 5, qh, ())),
                _ => {}
            }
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
        if let wl_pointer::Event::Button {
            state: WEnum::Value(st),
            ..
        } = e
        {
            s.buttons.lock().unwrap().push(
                if st == wl_pointer::ButtonState::Pressed {
                    "press"
                } else {
                    "release"
                }
                .to_string(),
            );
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
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(
        s: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
        } = e
        {
            let st = states
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_ne_bytes(*c))
                .collect();
            s.seen.lock().unwrap().push((width, height, st));
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_seat::WlSeat);

/// A client with a `w` x `h` window that, once mapped, does `act`; it answers configures for `stay`.
fn client(
    path: std::path::PathBuf,
    app_id: &'static str,
    (w, h): (i32, i32),
    act: Act,
    (seen, buttons): (Seen, Buttons),
    ready: mpsc::Sender<()>,
) {
    let conn =
        Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap()).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client {
        seen,
        buttons,
        ..Client::default()
    };
    q.roundtrip(&mut c).unwrap();
    c.pointer = Some(c.seat.as_ref().unwrap().get_pointer(&qh, ()));
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id(app_id.into());
    surface.commit();
    while !c.configured {
        q.blocking_dispatch(&mut c).unwrap();
    }
    let f = tempfile::tempfile().unwrap();
    f.set_len((w * h * 4) as u64).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    q.roundtrip(&mut c).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    q.roundtrip(&mut c).unwrap();
    match act {
        Act::Nothing => {}
        Act::DamageRows => {
            use std::os::unix::fs::FileExt;
            f.write_all_at(&vec![0xFF; (w * 10 * 4) as usize], (w * 10 * 4) as u64)
                .unwrap();
            surface.attach(Some(&buf), 0, 0);
            surface.damage_buffer(0, 10, w, 10);
        }
        Act::ChromeDamageOnly => {
            use std::os::unix::fs::FileExt;
            f.write_all_at(&vec![0xFF; (w * 10 * 4) as usize], (w * 100 * 4) as u64)
                .unwrap();
            surface.attach(Some(&buf), 0, 0);
            surface.damage_buffer(0, 0, w, 5);
        }
        Act::Maximize => top.set_maximized(),
        Act::Move => top._move(c.seat.as_ref().unwrap(), 1),
        Act::ResizeBottomRight => top.resize(
            c.seat.as_ref().unwrap(),
            1,
            xdg_toplevel::ResizeEdge::BottomRight,
        ),
    }
    q.roundtrip(&mut c).unwrap();
    // the configure the action brought is answered with a commit, as a real client does
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    q.roundtrip(&mut c).unwrap();
    ready.send(()).unwrap();
    let t0 = Instant::now();
    let mut answered = c.seen.lock().unwrap().len();
    while t0.elapsed() < Duration::from_secs(6) {
        let _ = q.dispatch_pending(&mut c);
        // a new configure is answered with a commit, as a real client does (the compositor applies its state then)
        let n = c.seen.lock().unwrap().len();
        if n != answered {
            answered = n;
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
        }
        let _ = conn.flush();
        // read only when the compositor sent something (a blocking read would outlive the test's pumping)
        if let Some(g) = conn.prepare_read() {
            use std::os::fd::AsRawFd;
            let mut pfd = libc::pollfd {
                fd: g.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 10) } > 0 {
                let _ = g.read();
            }
        }
        let _ = q.dispatch_pending(&mut c);
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = WEnum::<u32>::Value(0);
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    seat: InputSeat,
    dir: std::path::PathBuf,
}

static ENV: Mutex<()> = Mutex::new(());

/// The dock package as the PC has it: 720 x 104, 4 px above the bottom of a 1280 x 800 screen (logical).
const DOCK_TOP: i32 = 800 - 4 - 104;

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("sankasi-place-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        // f3fad7d made all non-dialog xdg toplevels open maximized on map.
        // This test manually controls maximize state via apply_maximize_toggles,
        // so disable auto-maximize to preserve the original test intent.
        std::env::set_var("SANKASI_OPEN_NORMAL", "1");
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(out.clone());
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(9000),
            ShellKind::Dock,
            Rect {
                x: 280,
                y: DOCK_TOP,
                width: 720,
                height: 104,
            },
            20,
            0,
            None,
            String::from("test-dock"),
        );
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        Desk {
            sock,
            state,
            seat: InputSeat::new_test(1280, 800),
            dir,
        }
    }
    /// The compositor's loop (clients, frame callbacks, configures) until `done` holds or 8 s pass.
    fn pump(&mut self, done: impl Fn(&Desk) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(8) {
            self.sock.poll_clients(&mut self.state).unwrap();
            for (wid, edges) in self.sock.take_window_grabs() {
                match edges {
                    None => self.seat.begin_window_move(&mut self.state, wid),
                    Some(e) => self.seat.begin_window_resize(&self.state, wid, e),
                }
            }
            self.sock.send_configures(&mut self.state);
            self.sock
                .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    }
    /// The loop for `ms` milliseconds.
    fn pump_for(&mut self, ms: u64) {
        let t0 = Instant::now();
        self.pump(|_| t0.elapsed() > Duration::from_millis(ms));
    }
    fn window(&self, app_id: &str) -> Option<(WindowId, Rect, bool)> {
        self.state
            .windows
            .values()
            .find(|w| w.app_id == app_id)
            .map(|w| (w.id, w.geometry, w.chrome))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start(
    d: &Desk,
    app: &'static str,
    size: (i32, i32),
    act: Act,
) -> (std::thread::JoinHandle<()>, mpsc::Receiver<()>, Seen) {
    let (t, rx, seen, _) = start_with_buttons(d, app, size, act);
    (t, rx, seen)
}

type Buttons = Arc<Mutex<Vec<String>>>;

fn start_with_buttons(
    d: &Desk,
    app: &'static str,
    size: (i32, i32),
    act: Act,
) -> (
    std::thread::JoinHandle<()>,
    mpsc::Receiver<()>,
    Seen,
    Buttons,
) {
    let path = d.sock.socket_path().to_path_buf();
    let seen = Arc::new(Mutex::new(vec![]));
    let buttons = Arc::new(Mutex::new(vec![]));
    let (s2, b2) = (seen.clone(), buttons.clone());
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || client(path, app, size, act, (s2, b2), tx));
    (t, rx, seen, buttons)
}

/// Frame top (title bar included) and bottom of a window, logical px.
fn frame(g: Rect, chrome: bool) -> (i32, i32) {
    (
        g.y - if chrome { TITLEBAR_HEIGHT as i32 } else { 0 },
        g.y + g.height as i32,
    )
}

#[test]
fn a_window_larger_than_the_work_area_opens_inside_it() {
    let mut d = Desk::new("large");
    let (t, rx, seen) = start(&d, "com.example.large", (1240, 780), Act::Nothing);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    assert!(
        d.pump(|d| d
            .window("com.example.large")
            .is_some_and(|w| w.1.height < 780)),
        "the window was fitted"
    );
    let (_, g, chrome) = d.window("com.example.large").unwrap();
    let wa = windows::work_area(&d.state);
    let (top, bottom) = frame(g, chrome);
    assert!(
        top >= wa.y && bottom <= wa.y + wa.height as i32,
        "frame {top}..{bottom}, work area {wa:?}"
    );
    assert!(
        d.pump(|_| seen.lock().unwrap().iter().any(|c| c.1 > 0
            && c.1 + if chrome { TITLEBAR_HEIGHT as i32 } else { 0 } <= wa.height as i32)),
        "the client was told a height that fits: {:?}",
        seen.lock().unwrap()
    );
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

#[test]
fn a_clients_own_maximise_reaches_under_the_floating_dock() {
    let mut d = Desk::new("max");
    let (t, rx, seen) = start(&d, "com.example.max", (600, 400), Act::Maximize);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    assert!(d.pump(|d| d
        .state
        .windows
        .values()
        .any(|w| w.app_id == "com.example.max" && w.maximized)));
    // the configure the client lands on: the maximised work area, down to the bottom edge (DG4)
    let want = windows::maximized_rect(&d.state, d.window("com.example.max").unwrap().2);
    assert!(
        d.pump(|_| seen
            .lock()
            .unwrap()
            .last()
            .is_some_and(|c| c.1 == want.height as i32)),
        "last configure {:?}, want height {}",
        seen.lock().unwrap().last(),
        want.height
    );
    let (_, g, chrome) = d.window("com.example.max").unwrap();
    assert_eq!(want.y + want.height as i32, 800, "to the bottom edge");
    let _ = (g, chrome);
    // as the client draws itself at that size (this test client keeps its buffer)
    let id = d.window("com.example.max").unwrap().0;
    d.state.windows.get_mut(&id).unwrap().geometry = want;
    // the dock floats over it: drawn above the windows, and over the window the pointer goes to the dock. (A layer surface takes the
    // pointer once it has drawn, since 114cc74aab: this one stands for a dock that committed its first buffer.)
    let dock_id = d
        .state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::Dock)
        .unwrap()
        .id;
    d.state
        .shell_surfaces
        .get_mut(&dock_id)
        .unwrap()
        .client_drawn = true;
    let dock = d
        .state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::Dock)
        .unwrap();
    assert!(dock.layer >= sankasi_compositor::shell::ABOVE_WINDOWS);
    let (cx, cy) = (dock.geometry.x + 40, dock.geometry.y + 50);
    assert!(
        windows::window_at_point(&d.state, cx, cy).is_some(),
        "the window is under the dock"
    );
    assert_eq!(
        sankasi_compositor::shell::pointer_surface_at(&d.state, cx as f64, cy as f64)
            .map(|(id, _)| id),
        Some(dock.id),
        "the dock takes the pointer over it"
    );
    assert_eq!(windows::pointer_window(&d.state, cx, cy), None);
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

#[test]
fn a_move_from_the_clients_own_title_bar_keeps_it_reachable() {
    let mut d = Desk::new("move");
    let (t, rx, _) = start(&d, "com.example.move", (500, 300), Act::Move);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    let (id, before, _) = d.window("com.example.move").unwrap();
    // the press that began it: the pointer on the window's top
    d.seat.cursor.x = before.x as f64 + 40.0;
    d.seat.cursor.y = before.y as f64 + 5.0;
    d.pump_for(200);
    // the grab began (pump handed it to the seat); drag far down, past the dock, and let go
    d.seat.simulate_pointer_motion(30.0, 500.0, &mut d.state);
    let mid = d.state.windows[&id].geometry;
    assert!(
        mid.y > before.y + 200,
        "the window follows the pointer: {mid:?}"
    );
    d.seat.simulate_pointer_button(272, false, &mut d.state);
    let (_, g, chrome) = d.window("com.example.move").unwrap();
    let (top, _) = frame(g, chrome);
    assert!(
        top <= DOCK_TOP - TITLEBAR_HEIGHT as i32,
        "its top stays above the dock to be grabbed again: {g:?}"
    );
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

#[test]
fn a_resize_from_the_clients_own_border_stops_at_the_screen_edge() {
    let mut d = Desk::new("resize");
    let (t, rx, seen) = start(&d, "com.example.resize", (500, 300), Act::ResizeBottomRight);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    let (id, before, _) = d.window("com.example.resize").unwrap();
    d.seat.cursor.x = (before.x + before.width as i32) as f64;
    d.seat.cursor.y = (before.y + before.height as i32) as f64;
    d.pump_for(200);
    d.seat.simulate_pointer_motion(150.0, 600.0, &mut d.state);
    let g = d.state.windows[&id].geometry;
    assert!(
        g.width > before.width,
        "the right edge follows the pointer: {g:?}"
    );
    assert_eq!(
        g.y + g.height as i32,
        800,
        "the bottom edge goes under the dock and stops at the screen's edge (DG4): {g:?}"
    );
    d.sock.send_configures(&mut d.state);
    // the client is told the size while resizing (xdg Resizing = 3), then once more when the button goes up
    assert!(
        d.pump(|_| seen
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.1 == g.height as i32 && c.2.contains(&3))),
        "configures {:?}",
        seen.lock().unwrap()
    );
    d.seat.simulate_pointer_button(272, false, &mut d.state);
    d.sock.send_configures(&mut d.state);
    assert!(d.pump(|_| seen
        .lock()
        .unwrap()
        .last()
        .is_some_and(|c| !c.2.contains(&3))));
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

#[test]
fn a_restore_lands_in_the_work_area() {
    let mut d = Desk::new("restore");
    let (t, rx, _) = start(&d, "com.example.restore", (500, 300), Act::Nothing);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    assert!(d.pump(|d| d.window("com.example.restore").is_some()));
    let (id, _, _) = d.window("com.example.restore").unwrap();
    // it was low on the screen before it was maximised; maximise, then restore
    d.state.windows.get_mut(&id).unwrap().geometry.y = 650;
    d.state.pending_maximize_toggle.push(id);
    d.sock.apply_maximize_toggles(&mut d.state);
    assert!(d.state.windows[&id].maximized);
    d.state.pending_maximize_toggle.push(id);
    d.sock.apply_maximize_toggles(&mut d.state);
    let (_, g, chrome) = d.window("com.example.restore").unwrap();
    assert!(!d.state.windows[&id].maximized);
    assert!(
        frame(g, chrome).1 <= 800,
        "restored in the work area: {g:?}"
    );
    assert!(
        g.y - if chrome { TITLEBAR_HEIGHT as i32 } else { 0 } <= DOCK_TOP - TITLEBAR_HEIGHT as i32,
        "its title bar above the dock: {g:?}"
    );
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

impl Desk {
    /// A left click at (x, y) through the input seat, its pointer events forwarded to the clients as main.rs does.
    fn click(&mut self, x: f64, y: f64) {
        let (dx, dy) = (x - self.seat.cursor.x, y - self.seat.cursor.y);
        self.seat.simulate_pointer_motion(dx, dy, &mut self.state);
        for pressed in [true, false] {
            self.seat
                .simulate_pointer_button(272, pressed, &mut self.state);
            let target = self.state.focused_window;
            self.state.pending_pointer_events.push(
                sankasi_compositor::state::PendingPointerEvent::Button(272, pressed, x, y, target),
            );
            self.forward();
        }
    }
    fn forward(&mut self) {
        self.sock.deliver_pointer_events(&mut self.state);
    }
}

/// Tester, owner PC: after Open app from the Builder, the first click on the new app's X did nothing and the second
/// closed the Builder behind it. A window opened over another, maximised, under a pointer that has not moved: a
/// click on it reaches it, press and release both, and nothing reaches the window under it.
#[test]
fn a_click_on_a_new_window_over_another_reaches_the_new_one() {
    let mut d = Desk::new("click");
    let (ta, rxa, _, builder) =
        start_with_buttons(&d, "com.example.builder", (600, 400), Act::Maximize);
    assert!(d.pump(|_| rxa.try_recv().is_ok()));
    // the pointer rests over the Builder's top right, where both windows' X will be
    d.pump_for(300);
    let g = d.window("com.example.builder").unwrap().1;
    let (px, py) = ((g.x + g.width as i32 - 20) as f64, (g.y + 10) as f64);
    let (dx, dy) = (px - d.seat.cursor.x, py - d.seat.cursor.y);
    d.seat.simulate_pointer_motion(dx, dy, &mut d.state);
    d.forward();
    d.pump_for(200);
    let (tb, rxb, _, app) = start_with_buttons(&d, "com.example.opened", (600, 400), Act::Maximize);
    assert!(d.pump(|_| rxb.try_recv().is_ok()));
    // maximised over the Builder, as an app opened from it is
    assert!(d.pump(|d| d
        .state
        .windows
        .values()
        .any(|w| w.app_id == "com.example.opened" && w.maximized)));
    d.pump_for(200);
    let opened = d.window("com.example.opened").unwrap().0;
    // the pointer on the new window's top right, over the Builder's (both maximised)
    let g = d.window("com.example.opened").unwrap().1;
    let (px, py) = ((g.x + g.width as i32 - 20) as f64, (g.y + 10) as f64);
    let (dx, dy) = (px - d.seat.cursor.x, py - d.seat.cursor.y);
    d.seat.simulate_pointer_motion(dx, dy, &mut d.state);
    d.forward();
    assert_eq!(
        d.state.focused_window,
        Some(opened),
        "the new window has the focus"
    );
    let (x, y) = (d.seat.cursor.x, d.seat.cursor.y);
    d.click(x, y);
    d.pump_for(300);
    assert_eq!(
        *app.lock().unwrap(),
        ["press", "release"],
        "the new window gets the whole click"
    );
    assert!(
        builder.lock().unwrap().is_empty(),
        "the Builder behind gets nothing: {:?}",
        builder.lock().unwrap()
    );
    d.pump(|_| ta.is_finished() && tb.is_finished());
    ta.join().unwrap();
    tb.join().unwrap();
}

/// BL73 (a494b6a9d), superseding row 919: partial damage reads are disabled because a client's damage cannot be trusted
/// (Firefox damaged only its chrome rows and the page below stayed blank). A commit with damage for a few rows is read
/// in full: the damaged rows land in the window's pixels, and `client_rows` stays None (no partial upload).
#[test]
fn a_commit_of_a_few_damaged_rows_is_read_in_full() {
    let mut d = Desk::new("damage");
    let (t, rx, _) = start(&d, "com.example.damage", (300, 200), Act::DamageRows);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    let white_at_15 = |d: &Desk| {
        d.state.windows.values().any(|w| {
            w.app_id == "com.example.damage"
                && w.client_pixels.as_ref().is_some_and(|cb| {
                    let i = ((15 * cb.width + 5) * 4) as usize;
                    cb.pixels[i..i + 4] == [255, 255, 255, 255]
                })
        })
    };
    assert!(d.pump(|d| white_at_15(d)), "the damaged row has the new pixels");
    assert!(
        d.state
            .windows
            .values()
            .filter(|w| w.app_id == "com.example.damage")
            .all(|w| w.client_rows.is_none()),
        "BL73: the whole buffer was read, not only the damaged rows"
    );
    let ws = d
        .state
        .windows
        .values()
        .find(|w| w.app_id == "com.example.damage")
        .unwrap();
    let cb = ws.client_pixels.as_ref().unwrap();
    let px = |x: u32, y: u32| {
        let i = ((y * cb.width + x) * 4) as usize;
        [
            cb.pixels[i],
            cb.pixels[i + 1],
            cb.pixels[i + 2],
            cb.pixels[i + 3],
        ]
    };
    assert_eq!(px(5, 15), [255, 255, 255, 255]);
    assert_eq!(
        px(5, 5),
        [0, 0, 0, 0],
        "a row outside the damage is as it was"
    );
    assert_eq!(px(5, 25), [0, 0, 0, 0]);
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}

/// BL73 (a494b6a9d): a Firefox-like client changes its content (rows 100..110) but damages only its chrome rows (0..5):
/// the new content must show, not stay blank.
#[test]
fn damage_on_the_chrome_rows_only_still_shows_the_changed_content() {
    let mut d = Desk::new("chrome-damage");
    let (t, rx, _) = start(&d, "com.example.chrome", (300, 200), Act::ChromeDamageOnly);
    assert!(d.pump(|_| rx.try_recv().is_ok()));
    let shown = |d: &Desk| {
        d.state.windows.values().any(|w| {
            w.app_id == "com.example.chrome"
                && w.client_pixels.as_ref().is_some_and(|cb| {
                    let i = ((105 * cb.width + 5) * 4) as usize;
                    cb.pixels[i..i + 4] == [255, 255, 255, 255]
                })
        })
    };
    assert!(
        d.pump(|d| shown(d)),
        "the content rows outside the damage show the new pixels"
    );
    d.pump(|_| t.is_finished());
    t.join().unwrap();
}
