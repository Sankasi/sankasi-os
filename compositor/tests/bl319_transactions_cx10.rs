//! BL319: real standard-protocol transactions, including test-only and rejected applies.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    output_management,
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::{
    os::unix::net::UnixStream,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::protocol::wl_registry;
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1 as config_head, zwlr_output_configuration_v1 as config,
    zwlr_output_head_v1 as head, zwlr_output_manager_v1 as manager, zwlr_output_mode_v1 as mode,
};
struct Environment {
    previous: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _dir: tempfile::TempDir,
}
impl Environment {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut previous = Vec::new();
        for (key, value) in [
            ("HOME", dir.path().as_os_str()),
            ("XDG_CONFIG_HOME", dir.path().as_os_str()),
            ("XDG_RUNTIME_DIR", dir.path().as_os_str()),
            ("SANKASI_NO_XWAYLAND", std::ffi::OsStr::new("1")),
        ] {
            previous.push((key, sankasi_env::var_os(key)));
            std::env::set_var(key, value);
        }
        Self {
            previous,
            _dir: dir,
        }
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.previous {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
#[derive(Default)]
struct Client {
    manager: Option<manager::ZwlrOutputManagerV1>,
    heads: Vec<Head>,
    serial: u32,
    succeeded: bool,
    failed: bool,
    cancelled: bool,
}
struct Head {
    proxy: head::ZwlrOutputHeadV1,
    name: String,
    position: (i32, i32),
    scale: f64,
    mode: Option<mode::ZwlrOutputModeV1>,
    size: (i32, i32),
    refresh: i32,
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
            if interface == "zwlr_output_manager_v1" {
                s.manager = Some(r.bind(name, version.min(4), q, ()));
            }
        }
    }
}
impl Dispatch<manager::ZwlrOutputManagerV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &manager::ZwlrOutputManagerV1,
        e: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            manager::Event::Head { head } => s.heads.push(Head {
                proxy: head,
                name: String::new(),
                position: (0, 0),
                scale: 0.0,
                mode: None,
                size: (0, 0),
                refresh: 0,
            }),
            manager::Event::Done { serial } => s.serial = serial,
            _ => (),
        }
    }
    event_created_child!(Client, manager::ZwlrOutputManagerV1, [manager::EVT_HEAD_OPCODE => (head::ZwlrOutputHeadV1, ())]);
}
impl Dispatch<head::ZwlrOutputHeadV1, ()> for Client {
    fn event(
        s: &mut Self,
        p: &head::ZwlrOutputHeadV1,
        e: head::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(e, head::Event::Finished) {
            s.heads.retain(|h| h.proxy != *p);
            return;
        }
        let h = s.heads.iter_mut().find(|h| h.proxy == *p).unwrap();
        match e {
            head::Event::Name { name } => h.name = name,
            head::Event::Position { x, y } => h.position = (x, y),
            head::Event::Scale { scale } => h.scale = scale,
            head::Event::Mode { mode } => h.mode = Some(mode),
            _ => (),
        }
    }
    event_created_child!(Client, head::ZwlrOutputHeadV1, [head::EVT_MODE_OPCODE => (mode::ZwlrOutputModeV1, ())]);
}
impl Dispatch<mode::ZwlrOutputModeV1, ()> for Client {
    fn event(
        s: &mut Self,
        p: &mode::ZwlrOutputModeV1,
        e: mode::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(h) = s.heads.iter_mut().find(|h| h.mode.as_ref() == Some(p)) else {
            return;
        };
        match e {
            mode::Event::Size { width, height } => h.size = (width, height),
            mode::Event::Refresh { refresh } => h.refresh = refresh,
            _ => (),
        }
    }
}
impl Dispatch<config::ZwlrOutputConfigurationV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &config::ZwlrOutputConfigurationV1,
        e: config::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            config::Event::Succeeded => s.succeeded = true,
            config::Event::Failed => s.failed = true,
            config::Event::Cancelled => s.cancelled = true,
            _ => (),
        }
    }
}
delegate_noop!(Client: ignore config_head::ZwlrOutputConfigurationHeadV1);

#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    outputs: Vec<(String, (u32, u32), u32, f64, (i32, i32))>,
    applies: usize,
}
struct Server {
    commands: mpsc::Sender<Option<mpsc::Sender<Snapshot>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Server {
    fn start() -> (Self, Connection) {
        let primary = OutputConfig {
            name: "BL319-DP-1".into(),
            physical_size: (2560, 1440),
            refresh_hz: 144,
            scale: 1.0,
            ..Default::default()
        };
        let secondary = OutputConfig {
            name: "BL319-HDMI-2".into(),
            physical_size: (1920, 1080),
            refresh_hz: 60,
            scale: 1.0,
            ..Default::default()
        };
        let mut socket = WaylandSocket::bind_with_output(&primary).unwrap();
        socket.add_output(&secondary, (2560, 0));
        let mut state = CompositorState::new(primary);
        state.register_secondary_output(secondary, (2560, 0));
        socket.sync_window_outputs(&state);
        let (ours, theirs) = UnixStream::pair().unwrap();
        socket.insert_trusted(ours).unwrap();
        let (commands, rx) = mpsc::channel::<Option<mpsc::Sender<Snapshot>>>();
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut applies = 0;
            while Instant::now() < deadline {
                socket.poll_clients(&mut state).unwrap();
                for apply in output_management::take_pending_applies() {
                    apply.validate_positions(&state).unwrap();
                    output_management::apply_pending(&mut state, &apply.named_changes());
                    applies += 1;
                    socket.set_output(&state.output);
                    for output in state.outputs.iter().filter(|o| !o.primary) {
                        socket.set_secondary_output(&output.config);
                    }
                    socket.sync_window_outputs(&state);
                    apply.succeeded();
                }
                match rx.try_recv() {
                    Ok(Some(reply)) => {
                        reply
                            .send(Snapshot {
                                outputs: state
                                    .outputs
                                    .iter()
                                    .map(|o| {
                                        (
                                            o.config.name.clone(),
                                            o.config.physical_size,
                                            o.config.refresh_hz,
                                            o.config.scale,
                                            o.position,
                                        )
                                    })
                                    .collect(),
                                applies,
                            })
                            .unwrap();
                    }
                    Ok(None) | Err(mpsc::TryRecvError::Disconnected) => break,
                    _ => (),
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        (
            Self {
                commands,
                worker: Some(worker),
            },
            Connection::from_socket(theirs).unwrap(),
        )
    }
    fn snapshot(&self) -> Snapshot {
        let (tx, rx) = mpsc::channel();
        self.commands.send(Some(tx)).unwrap();
        rx.recv_timeout(Duration::from_secs(2)).unwrap()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.commands.send(None);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
fn submit(
    queue: &mut wayland_client::EventQueue<Client>,
    app: &mut Client,
    configuration: &config::ZwlrOutputConfigurationV1,
    test: bool,
) {
    app.succeeded = false;
    app.failed = false;
    app.cancelled = false;
    if test {
        configuration.test();
    } else {
        configuration.apply();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app.succeeded && !app.failed && !app.cancelled {
        queue.roundtrip(app).unwrap();
        assert!(
            Instant::now() < deadline,
            "configuration result never arrived"
        );
    }
    configuration.destroy();
}
fn request(app: &Client, q: &QueueHandle<Client>) -> config::ZwlrOutputConfigurationV1 {
    app.manager
        .as_ref()
        .unwrap()
        .create_configuration(app.serial, q, ())
}

#[test]
#[serial_test::serial(bl319_cx10)]
fn bl319_real_custom_modes_keep_unspecified_refresh_and_publish_atomic_layouts() {
    let _environment = Environment::new();
    let (server, connection) = Server::start();
    let mut queue = connection.new_event_queue::<Client>();
    let q = queue.handle();
    let _registry = connection.display().get_registry(&q, ());
    let mut app = Client::default();
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    assert_eq!(app.heads.len(), 2);
    let original = server.snapshot();
    let primary = app
        .heads
        .iter()
        .find(|h| h.name == "BL319-DP-1")
        .unwrap()
        .proxy
        .clone();
    let secondary = app
        .heads
        .iter()
        .find(|h| h.name == "BL319-HDMI-2")
        .unwrap()
        .proxy
        .clone();
    // Test is a dry-run: the exact same complete layout must later Apply.
    for dry_run in [true, false] {
        let cfg = request(&app, &q);
        cfg.enable_head(&primary, &q, ())
            .set_custom_mode(1920, 1080, 0);
        let second = cfg.enable_head(&secondary, &q, ());
        second.set_custom_mode(1920, 1080, 0); // reaffirm current mode, compositor chooses refresh
        second.set_scale(1.5);
        second.set_position(0, 1080);
        submit(&mut queue, &mut app, &cfg, dry_run);
        assert!(
            app.succeeded && !app.failed,
            "standard complete custom-mode layout failed (dry_run={dry_run})"
        );
        if dry_run {
            assert_eq!(
                server.snapshot(),
                original,
                "Test must not mutate outputs or enqueue an Apply"
            );
        }
    }
    let changed = server.snapshot();
    assert_eq!(changed.applies, 1);
    assert_eq!(changed.outputs[0].1, (1920, 1080));
    assert_eq!(changed.outputs[0].2, 144);
    assert_eq!(changed.outputs[1].2, 60);
    assert_eq!(changed.outputs[1].3, 1.5);
    assert_eq!(changed.outputs[1].4, (0, 1080));
    queue.roundtrip(&mut app).unwrap();
    let p = app.heads.iter().find(|h| h.name == "BL319-DP-1").unwrap();
    assert_eq!(
        (p.size, p.refresh),
        ((1920, 1080), 144000),
        "the client must observe the newly applied mode and resolved refresh"
    );
    let s = app.heads.iter().find(|h| h.name == "BL319-HDMI-2").unwrap();
    assert_eq!((s.scale, s.position), (1.5, (0, 1080)));
    // Existing targeted clients must also support mode-only requests on a multi-head setup.
    let cfg = request(&app, &q);
    cfg.enable_head(&primary, &q, ())
        .set_custom_mode(1600, 900, 0);
    submit(&mut queue, &mut app, &cfg, false);
    assert!(
        app.succeeded,
        "a targeted custom mode needs no unrelated scale request"
    );
    let targeted = server.snapshot();
    assert_eq!(targeted.outputs[0].1, (1600, 900));
    assert_eq!(targeted.outputs[0].2, 144);
    assert_eq!(targeted.outputs[1], changed.outputs[1]);
    // The targeted mode+scale adapter must not turn unspecified refresh into 1 Hz either.
    queue.roundtrip(&mut app).unwrap();
    let cfg = request(&app, &q);
    let head = cfg.enable_head(&primary, &q, ());
    head.set_custom_mode(1280, 720, 0);
    head.set_scale(1.25);
    submit(&mut queue, &mut app, &cfg, false);
    assert!(app.succeeded);
    let settled = server.snapshot();
    assert_eq!(settled.outputs[0].1, (1280, 720));
    assert_eq!(settled.outputs[0].2, 144);
    assert_eq!(settled.outputs[0].3, 1.25);
    // Invalid dimensions and stale serials must never reach the mutation queue.
    queue.roundtrip(&mut app).unwrap();
    let cfg = request(&app, &q);
    let head = cfg.enable_head(&primary, &q, ());
    head.set_custom_mode(0, 720, 60000);
    head.set_scale(1.0);
    submit(&mut queue, &mut app, &cfg, false);
    assert!(app.failed);
    assert_eq!(server.snapshot(), settled);
    let stale = app
        .manager
        .as_ref()
        .unwrap()
        .create_configuration(0, &q, ());
    stale.enable_head(&primary, &q, ()).set_scale(2.0);
    submit(&mut queue, &mut app, &stale, false);
    assert!(app.cancelled);
    assert_eq!(server.snapshot(), settled);
}

#[test]
#[serial_test::serial(bl319_cx10)]
fn bl319_targeted_custom_mode_with_scale_resolves_zero_refresh_before_apply() {
    let _environment = Environment::new();
    let (server, connection) = Server::start();
    let mut queue = connection.new_event_queue::<Client>();
    let q = queue.handle();
    let _registry = connection.display().get_registry(&q, ());
    let mut app = Client::default();
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    let cfg = request(&app, &q);
    let head = cfg.enable_head(&app.heads[0].proxy, &q, ());
    head.set_custom_mode(1920, 1080, 0);
    head.set_scale(1.5);
    submit(&mut queue, &mut app, &cfg, false);
    assert!(app.succeeded);
    assert_eq!(
        server.snapshot().outputs[0].2,
        144,
        "unspecified refresh must preserve the head's current refresh, not become 1 Hz"
    );
}

#[test]
#[serial_test::serial(bl319_cx10)]
fn bl416_real_protocol_secondary_resolution_refresh_and_scale_are_connector_local() {
    let _env=Environment::new();let (server,conn)=Server::start();let mut queue=conn.new_event_queue();let q=queue.handle();let mut app=Client::default();conn.display().get_registry(&q,());queue.roundtrip(&mut app).unwrap();queue.roundtrip(&mut app).unwrap();
    let original=server.snapshot();let target=app.heads.iter().find(|h|h.name=="BL319-HDMI-2").unwrap().proxy.clone();
    let cfg=request(&app,&q);let head=cfg.enable_head(&target,&q,());head.set_custom_mode(1600,900,120000);head.set_scale(1.25);submit(&mut queue,&mut app,&cfg,false);
    assert!(app.succeeded && !app.failed,"a real secondary mode request must be acknowledged after mutation");
    let changed=server.snapshot();assert_eq!(changed.outputs[0],original.outputs[0]);assert_eq!((changed.outputs[1].1,changed.outputs[1].2,changed.outputs[1].3),((1600,900),120,1.25));
    queue.roundtrip(&mut app).unwrap();let head=app.heads.iter().find(|h|h.name=="BL319-HDMI-2").unwrap();assert_eq!((head.size,head.refresh,head.scale),((1600,900),120000,1.25));
}
