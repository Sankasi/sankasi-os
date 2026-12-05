//! BL553: real, untrusted tablet-v2 clients observe native tool samples.
use super::server;
use crate::{
    input::{CollectedEvent as Input, InputSeat},
    state::{
        CompositorState, OutputConfig, Rect, SessionLockState, TabletDeviceInfo, TabletToolInfo,
        WindowId,
    },
};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop, event_created_child,
    protocol::{wl_buffer, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};
use wayland_protocols::{
    wp::tablet::zv2::client::{
        zwp_tablet_manager_v2 as manager, zwp_tablet_seat_v2 as tablet_seat,
        zwp_tablet_tool_v2 as tool, zwp_tablet_v2 as tablet,
    },
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};

#[derive(Debug, Clone, PartialEq)]
enum Wire {
    In,
    Out,
    Down,
    Up,
    Motion(f64, f64),
    Pressure(u32),
    Tilt(f64, f64),
    Button(u32, bool),
    Frame,
    Removed,
}
#[derive(Default, Clone, Debug)]
struct SeenTool {
    enter_serial: u32,
    serial: Option<u64>,
    kind: Option<u32>,
    caps: HashSet<u32>,
    events: Vec<Wire>,
}
#[derive(Default, Clone, Debug)]
struct Seen {
    tools: HashMap<u32, SeenTool>,
    tablet_names: Vec<String>,
    removed_tablets: usize,
}
impl Seen {
    fn events(&self) -> Vec<Wire> {
        self.tools.values().flat_map(|t| t.events.clone()).collect()
    }
    fn has(&self, wire: Wire) -> bool {
        self.events().contains(&wire)
    }
}
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    manager: Option<manager::ZwpTabletManagerV2>,
    objects: HashMap<u32, tool::ZwpTabletToolV2>,
    shapes: Option<wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    configured: bool,
    seen: Seen,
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
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => s.seat = Some(r.bind(name, version.min(5), q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wp_cursor_shape_manager_v1" => s.shapes = Some(r.bind(name, 1, q, ())),
                "zwp_tablet_manager_v2" => s.manager = Some(r.bind(name, 1, q, ())),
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
        surface: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<tablet_seat::ZwpTabletSeatV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &tablet_seat::ZwpTabletSeatV2,
        e: tablet_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let tablet_seat::Event::ToolAdded { id } = e {
            s.seen.tools.entry(id.id().protocol_id()).or_default();
            s.objects.insert(id.id().protocol_id(), id);
        }
    }
    event_created_child!(Client, tablet_seat::ZwpTabletSeatV2, [0 => (tablet::ZwpTabletV2, ()), 1 => (tool::ZwpTabletToolV2, ())]);
}
impl Dispatch<tablet::ZwpTabletV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &tablet::ZwpTabletV2,
        e: tablet::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            tablet::Event::Name { name } => s.seen.tablet_names.push(name),
            tablet::Event::Removed => s.seen.removed_tablets += 1,
            _ => {}
        }
    }
}
impl Dispatch<tool::ZwpTabletToolV2, ()> for Client {
    fn event(
        s: &mut Self,
        object: &tool::ZwpTabletToolV2,
        e: tool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let seen = s.seen.tools.entry(object.id().protocol_id()).or_default();
        let wire = match e {
            tool::Event::Type {
                tool_type: WEnum::Value(kind),
            } => {
                seen.kind = Some(kind as u32);
                None
            }
            tool::Event::Capability {
                capability: WEnum::Value(cap),
            } => {
                seen.caps.insert(cap as u32);
                None
            }
            tool::Event::HardwareSerial {
                hardware_serial_hi,
                hardware_serial_lo,
            } => {
                seen.serial = Some(((hardware_serial_hi as u64) << 32) | hardware_serial_lo as u64);
                None
            }
            tool::Event::ProximityIn { serial, .. } => {
                seen.enter_serial = serial;
                Some(Wire::In)
            }
            tool::Event::ProximityOut => Some(Wire::Out),
            tool::Event::Down { .. } => Some(Wire::Down),
            tool::Event::Up => Some(Wire::Up),
            tool::Event::Motion { x, y } => Some(Wire::Motion(x, y)),
            tool::Event::Pressure { pressure } => Some(Wire::Pressure(pressure)),
            tool::Event::Tilt { tilt_x, tilt_y } => Some(Wire::Tilt(tilt_x, tilt_y)),
            tool::Event::Button {
                button,
                state: WEnum::Value(state),
                ..
            } => Some(Wire::Button(button, state == tool::ButtonState::Pressed)),
            tool::Event::Frame { .. } => Some(Wire::Frame),
            tool::Event::Removed => Some(Wire::Removed),
            _ => None,
        };
        if let Some(wire) = wire {
            seen.events.push(wire);
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore manager::ZwpTabletManagerV2);
delegate_noop!(Client: ignore wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(Client: ignore wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);

enum Command {
    Snapshot(mpsc::Sender<Seen>),
    Cursor {
        serial: u32,
        named: bool,
        reply: mpsc::Sender<()>,
    },
    Quit,
}
struct Peer {
    commands: mpsc::Sender<Command>,
    ready: mpsc::Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
    shutdown: UnixStream,
}
impl Peer {
    fn new(server: &mut server::WaylandDisplay, app: &'static str) -> Self {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let shutdown = ours.try_clone().unwrap();
        server.insert_client_with(ours, false, false).unwrap();
        let (commands, receive) = mpsc::channel();
        let (ready_tx, ready) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let conn = Connection::from_socket(theirs).unwrap();
            let mut queue = conn.new_event_queue::<Client>();
            let qh = queue.handle();
            conn.display().get_registry(&qh, ());
            let mut client = Client::default();
            queue.roundtrip(&mut client).unwrap();
            let _tablet_seat = client
                .manager
                .as_ref()
                .expect("standard tablet-v2 global")
                .get_tablet_seat(client.seat.as_ref().unwrap(), &qh, ());
            let surface = client.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xdg = client
                .wm
                .as_ref()
                .unwrap()
                .get_xdg_surface(&surface, &qh, ());
            let top = xdg.get_toplevel(&qh, ());
            top.set_app_id(app.into());
            surface.commit();
            while !client.configured {
                queue.roundtrip(&mut client).unwrap();
            }
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(&[64, 128, 192, 255].repeat(200 * 160))
                .unwrap();
            let pool =
                client
                    .shm
                    .as_ref()
                    .unwrap()
                    .create_pool(file.as_fd(), 200 * 160 * 4, &qh, ());
            let buffer = pool.create_buffer(0, 200, 160, 800, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, 200, 160);
            surface.commit();
            queue.roundtrip(&mut client).unwrap();
            ready_tx.send(()).unwrap();
            while let Ok(command) = receive.recv() {
                match command {
                    Command::Snapshot(reply) => {
                        queue.roundtrip(&mut client).unwrap();
                        reply.send(client.seen.clone()).unwrap();
                    }
                    Command::Cursor {
                        serial,
                        named,
                        reply,
                    } => {
                        queue.roundtrip(&mut client).unwrap();
                        let pen = client
                            .objects
                            .values()
                            .next()
                            .expect("a tablet tool has been announced");
                        if named {
                            let device =
                                client
                                    .shapes
                                    .as_ref()
                                    .unwrap()
                                    .get_tablet_tool_v2(pen, &qh, ());
                            device.set_shape(serial, wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape::Crosshair);
                            device.destroy();
                        } else {
                            pen.set_cursor(serial, None, 0, 0);
                        }
                        queue.roundtrip(&mut client).unwrap();
                        reply.send(()).unwrap();
                    }
                    Command::Quit => break,
                }
            }
        });
        Self {
            commands,
            ready,
            thread: Some(thread),
            shutdown,
        }
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Quit);
        let _ = self.shutdown.shutdown(std::net::Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
struct Fixture {
    server: server::WaylandDisplay,
    state: CompositorState,
    input: InputSeat,
    peers: Vec<Peer>,
    ids: [WindowId; 2],
}
impl Fixture {
    fn new() -> Self {
        let config = OutputConfig {
            physical_size: (640, 480),
            ..Default::default()
        };
        let mut server = server::WaylandDisplay::new(&config).unwrap();
        let peers = vec![
            Peer::new(&mut server, "bl553-a"),
            Peer::new(&mut server, "bl553-b"),
        ];
        let mut fixture = Self {
            server,
            state: CompositorState::new(config),
            input: InputSeat::new_test(640, 480),
            peers,
            ids: [WindowId(0); 2],
        };
        fixture.state.display_modes.reduced_motion = true;
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut ready = [false; 2];
        while !ready.iter().all(|value| *value) {
            fixture.tick();
            for (index, peer) in fixture.peers.iter().enumerate() {
                if peer.ready.try_recv().is_ok() {
                    ready[index] = true;
                }
            }
            assert!(
                Instant::now() < deadline,
                "real tablet clients failed to map"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        for (index, app) in ["bl553-a", "bl553-b"].into_iter().enumerate() {
            let window = fixture
                .state
                .windows
                .values_mut()
                .find(|window| window.app_id == app)
                .unwrap();
            fixture.ids[index] = window.id;
            window.geometry = Rect {
                x: 40 + 260 * index as i32,
                y: 40,
                width: 200,
                height: 160,
            };
            window.chrome = false;
            window.maximized = false;
            window.ssd_radius = 0;
        }
        fixture.state.motion.active.clear();
        fixture
    }
    fn tick(&mut self) {
        self.input.process_events(&mut self.state).unwrap();
        self.server.dispatch_clients().unwrap();
        self.server.drain_pending_buffers(&mut self.state);
        let events = std::mem::take(&mut self.state.pending_tablet_events);
        let mut input = std::mem::take(&mut self.server.state.tablet_input);
        input.deliver(
            events,
            &self.state,
            &mut self.server.state,
            &self.server.display.handle(),
        );
        self.server.state.tablet_input = input;
        self.server.display.flush_clients().unwrap();
    }
    fn input(&mut self, events: Vec<Sample>) {
        let events = events
            .into_iter()
            .flat_map(|event| match event {
                Sample::Packet(kind, event) => vec![identity(kind), event],
                Sample::Native(event) => vec![event],
            })
            .collect();
        self.input.device_events(events, &mut self.state);
        self.tick();
        assert!(self.state.pending_tablet_events.is_empty());
    }
    fn seen(&mut self, index: usize) -> Seen {
        let (tx, rx) = mpsc::channel();
        self.peers[index]
            .commands
            .send(Command::Snapshot(tx))
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            self.tick();
            match rx.try_recv() {
                Ok(seen) => return seen,
                Err(mpsc::TryRecvError::Disconnected) => panic!("tablet client disconnected"),
                _ => {}
            }
            assert!(Instant::now() < until, "tablet client snapshot timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum TabletKind {
    Pen,
    Eraser,
}
enum Sample {
    Packet(TabletKind, Input),
    Native(Input),
}
fn identity(kind: TabletKind) -> Input {
    Input::TabletIdentity {
        device: TabletDeviceInfo {
            sysname: "bl553-fixture".into(),
            name: "BL553 test tablet".into(),
            vendor: 1,
            product: 2,
            syspath: None,
        },
        tool: TabletToolInfo {
            kind: Some(if kind == TabletKind::Pen {
                input::event::tablet_tool::TabletToolType::Pen
            } else {
                input::event::tablet_tool::TabletToolType::Eraser
            }),
            serial: if kind == TabletKind::Pen {
                0x1122_3344_5566_7788
            } else {
                2
            },
            hardware_id: 1,
            pressure: true,
            tilt: true,
            distance: true,
            rotation: false,
            slider: false,
            wheel: false,
        },
    }
}
fn packet(kind: TabletKind, event: Input) -> Sample {
    Sample::Packet(kind, event)
}

fn proximity(inside: bool) -> Input {
    Input::TabletToolProximity {
        x: 100.5,
        y: 120.0,
        in_proximity: inside,
        pressure: 0.25,
        tilt_x: 30.0,
        tilt_y: -20.0,
        rotation: 45.0,
        slider: 0.1,
        distance: 0.5,
    }
}
fn axis(x: f64, pressure: f64) -> Input {
    Input::TabletToolAxis {
        x,
        y: 120.0,
        pressure,
        tilt_x: 30.0,
        tilt_y: -20.0,
        rotation: 45.0,
        slider: 0.1,
        distance: 0.5,
    }
}
fn tip(x: f64, down: bool) -> Input {
    Input::TabletToolTip {
        x,
        y: 120.0,
        tip_down: down,
        pressure: if down { 0.75 } else { 0.0 },
        tilt_x: 30.0,
        tilt_y: -20.0,
        rotation: 45.0,
        slider: 0.1,
    }
}

#[test]
fn bl553_real_tablet_clients_receive_pressure_tilt_grabs_and_eraser_identity() {
    let _cursor = crate::seat::themed::test_guard();
    let mut f = Fixture::new();
    f.input(vec![packet(TabletKind::Pen, proximity(true))]);
    let a = f.seen(0);
    let b = f.seen(1);
    assert_eq!(a.tablet_names, vec!["BL553 test tablet"]);
    assert!(a.has(Wire::In));
    assert!(a.has(Wire::Motion(60.5, 80.0)));
    assert!(a.has(Wire::Pressure(16384)));
    assert!(a.has(Wire::Tilt(30.0, -20.0)));
    let pen = a.tools.values().next().unwrap();
    assert_eq!(pen.kind, Some(tool::Type::Pen as u32));
    assert_eq!(pen.serial, Some(0x1122_3344_5566_7788));
    assert!(
        pen.caps.contains(&(tool::Capability::Pressure as u32))
            && pen.caps.contains(&(tool::Capability::Tilt as u32))
    );
    assert!(
        !b.has(Wire::In) && !b.has(Wire::Pressure(16384)),
        "unfocused clients receive description but no samples"
    );
    f.input(vec![
        packet(TabletKind::Pen, tip(100.5, true)),
        packet(TabletKind::Pen, axis(350.0, 0.75)),
    ]);
    let a = f.seen(0);
    let b = f.seen(1);
    assert!(a.has(Wire::Down));
    assert!(a.has(Wire::Pressure(49151)));
    assert!(a.has(Wire::Motion(310.0, 80.0)));
    assert!(!a.has(Wire::Out));
    assert!(
        !b.has(Wire::In),
        "contact pins the tool to its original drawing surface"
    );
    f.input(vec![
        packet(TabletKind::Pen, tip(350.0, false)),
        packet(TabletKind::Pen, axis(350.0, 0.5)),
    ]);
    assert!(f.seen(0).has(Wire::Up));
    assert!(f.seen(0).has(Wire::Out));
    let b = f.seen(1);
    assert!(b.has(Wire::In));
    assert!(b.has(Wire::Motion(50.0, 80.0)));
    assert!(b.has(Wire::Pressure(32768)));
    f.input(vec![
        packet(TabletKind::Pen, proximity(false)),
        packet(TabletKind::Eraser, proximity(true)),
    ]);
    let a = f.seen(0);
    assert_eq!(a.tools.len(), 2);
    assert!(a.tools.values().any(
        |tool| tool.kind == Some(tool::Type::Eraser as u32) && tool.events.contains(&Wire::In)
    ));
    f.input(vec![Sample::Native(Input::TabletRemoved {
        sysname: "bl553-fixture".into(),
    })]);
    let a = f.seen(0);
    assert_eq!(a.removed_tablets, 1);
    assert!(a
        .tools
        .values()
        .all(|tool| tool.events.contains(&Wire::Removed)));
}

#[test]
fn bl553_lock_cancels_contact_and_drops_private_axes_then_hover_recovers() {
    let _cursor = crate::seat::themed::test_guard();
    let mut f = Fixture::new();
    f.input(vec![
        packet(TabletKind::Pen, proximity(true)),
        packet(TabletKind::Pen, tip(100.5, true)),
    ]);
    f.input(vec![packet(
        TabletKind::Pen,
        Input::TabletToolButton {
            button: 331,
            pressed: true,
        },
    )]);
    assert!(f.seen(0).has(Wire::Down));
    f.state.session_lock_state = SessionLockState::Locked;
    f.input(vec![packet(TabletKind::Pen, axis(100.5, 0.9))]);
    let seen = f.seen(0);
    assert!(
        seen.has(Wire::Button(331, true)) && seen.has(Wire::Button(331, false)),
        "privacy cancellation releases the barrel grab too"
    );
    assert!(seen.has(Wire::Up) && seen.has(Wire::Out));
    assert!(
        !seen.has(Wire::Pressure(58982)),
        "locked pressure samples never reach a drawing app"
    );
    let count = seen.events().len();
    f.tick();
    assert_eq!(f.seen(0).events().len(), count);
    f.state.session_lock_state = SessionLockState::Unlocked;
    f.input(vec![packet(TabletKind::Pen, axis(100.5, 0.5))]);
    assert!(
        f.seen(0).has(Wire::Pressure(32768)),
        "hover resumes without requiring device recreation"
    );
}

#[cfg(feature = "uinput-tests")]
#[path = "bl553_uinput_tests.rs"]
mod uinput;

#[test]
fn bl553_minimizing_a_drawing_app_releases_its_contact_without_another_sample() {
    let _cursor = crate::seat::themed::test_guard();
    let mut f = Fixture::new();
    f.input(vec![
        packet(TabletKind::Pen, proximity(true)),
        packet(TabletKind::Pen, tip(100.5, true)),
        packet(
            TabletKind::Pen,
            Input::TabletToolButton {
                button: 331,
                pressed: true,
            },
        ),
    ]);
    let before = f.seen(0);
    assert!(before.has(Wire::Down) && before.has(Wire::Button(331, true)));
    f.state.windows.get_mut(&f.ids[0]).unwrap().minimized = true;
    f.tick();
    let after = f.seen(0);
    assert!(after.has(Wire::Up) && after.has(Wire::Out));
    assert!(after.has(Wire::Button(331, false)));
    let count = after.events().len();
    f.tick();
    assert_eq!(f.seen(0).events().len(), count, "cancellation happens once");
    f.input(vec![packet(TabletKind::Pen, axis(100.5, 0.9))]);
    assert!(!f.seen(0).has(Wire::Pressure(58982)));
    assert!(!f.seen(1).has(Wire::Down));
}

#[test]
fn bl553_late_subscribers_observe_existing_tools_and_hot_unplug() {
    let _cursor = crate::seat::themed::test_guard();
    let mut f = Fixture::new();
    f.input(vec![packet(TabletKind::Pen, proximity(true))]);
    let late = Peer::new(&mut f.server, "bl553-late");
    f.peers.push(late);
    let until = Instant::now() + Duration::from_secs(10);
    while f.peers[2].ready.try_recv().is_err() {
        f.tick();
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    let seen = f.seen(2);
    assert_eq!(seen.tablet_names, vec!["BL553 test tablet"]);
    assert_eq!(seen.tools.len(), 1);
    assert!(
        !seen.has(Wire::In),
        "a late, unfocused app gets descriptions, not the active app's input"
    );
    f.input(vec![Sample::Native(Input::TabletRemoved {
        sysname: "bl553-fixture".into(),
    })]);
    for index in 0..3 {
        let seen = f.seen(index);
        assert_eq!(seen.removed_tablets, 1);
        assert!(seen.has(Wire::Removed));
    }
}

#[test]
fn bl553_tool_cursor_requires_current_client_and_proximity_serial() {
    let _cursor = crate::seat::themed::test_guard();
    crate::seat::themed::set_client_shape(crate::seat::themed::Shape::Default);
    let mut f = Fixture::new();
    f.input(vec![packet(TabletKind::Pen, proximity(true))]);
    let serial = f.seen(0).tools.values().next().unwrap().enter_serial;
    assert_ne!(serial, 0);
    for (index, request, named) in [
        (1, serial, false),
        (0, serial.wrapping_add(1), false),
        (0, serial, false),
        (0, serial, true),
    ] {
        let (tx, rx) = mpsc::channel();
        f.peers[index]
            .commands
            .send(Command::Cursor {
                serial: request,
                named,
                reply: tx,
            })
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while rx.try_recv().is_err() {
            f.tick();
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            crate::seat::themed::hidden(),
            index == 0 && request == serial && !named
        );
        if named {
            assert_eq!(crate::seat::themed::current_name(false), "crosshair");
        }
    }
    f.input(vec![Sample::Native(Input::TabletRemoved {
        sysname: "bl553-fixture".into(),
    })]);
    crate::seat::themed::set_client_shape(crate::seat::themed::Shape::Default);
}
