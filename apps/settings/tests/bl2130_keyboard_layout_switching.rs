//! BL2130 (settings/tests, P1): real Keyboard-pane layout switching. A French layout is added the way the Keyboard pane's Add control adds it
//! (the real `sankasi-settings --apply keyboard-add:fr`, which writes desktop.json through the same desktop_config call), Super+Space
//! switches to it through the seat's real key path, and the compositor's real keymap changes: a physical key (the one that is `a` on the
//! US layout) is delivered to a real Wayland client, whose own xkb state, built from the keymap the compositor sent it, makes `q` of it
//! (AZERTY); switching back makes `a` again. The layout indicator follows each time: the compositor's switch message (HUD) and the active
//! layout desktop.json carries, where the top bar's indicator and Settings read it.
use sankasi_compositor::{
    input::{flush_layout_switch, CollectedEvent, InputSeat},
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
};
use std::{
    io::{Read, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    process::Command,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_compositor, wl_keyboard, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Events {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    configured: usize,
    /// the client's own xkb state, built from the keymap the compositor sent (the latest one)
    keymap: Option<xkbcommon::xkb::Keymap>,
    keymaps_received: usize,
    /// what each pressed key made of itself through that keymap
    typed: Vec<String>,
    keys_seen: usize,
    entered: usize,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Events {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => {
                    let seat: wl_seat::WlSeat = r.bind(name, 5, q, ());
                    seat.get_keyboard(q, ());
                    s.seat = Some(seat);
                }
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Events {
    fn event(_: &mut Self, w: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            w.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Events {
    fn event(s: &mut Self, x: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            s.configured += 1;
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Events {
    fn event(s: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Keymap { fd, size, .. } => {
                let mut text = String::new();
                let mut file = std::fs::File::from(fd);
                std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0)).unwrap();
                file.read_to_string(&mut text).unwrap();
                // the keymap text is NUL terminated
                let text = text.trim_end_matches('\0').to_string();
                assert!(size as usize >= text.len());
                let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
                s.keymap = xkbcommon::xkb::Keymap::new_from_string(&ctx, text, xkbcommon::xkb::KEYMAP_FORMAT_TEXT_V1, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS);
                s.keymaps_received += 1;
            }
            wl_keyboard::Event::Enter { .. } => s.entered += 1,
            wl_keyboard::Event::Key { key, state: WEnum::Value(wl_keyboard::KeyState::Pressed), .. } => {
                s.keys_seen += 1;
                if let Some(km) = &s.keymap {
                    let st = xkbcommon::xkb::State::new(km);
                    s.typed.push(st.key_get_utf8(xkbcommon::xkb::Keycode::new(key + 8)));
                }
            }
            _ => {}
        }
    }
}
delegate_noop!(Events: ignore wl_compositor::WlCompositor);
delegate_noop!(Events: ignore wl_shm::WlShm);
delegate_noop!(Events: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Events: ignore wl_buffer::WlBuffer);
delegate_noop!(Events: ignore wl_surface::WlSurface);
delegate_noop!(Events: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Events: ignore wl_seat::WlSeat);

struct Client {
    conn: Connection,
    q: EventQueue<Events>,
    e: Events,
}
impl Client {
    fn new(sock: &mut WaylandSocket, state: &mut CompositorState) -> Self {
        let (a, b) = UnixStream::pair().unwrap();
        sock.insert_client_as_for_tests(a, false, false).unwrap();
        let conn = Connection::from_socket(b).unwrap();
        let q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut c = Self { conn, q, e: Events::default() };
        c.until(sock, state, |e| e.shm.is_some() && e.seat.is_some() && e.wm.is_some());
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
    fn until(&mut self, sock: &mut WaylandSocket, s: &mut CompositorState, ready: impl Fn(&Events) -> bool) {
        let start = Instant::now();
        while !ready(&self.e) {
            self.pump(sock, s);
            assert!(start.elapsed() < Duration::from_secs(8), "client deadline: shm {} seat {} wm {} compositor {} configured {} keymaps {} typed {:?} keys {} entered {} keymap_ok {}", self.e.shm.is_some(), self.e.seat.is_some(), self.e.wm.is_some(), self.e.compositor.is_some(), self.e.configured, self.e.keymaps_received, self.e.typed, self.e.keys_seen, self.e.entered, self.e.keymap.is_some());
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    /// Map a 200x160 window and return its id.
    fn map(&mut self, sock: &mut WaylandSocket, s: &mut CompositorState, app: &str) -> WindowId {
        let q = self.q.handle();
        let surface = self.e.compositor.as_ref().unwrap().create_surface(&q, ());
        let xs = self.e.wm.as_ref().unwrap().get_xdg_surface(&surface, &q, ());
        let top = xs.get_toplevel(&q, ());
        top.set_app_id(app.into());
        let before = self.e.configured;
        surface.commit();
        self.until(sock, s, |e| e.configured > before);
        let (w, h) = (200i32, 160i32);
        let file = tempfile::tempfile().unwrap();
        (&file).write_all(&[20, 40, 80, 255].repeat((w * h) as usize)).unwrap();
        let pool = self.e.shm.as_ref().unwrap().create_pool(file.as_fd(), w * h * 4, &q, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &q, ());
        surface.attach(Some(&buf), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        let start = Instant::now();
        loop {
            self.pump(sock, s);
            if let Some((id, _)) = s.windows.iter().find(|(_, win)| win.app_id == app) {
                return *id;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "the window mapped");
        }
    }
}

const SUPER: u32 = 125;
const SHIFT: u32 = 42;
const SPACE: u32 = 57;
/// The physical key that types `a` on the US layout (evdev KEY_A), `q` on AZERTY.
const KEY_A: u32 = 30;

fn key(keycode: u32, pressed: bool) -> CollectedEvent {
    CollectedEvent::KeyboardKey { keycode, pressed }
}

fn chord(seat: &mut InputSeat, state: &mut CompositorState, shift: bool) {
    seat.device_events(vec![key(SUPER, true)], state);
    if shift {
        seat.device_events(vec![key(SHIFT, true)], state);
    }
    seat.device_events(vec![key(SPACE, true)], state);
    seat.device_events(vec![key(SPACE, false)], state);
    if shift {
        seat.device_events(vec![key(SHIFT, false)], state);
    }
    seat.device_events(vec![key(SUPER, false)], state);
}

/// What the real Settings binary does for the pane's control: `sankasi-settings --apply <spec>` against this config directory.
fn settings_apply(config: &std::path::Path, spec: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_sankasi-settings")).env("HOME", config).env("XDG_CONFIG_HOME", config).args(["--apply", spec]).output().unwrap();
    assert!(out.status.success(), "sankasi-settings --apply {spec}: {}", String::from_utf8_lossy(&out.stderr));
}

fn active_layout_in_desktop_json(config: &std::path::Path) -> String {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config.join("sankasi/desktop.json")).unwrap()).unwrap();
    v["keyboard_layout"].as_str().unwrap_or("").to_string()
}

fn hud_layout_name(state: &CompositorState) -> Option<String> {
    match state.hud_osd.as_ref().map(|h| &h.kind) {
        Some(sankasi_compositor::state::HudKind::Layout(name)) => Some(name.clone()),
        _ => None,
    }
}

#[test]
fn bl2130_adding_a_french_layout_in_keyboard_and_switching_changes_the_real_keymap_and_the_indicator_follows() {
    let config = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", config.path());
    std::env::set_var("XDG_CONFIG_HOME", config.path());
    let output = OutputConfig { name: "BL2130".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut state = CompositorState::new(output.clone());
    let mut sock = WaylandSocket::bind_with_output(&output).unwrap();
    let mut client = Client::new(&mut sock, &mut state);
    let id = client.map(&mut sock, &mut state, "com.test.bl2130");
    state.focused_window = Some(id);
    let mut seat = InputSeat::new_test(1280, 720);
    seat.follow_desktop_layouts();
    client.until(&mut sock, &mut state, |e| e.keymaps_received >= 1);

    // a physical key as the client's own xkb state, from the keymap the compositor sent it, makes of it
    let press = |sock: &mut WaylandSocket, state: &mut CompositorState, client: &mut Client| -> String {
        let before = client.e.typed.len();
        sock.send_keyboard_key(KEY_A, true, Some(id), state);
        sock.send_keyboard_key(KEY_A, false, Some(id), state);
        client.until(sock, state, |e| e.typed.len() > before);
        client.e.typed.last().unwrap().clone()
    };
    assert_eq!(press(&mut sock, &mut state, &mut client), "a", "the US layout: the physical A key types a");

    // adding a second layout in Keyboard (written to desktop.json by the real Settings)
    settings_apply(config.path(), "keyboard-add:fr");
    let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config.path().join("sankasi/desktop.json")).unwrap()).unwrap();
    assert_eq!(cfg["keyboard_layouts"], serde_json::json!(["us", "fr"]), "the pane enabled French next to US");

    // Super+Space: the seat switches its keymap and the layout is delivered to the client in the same pass, written for the bar
    let keymaps = client.e.keymaps_received;
    chord(&mut seat, &mut state, false);
    assert_eq!(seat.keymap.layout(), "fr", "the seat's keymap is French");
    assert_eq!(hud_layout_name(&state).as_deref(), Some("French"), "the layout message names French");
    flush_layout_switch(&mut state, |l| {
        sock.set_keyboard_layout(l);
    });
    assert_eq!(active_layout_in_desktop_json(config.path()), "fr", "the active layout the bar's indicator reads follows");
    client.until(&mut sock, &mut state, |e| e.keymaps_received > keymaps);
    assert_eq!(press(&mut sock, &mut state, &mut client), "q", "the French layout: the same physical key types q");

    // back: Super+Shift+Space
    let keymaps = client.e.keymaps_received;
    chord(&mut seat, &mut state, true);
    assert_eq!(seat.keymap.layout(), "us");
    assert_eq!(hud_layout_name(&state).as_deref(), Some("English (US)"), "the layout message names the US layout again");
    flush_layout_switch(&mut state, |l| {
        sock.set_keyboard_layout(l);
    });
    assert_eq!(active_layout_in_desktop_json(config.path()), "us", "and the indicator's source says us");
    client.until(&mut sock, &mut state, |e| e.keymaps_received > keymaps);
    assert_eq!(press(&mut sock, &mut state, &mut client), "a", "back on US the key types a again");
}
