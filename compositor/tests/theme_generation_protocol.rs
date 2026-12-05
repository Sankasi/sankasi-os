//! Theme generations over a real Wayland connection (docs/design/theme-generation.md): a client that takes part is told each generation, the
//! compositor holds its look until the client acks, a silent client costs one frame, a client that never binds is not waited for.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig},
    theme_gen::{self, Outcome},
    wayland_socket::WaylandSocket,
};
use std::{
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
use wayland_client::{
    protocol::{wl_callback, wl_registry},
    Connection, Dispatch, QueueHandle,
};

mod proto {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-theme-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-theme-v1.xml");
}
use proto::{sankasi_theme_manager_v1::SankasiThemeManagerV1, sankasi_theme_v1::{self as theme, SankasiThemeV1}};

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn set(runtime: &std::path::Path) -> Self {
        let keys = ["XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU"];
        let saved = Self(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("XDG_RUNTIME_DIR", runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        saved
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

#[derive(Default)]
struct Client {
    manager: Option<SankasiThemeManagerV1>,
    theme: Option<SankasiThemeV1>,
    events: Vec<(u32, String)>,
    done: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            if interface == "sankasi_theme_manager_v1" {
                s.manager = Some(r.bind(name, version.min(1), q, ()));
            }
        }
    }
}
impl Dispatch<SankasiThemeManagerV1, ()> for Client {
    fn event(_: &mut Self, _: &SankasiThemeManagerV1, _: proto::sankasi_theme_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<SankasiThemeV1, ()> for Client {
    fn event(s: &mut Self, _: &SankasiThemeV1, e: theme::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let theme::Event::Generation { generation, hash } = e;
        s.events.push((generation, hash));
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(s: &mut Self, _: &wl_callback::WlCallback, _: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        s.done = true;
    }
}

fn roundtrip(socket: &mut WaylandSocket, state: &mut CompositorState, c: &Connection, q: &mut wayland_client::EventQueue<Client>, client: &mut Client) {
    for _ in 0..2 {
        client.done = false;
        c.display().sync(&q.handle(), ());
        let end = Instant::now() + Duration::from_secs(5);
        while !client.done {
            c.flush().unwrap();
            socket.poll_clients(state).unwrap();
            if let Some(read) = q.prepare_read() {
                let _ = read.read();
            }
            q.dispatch_pending(client).unwrap();
            assert!(Instant::now() < end, "the client stopped hearing the compositor");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Rig {
    _serial: std::sync::MutexGuard<'static, ()>,
    state: CompositorState,
    socket: WaylandSocket,
    conn: Connection,
    queue: wayland_client::EventQueue<Client>,
    client: Client,
    _env: Environment,
    _runtime: tempfile::TempDir,
}

fn rig(bind: bool) -> Rig {
    let serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let runtime = tempfile::tempdir().unwrap();
    let env = Environment::set(runtime.path());
    let config = OutputConfig { name: "eDP-1".into(), physical_size: (640, 480), scale: 1., ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_from_start();
    let (server, peer) = UnixStream::pair().unwrap();
    socket.insert_trusted(server).unwrap();
    let conn = Connection::from_socket(peer).unwrap();
    let mut queue = conn.new_event_queue();
    conn.display().get_registry(&queue.handle(), ());
    let mut client = Client::default();
    roundtrip(&mut socket, &mut state, &conn, &mut queue, &mut client);
    if bind {
        let m = client.manager.clone().expect("the compositor offers sankasi_theme_manager_v1");
        client.theme = Some(m.get_theme(&queue.handle(), ()));
        roundtrip(&mut socket, &mut state, &conn, &mut queue, &mut client);
    }
    Rig { _serial: serial, state, socket, conn, queue, client, _env: env, _runtime: runtime }
}

impl Rig {
    fn step(&mut self, hash: &str, trigger: bool, at: Instant) -> Outcome {
        self.socket.theme_step(&mut self.state.theme_gen, hash, trigger, at, theme_gen::frame_interval(60))
    }
    fn hear(&mut self) {
        roundtrip(&mut self.socket, &mut self.state, &self.conn, &mut self.queue, &mut self.client);
    }
}

#[test]
fn a_taking_part_client_is_told_each_generation_the_look_is_held_until_it_acks_and_then_released_in_one_pass() {
    let mut r = rig(true);
    let t0 = Instant::now();
    assert_eq!(r.step("look-a", true, t0), Outcome::Unchanged, "the first look");
    assert_eq!(r.client.events.last().map(|e| e.0), Some(0), "told the current generation on binding");
    // the look changes: told generation 1 with the new hash, and the compositor's own look waits
    let out = r.step("look-b", true, t0);
    assert_eq!(out, Outcome::Announced { generation: 1, told: 1 });
    assert!(!out.apply() && theme_gen::holding(&r.state.theme_gen));
    r.hear();
    assert_eq!(r.client.events.last(), Some(&(1, "look-b".to_string())));
    assert!(matches!(r.step("", false, t0), Outcome::Holding { generation: 1, waiting: 1 }), "held while the client has not acked");
    // the client draws its frame and acks
    r.client.theme.as_ref().unwrap().ack(1);
    r.conn.flush().unwrap();
    for _ in 0..5 {
        r.socket.poll_clients(&mut r.state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    let out = r.step("", false, t0);
    assert_eq!(out, Outcome::Released { generation: 1, timed_out: false, waiting: 0 });
    assert!(out.apply() && !theme_gen::holding(&r.state.theme_gen));
    assert_eq!(r.state.theme_gen.applied_hash.as_deref(), Some("look-b"));
}

#[test]
fn a_silent_client_costs_one_frame_after_the_first_callback_and_no_more() {
    let mut r = rig(true);
    let t0 = Instant::now();
    r.step("a", true, t0);
    r.step("b", true, t0);
    let frame = theme_gen::frame_interval(60);
    // before the callbacks went out the clock has not started: still held however late
    assert!(matches!(r.step("", false, t0 + frame * 10), Outcome::Holding { .. }));
    theme_gen::callbacks_sent(&mut r.state.theme_gen, t0);
    assert!(matches!(r.step("", false, t0 + frame / 2), Outcome::Holding { .. }), "half a frame after the callback: still held");
    let out = r.step("", false, t0 + frame);
    assert_eq!(out, Outcome::Released { generation: 1, timed_out: true, waiting: 1 }, "one frame after it: applied, the late client named by count");
    assert!(!theme_gen::holding(&r.state.theme_gen));
}

#[test]
fn a_client_that_never_binds_is_not_waited_for() {
    let mut r = rig(false);
    let t0 = Instant::now();
    r.step("a", true, t0);
    let out = r.step("b", true, t0);
    assert_eq!(out, Outcome::ApplyNow, "nobody takes part: the look applies at once, as before generations");
    assert!(!theme_gen::holding(&r.state.theme_gen));
}

#[test]
fn a_newer_change_while_held_is_announced_and_the_older_ack_does_not_release_it() {
    let mut r = rig(true);
    let t0 = Instant::now();
    r.step("a", true, t0);
    r.step("b", true, t0);
    assert_eq!(r.step("c", true, t0), Outcome::Announced { generation: 2, told: 1 });
    r.client.theme.as_ref().unwrap().ack(1);
    r.conn.flush().unwrap();
    for _ in 0..5 {
        r.socket.poll_clients(&mut r.state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(r.step("", false, t0), Outcome::Holding { generation: 2, waiting: 1 }), "an ack of generation 1 is not an ack of 2");
    r.client.theme.as_ref().unwrap().ack(2);
    r.conn.flush().unwrap();
    for _ in 0..5 {
        r.socket.poll_clients(&mut r.state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(r.step("", false, t0), Outcome::Released { generation: 2, timed_out: false, .. }));
    assert_eq!(r.state.theme_gen.applied_hash.as_deref(), Some("c"));
}
