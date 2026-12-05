//! BL431: actual xdg-activation requests and SHM maps on a private headless display.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    startup_feedback,
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::xdg::{
    activation::v1::client::{xdg_activation_token_v1, xdg_activation_v1},
    shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};
#[derive(Default)]
struct Events {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    activation: Option<xdg_activation_v1::XdgActivationV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    configured: usize,
    token: Option<String>,
    serial: Option<u32>,
    key_serial: Option<u32>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Events {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "xdg_activation_v1" => s.activation = Some(r.bind(name, 1, q, ())),
                "wl_seat" => {
                    let seat: wl_seat::WlSeat = r.bind(name, 5, q, ());
                    s.pointer = Some(seat.get_pointer(q, ()));
                    seat.get_keyboard(q, ());
                    s.seat = Some(seat);
                }
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Events {
    fn event(
        _: &mut Self,
        w: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            w.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Events {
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
            s.configured += 1;
        }
    }
}
impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for Events {
    fn event(
        s: &mut Self,
        _: &xdg_activation_token_v1::XdgActivationTokenV1,
        e: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = e {
            s.token = Some(token);
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Events {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = e
        {
            s.serial = Some(serial);
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Events {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            serial,
            state: wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = e
        {
            s.key_serial = Some(serial);
        }
    }
}
delegate_noop!(Events: ignore wl_compositor::WlCompositor);
delegate_noop!(Events: ignore wl_shm::WlShm);
delegate_noop!(Events: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Events: ignore wl_buffer::WlBuffer);
delegate_noop!(Events: ignore wl_surface::WlSurface);
delegate_noop!(Events: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Events: ignore xdg_activation_v1::XdgActivationV1);
delegate_noop!(Events: ignore wl_seat::WlSeat);
struct Client {
    conn: Connection,
    q: EventQueue<Events>,
    e: Events,
}
impl Client {
    fn new(sock: &mut WaylandSocket, state: &mut CompositorState, trusted: bool) -> Self {
        let (a, b) = UnixStream::pair().unwrap();
        sock.insert_client_as_for_tests(a, trusted, false).unwrap();
        let conn = Connection::from_socket(b).unwrap();
        let q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut c = Self {
            conn,
            q,
            e: Events::default(),
        };
        c.until(sock, state, |e| {
            e.activation.is_some() && e.shm.is_some() && e.seat.is_some()
        });
        c
    }
    fn pump(&mut self, sock: &mut WaylandSocket, s: &mut CompositorState) {
        self.conn.flush().unwrap();
        sock.poll_clients(s).unwrap();
        if let Some(g) = self.q.prepare_read() {
            let _ = g.read();
        }
        self.q.dispatch_pending(&mut self.e).unwrap();
    }
    fn until(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        ready: impl Fn(&Events) -> bool,
    ) {
        let start = Instant::now();
        while !ready(&self.e) {
            self.pump(sock, s);
            assert!(start.elapsed() < Duration::from_secs(5), "client deadline");
        }
    }
    fn top(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        app: &str,
    ) -> wl_surface::WlSurface {
        let q = self.q.handle();
        let surface = self.e.compositor.as_ref().unwrap().create_surface(&q, ());
        self.role(sock, s, &surface, app);
        surface
    }
    fn role(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        surface: &wl_surface::WlSurface,
        app: &str,
    ) {
        let q = self.q.handle();
        let xs = self.e.wm.as_ref().unwrap().get_xdg_surface(surface, &q, ());
        let top = xs.get_toplevel(&q, ());
        top.set_app_id(app.into());
        let before = self.e.configured;
        surface.commit();
        self.until(sock, s, |e| e.configured > before);
    }
    fn attach(&mut self, surface: &wl_surface::WlSurface, width: i32, height: i32) {
        let q = self.q.handle();
        let file = tempfile::tempfile().unwrap();
        (&file)
            .write_all(&[20, 40, 80, 255].repeat((width * height) as usize))
            .unwrap();
        let pool =
            self.e
                .shm
                .as_ref()
                .unwrap()
                .create_pool(file.as_fd(), width * height * 4, &q, ());
        let buf = pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &q,
            (),
        );
        surface.attach(Some(&buf), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
    }
    fn map(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        surface: &wl_surface::WlSurface,
        app: &str,
    ) -> WindowId {
        self.attach(surface, 200, 160);
        let start = Instant::now();
        while !s.windows.values().any(|w| {
            w.app_id == app
                && w.client_pixels
                    .as_ref()
                    .is_some_and(|p| p.width == 200 && p.height == 160 && !p.pixels.is_empty())
        }) {
            self.pump(sock, s);
            assert!(start.elapsed() < Duration::from_secs(5));
        }
        s.windows.values().find(|w| w.app_id == app).unwrap().id
    }
    fn token(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        serial: Option<u32>,
        app: Option<&str>,
    ) -> String {
        self.e.token = None;
        let t = self
            .e
            .activation
            .as_ref()
            .unwrap()
            .get_activation_token(&self.q.handle(), ());
        if let Some(serial) = serial {
            t.set_serial(serial, self.e.seat.as_ref().unwrap());
        }
        if let Some(app) = app {
            t.set_app_id(app.into());
        }
        t.commit();
        self.until(sock, s, |e| e.token.is_some());
        t.destroy();
        self.e.token.take().unwrap()
    }
    fn activate(
        &mut self,
        sock: &mut WaylandSocket,
        s: &mut CompositorState,
        token: &str,
        surface: &wl_surface::WlSurface,
    ) {
        self.e
            .activation
            .as_ref()
            .unwrap()
            .activate(token.into(), surface);
        self.pump(sock, s);
    }
}
#[test]
fn bl431_wire_focus_attention_input_authority_replay_and_first_map_feedback() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", temp.path());
    let cfg = OutputConfig::default();
    let mut s = CompositorState::new(cfg.clone());
    let mut sock = WaylandSocket::bind_with_output(&cfg).unwrap();
    let mut app = Client::new(&mut sock, &mut s, false);
    let a = app.top(&mut sock, &mut s, "bl431.a");
    let aw = app.map(&mut sock, &mut s, &a, "bl431.a");
    let b = app.top(&mut sock, &mut s, "bl431.b");
    let bw = app.map(&mut sock, &mut s, &b, "bl431.b");
    assert_eq!(
        s.focused_window,
        Some(bw),
        "ordinary first-map focus is retained"
    );
    let denied = app.token(&mut sock, &mut s, None, Some("bl431.b")); // advisory focused app id must not grant authority
    app.activate(&mut sock, &mut s, &denied, &a);
    assert_eq!(s.focused_window, Some(bw));
    assert!(s.windows[&aw].demands_attention);
    sock.sync_window_list(&s);
    let apps: Vec<String> = serde_json::from_slice(
        &std::fs::read(temp.path().join("sankasi/attention-apps.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(apps, vec!["bl431.a"]);
    windows::set_focus(&mut s, Some(aw));
    sock.sync_window_list(&s);
    assert!(!s.windows[&aw].demands_attention);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("sankasi/attention-apps.json")).unwrap(),
        "[]"
    );
    // A real button serial grants exactly one token to its recipient.
    let g = s.windows[&aw].geometry;
    sock.send_pointer_button(
        272,
        true,
        g.x as f64 + 50.,
        g.y as f64 + 80.,
        Some(aw),
        &mut s,
    );
    app.until(&mut sock, &mut s, |e| e.serial.is_some());
    let serial = app.e.serial.unwrap();
    let mut other = Client::new(&mut sock, &mut s, false);
    let o = other.top(&mut sock, &mut s, "bl431.other");
    let ow = other.map(&mut sock, &mut s, &o, "bl431.other");
    windows::activate(&mut s, aw);
    let stolen = other.token(&mut sock, &mut s, Some(serial), None);
    other.activate(&mut sock, &mut s, &stolen, &o);
    assert_eq!(s.focused_window, Some(aw));
    assert!(s.windows[&ow].demands_attention);
    let valid = app.token(&mut sock, &mut s, Some(serial), None);
    app.activate(&mut sock, &mut s, &valid, &b);
    assert_eq!(s.focused_window, Some(bw));
    assert!(!s.windows[&bw].demands_attention);
    windows::activate(&mut s, aw);
    app.activate(&mut sock, &mut s, &valid, &b);
    assert_eq!(s.focused_window, Some(aw), "token replay cannot focus");
    let reused = app.token(&mut sock, &mut s, Some(serial), None);
    app.activate(&mut sock, &mut s, &reused, &b);
    assert_eq!(s.focused_window, Some(aw));
    assert!(s.windows[&bw].demands_attention);
    sock.send_keyboard_key(30, true, Some(aw), &mut s);
    app.until(&mut sock, &mut s, |e| e.key_serial.is_some());
    let key_token = app.token(&mut sock, &mut s, app.e.key_serial, None);
    app.activate(&mut sock, &mut s, &key_token, &b);
    assert_eq!(
        s.focused_window,
        Some(bw),
        "real keyboard input grants activation"
    );
    windows::activate(&mut s, aw);
    // Denied activation before its first buffer must survive the pending-map boundary.
    let c = app.top(&mut sock, &mut s, "bl431.c");
    let denied = app.token(&mut sock, &mut s, None, None);
    app.activate(&mut sock, &mut s, &denied, &c);
    let cw = app.map(&mut sock, &mut s, &c, "bl431.c");
    assert_eq!(s.focused_window, Some(aw));
    assert!(s.windows[&cw].demands_attention);
    let before_role = app
        .e
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&app.q.handle(), ());
    let denied = app.token(&mut sock, &mut s, None, None);
    app.activate(&mut sock, &mut s, &denied, &before_role);
    app.role(&mut sock, &mut s, &before_role, "bl431.before-role");
    let rw = app.map(&mut sock, &mut s, &before_role, "bl431.before-role");
    assert_eq!(
        s.focused_window,
        Some(aw),
        "denial survives activation before role creation"
    );
    assert!(s.windows[&rw].demands_attention);
    // A token issued to the trusted bar transfers to an app, before its first map.
    let mut bar = Client::new(&mut sock, &mut s, true);
    let token = bar.token(&mut sock, &mut s, None, Some("bl431.launched"));
    assert!(startup_feedback::is_busy());
    let unrelated = app.top(&mut sock, &mut s, "bl431.unrelated");
    app.map(&mut sock, &mut s, &unrelated, "bl431.unrelated");
    assert!(
        startup_feedback::is_busy(),
        "unrelated map preserves the named launch wait"
    );
    let d = app.top(&mut sock, &mut s, "bl431.launched");
    app.activate(&mut sock, &mut s, &token, &d);
    assert!(
        startup_feedback::is_busy(),
        "configure/activation alone do not end feedback"
    );
    let previous = s.focused_window;
    app.attach(&d, 1, 1);
    let start = Instant::now();
    while !s.windows.values().any(|w| {
        w.app_id == "bl431.launched"
            && w.client_pixels
                .as_ref()
                .is_some_and(|p| p.width == 1 && !p.pixels.is_empty())
    }) {
        app.pump(&mut sock, &mut s);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    assert_eq!(
        s.focused_window, previous,
        "invisible helper is not the launched window"
    );
    assert!(
        startup_feedback::is_busy(),
        "1x1 helper must not complete launch feedback"
    );
    let dw = app.map(&mut sock, &mut s, &d, "bl431.launched");
    assert_eq!(s.focused_window, Some(dw));
    assert!(!s.windows[&dw].demands_attention);
    assert!(
        !startup_feedback::is_busy(),
        "first matching SHM buffer ends feedback"
    );
    let token = bar.token(&mut sock, &mut s, None, None);
    assert!(startup_feedback::is_busy());
    app.activate(&mut sock, &mut s, &token, &a);
    assert_eq!(s.focused_window, Some(aw));
    assert!(
        !startup_feedback::is_busy(),
        "existing window activation ends feedback"
    );
    // Both an unused token and a decision waiting for the first buffer expire.
    let before_map = app.top(&mut sock, &mut s, "bl431.expired");
    let queued = bar.token(&mut sock, &mut s, None, None);
    app.activate(&mut sock, &mut s, &queued, &before_map);
    let expired = bar.token(&mut sock, &mut s, None, None);
    std::thread::sleep(Duration::from_millis(5050));
    app.activate(&mut sock, &mut s, &expired, &b);
    assert_eq!(s.focused_window, Some(aw));
    assert!(s.windows[&bw].demands_attention);
    let ew = app.map(&mut sock, &mut s, &before_map, "bl431.expired");
    assert_eq!(s.focused_window, Some(aw));
    assert!(s.windows[&ew].demands_attention);
    assert!(!startup_feedback::is_busy());
}
