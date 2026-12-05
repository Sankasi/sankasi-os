//! BL523: actual power protocol and Settings display client, driven by the live ladder/input code.
use super::server::WaylandDisplay;
use crate::{
    input::{CollectedEvent, InputSeat},
    session::power_mgr::{self, IdleStages, PowerSink, PowerTimeouts},
    state::{CompositorState, OutputConfig},
};
use std::{
    collections::{HashMap, HashSet},
    os::unix::net::UnixStream,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_output, wl_registry},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols_wlr::output_power_management::v1::client::{
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::{self, Mode, ZwlrOutputPowerV1},
};

#[derive(Default)]
struct Client {
    manager: Option<ZwlrOutputPowerManagerV1>,
    outputs: Vec<wl_output::WlOutput>,
    powers: Vec<ZwlrOutputPowerV1>,
    modes: HashMap<usize, Vec<Mode>>,
    failed: HashSet<usize>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = e
        {
            match interface.as_str() {
                "wl_output" => s.outputs.push(r.bind(name, version.min(4), q, ())),
                "zwlr_output_power_manager_v1" => s.manager = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
delegate_noop!(Client: ignore wl_output::WlOutput);
delegate_noop!(Client: ignore ZwlrOutputPowerManagerV1);
impl Dispatch<ZwlrOutputPowerV1, usize> for Client {
    fn event(
        s: &mut Self,
        _: &ZwlrOutputPowerV1,
        e: zwlr_output_power_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            zwlr_output_power_v1::Event::Mode {
                mode: wayland_client::WEnum::Value(mode),
            } => s.modes.entry(*index).or_default().push(mode),
            zwlr_output_power_v1::Event::Failed => {
                s.failed.insert(*index);
            }
            _ => {}
        }
    }
}
struct Probe {
    client: Client,
    queue: EventQueue<Client>,
}
impl Probe {
    fn connect(connection: Connection) -> Self {
        let mut queue = connection.new_event_queue();
        let q = queue.handle();
        connection.display().get_registry(&q, ());
        let mut client = Client::default();
        queue.roundtrip(&mut client).unwrap();
        queue.roundtrip(&mut client).unwrap();
        let manager = client
            .manager
            .as_ref()
            .expect("real output-power global must be advertised");
        client.powers = client
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| manager.get_output_power(o, &q, i))
            .collect();
        queue.roundtrip(&mut client).unwrap();
        Self { client, queue }
    }
    fn refresh(&mut self) {
        self.queue.roundtrip(&mut self.client).unwrap();
    }
    fn last(&self) -> Vec<Mode> {
        (0..self.client.outputs.len())
            .map(|i| *self.client.modes[&i].last().unwrap())
            .collect()
    }
}
#[derive(Debug)]
struct Snapshot {
    off: usize,
    writes: Vec<(String, bool)>,
    input: u64,
    physical_input: u64,
    locked: bool,
}
enum Command {
    Advance(u64),
    Input(CollectedEvent),
    Config(String),
    Inhibit(bool),
    Fail(String),
    Lock,
    Remove(String),
    Connect(UnixStream),
    Snapshot(mpsc::Sender<Snapshot>),
    Stop,
}
struct Rig {
    tx: mpsc::Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(t) = self.worker.take() {
            t.join().unwrap();
        }
    }
}
struct Sink<'a> {
    state: &'a mut CompositorState,
    writes: &'a mut Vec<(String, bool)>,
    fail: &'a HashSet<String>,
}
impl PowerSink for Sink<'_> {
    fn screen(&mut self, on: bool) -> usize {
        power_mgr::set_output_power(self.state, None, on, |name, on| {
            self.writes.push((name.into(), on));
            !self.fail.contains(name)
        })
    }
    fn dim(&mut self, on: bool) {
        self.state.power_dim = if on { 0.5 } else { 1.0 };
    }
    fn lock(&mut self) {}
    fn suspend(&mut self) {}
    fn power_off(&mut self) {}
}
impl Rig {
    fn start(trusted: bool) -> (Self, Connection) {
        let (client, socket) = UnixStream::pair().unwrap();
        let (tx, rx) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        let worker = thread::spawn(move || {
            let output = OutputConfig {
                name: "DP-1".into(),
                physical_size: (800, 600),
                ..Default::default()
            };
            let mut state = CompositorState::new(output.clone());
            state.register_secondary_output(
                OutputConfig {
                    name: "DP-2".into(),
                    ..output.clone()
                },
                (800, 0),
            );
            let mut display = WaylandDisplay::new(&output).unwrap();
            display.add_output_global(&state.outputs[1].config, (800, 0));
            display.sync_output_management(&state);
            if trusted {
                display.insert_trusted_client(socket).unwrap();
            } else {
                display.insert_client(socket).unwrap();
            }
            let start = Instant::now();
            let mut now = start;
            let cfg:crate::config::platform_files::DesktopConfig=serde_json::from_str(r#"{"dim_timeout_secs":0,"dpms_timeout_secs":3,"idle_lock_timeout_secs":0,"suspend_timeout_secs":0}"#).unwrap();
            let mut power = IdleStages::new(PowerTimeouts::from_desktop(&cfg), now);
            let mut input = InputSeat::new_test(1600, 600);
            let mut writes = Vec::new();
            let mut fail = HashSet::new();
            ready.send(()).unwrap();
            loop {
                while let Ok(command) = rx.try_recv() {
                    match command {
                        Command::Stop => return,
                        Command::Advance(secs) => {
                            now = start + Duration::from_secs(secs);
                            power.tick(now);
                        }
                        Command::Input(event) => {
                            input.device_events(vec![event], &mut state);
                            power_mgr::input_activity(&mut power, &mut state, now, |name, on| {
                                writes.push((name.into(), on));
                                !fail.contains(name)
                            });
                        }
                        Command::Config(json) => {
                            let cfg = serde_json::from_str(&json).unwrap();
                            power.set_timeouts(PowerTimeouts::from_desktop(&cfg));
                            power.tick(now);
                        }
                        Command::Inhibit(on) => {
                            power.set_inhibited(on, now);
                            power.tick(now);
                        }
                        Command::Fail(name) => {
                            fail.insert(name);
                        }
                        Command::Lock => {
                            state.session_lock_state = crate::state::SessionLockState::Locked;
                        }
                        Command::Remove(name) => {
                            state.remove_output_by_name(&name);
                            display.remove_output_global(&name);
                        }
                        Command::Connect(socket) => {
                            display.insert_trusted_client(socket).unwrap();
                        }
                        Command::Snapshot(reply) => {
                            let _ = reply.send(Snapshot {
                                off: state.power_outputs_off,
                                writes: writes.clone(),
                                input: state.input_seq,
                                physical_input: state.physical_input_seq,
                                locked: crate::session::idle_lock::is_locked(&state),
                            });
                        }
                    }
                    let mut sink = Sink {
                        state: &mut state,
                        writes: &mut writes,
                        fail: &fail,
                    };
                    for event in power.drain() {
                        power_mgr::apply_event(event, false, &mut sink);
                    }
                    display.sync_output_management(&state);
                }
                display.dispatch_clients().unwrap();
                display
                    .state
                    .output_power_state
                    .apply_requests(&mut state, |name, on| {
                        writes.push((name.into(), on));
                        !fail.contains(name)
                    });
                display.display.flush_clients().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        });
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        (
            Self {
                tx,
                worker: Some(worker),
            },
            Connection::from_socket(client).unwrap(),
        )
    }
    fn send(&self, command: Command) {
        self.tx.send(command).unwrap();
        let _ = self.snapshot();
    }
    fn snapshot(&self) -> Snapshot {
        let (tx, rx) = mpsc::channel();
        self.tx.send(Command::Snapshot(tx)).unwrap();
        rx.recv_timeout(Duration::from_secs(3)).unwrap()
    }
    fn heads(&self) -> Vec<crate::output_management::settings_client::WlrHead> {
        let (client, socket) = UnixStream::pair().unwrap();
        self.send(Command::Connect(socket));
        crate::output_management::settings_client::OutputTransaction::from_connection(
            Connection::from_socket(client).unwrap(),
        )
        .unwrap()
        .heads()
    }
}
#[test]
fn bl523_real_protocol_reports_idle_off_and_keyboard_pointer_wake_without_disabling_layout() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    let before = rig.heads();
    rig.send(Command::Advance(2));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    rig.send(Command::Advance(3));
    p.refresh();
    assert_eq!(p.last(), [Mode::Off, Mode::Off]);
    assert_eq!(rig.snapshot().off, 2);
    let after = rig.heads();
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert!(b.enabled);
        assert_eq!(
            (&a.name, a.position, a.width, a.height, a.scale),
            (&b.name, b.position, b.width, b.height, b.scale)
        );
    }
    rig.send(Command::Input(CollectedEvent::KeyboardKey {
        keycode: 30,
        pressed: true,
    }));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    assert!(rig.snapshot().input > 0);
    rig.send(Command::Advance(6));
    p.refresh();
    assert_eq!(p.last(), [Mode::Off, Mode::Off]);
    rig.send(Command::Input(CollectedEvent::PointerMotion {
        dx: 1.0,
        dy: 0.0,
    }));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    assert_eq!(
        rig.snapshot().writes.len(),
        8,
        "exactly one hardware write per transition per connector"
    );
}
#[test]
fn bl523_never_reload_and_idle_inhibition_wake_and_keep_outputs_on() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    rig.send(Command::Advance(3));
    p.refresh();
    assert_eq!(p.last(), [Mode::Off, Mode::Off]);
    rig.send(Command::Config(r#"{"dim_timeout_secs":0,"dpms_timeout_secs":0,"idle_lock_timeout_secs":0,"suspend_timeout_secs":0}"#.into()));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    rig.send(Command::Advance(10));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    rig.send(Command::Config(r#"{"dim_timeout_secs":0,"dpms_timeout_secs":3,"idle_lock_timeout_secs":0,"suspend_timeout_secs":0}"#.into()));
    p.refresh();
    assert_eq!(p.last(), [Mode::Off, Mode::Off]);
    rig.send(Command::Inhibit(true));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    rig.send(Command::Advance(15));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
}
#[test]
fn bl523_protocol_requests_use_connector_identity_and_real_input_wakes_them() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    p.client.powers[1].set_mode(Mode::Off);
    p.refresh();
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::Off]);
    assert_eq!(rig.snapshot().writes, [("DP-2".into(), false)]);
    rig.send(Command::Input(CollectedEvent::PointerMotion {
        dx: 1.0,
        dy: 0.0,
    }));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
}
#[test]
fn bl523_failed_hardware_write_never_announces_a_false_power_change() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    rig.send(Command::Fail("DP-2".into()));
    p.client.powers[1].set_mode(Mode::Off);
    p.refresh();
    p.refresh();
    assert!(p.client.failed.contains(&1));
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    assert_eq!(rig.snapshot().off, 0);
    rig.send(Command::Advance(3));
    p.refresh();
    assert_eq!(
        p.client.modes[&1],
        [Mode::On],
        "failed controls receive no later mode events"
    );
}
#[test]
fn bl523_untrusted_clients_do_not_receive_output_power_control_global() {
    let (_rig, connection) = Rig::start(false);
    let mut queue = connection.new_event_queue();
    let mut client = Client::default();
    connection.display().get_registry(&queue.handle(), ());
    queue.roundtrip(&mut client).unwrap();
    assert!(client.manager.is_none());
}

#[test]
fn bl523_touch_wakes_the_display_without_unlocking_the_session() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    rig.send(Command::Lock);
    rig.send(Command::Advance(3));
    p.refresh();
    assert_eq!(p.last(), [Mode::Off, Mode::Off]);
    let before = rig.snapshot();
    rig.send(Command::Input(CollectedEvent::TouchDown {
        slot: 0,
        x: 0.5,
        y: 0.5,
        time: 1,
    }));
    p.refresh();
    assert_eq!(p.last(), [Mode::On, Mode::On]);
    assert!(rig.snapshot().physical_input > before.physical_input);
    assert_eq!(
        rig.snapshot().input,
        before.input,
        "blocked input remains outside application activity"
    );
    assert!(
        rig.snapshot().locked,
        "waking must not bypass the lock screen"
    );
}
#[test]
fn bl523_unplug_retires_power_control_and_drops_the_disconnected_power_state() {
    let (rig, connection) = Rig::start(true);
    let mut p = Probe::connect(connection);
    rig.send(Command::Advance(3));
    p.refresh();
    assert_eq!(rig.snapshot().off, 2);
    rig.send(Command::Remove("DP-2".into()));
    p.refresh();
    assert!(p.client.failed.contains(&1));
    assert_eq!(rig.snapshot().off, 1);
    let heads = rig.heads();
    assert_eq!(heads.len(), 1);
    assert!(heads[0].enabled);
    let before = p.client.modes[&1].len();
    rig.send(Command::Input(CollectedEvent::PointerMotion {
        dx: 1.0,
        dy: 0.0,
    }));
    p.refresh();
    assert_eq!(p.client.modes[&0].last(), Some(&Mode::On));
    assert_eq!(
        p.client.modes[&1].len(),
        before,
        "retired controls receive no ghost wake event"
    );
}
