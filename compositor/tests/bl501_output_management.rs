//! BL501: real clients discover both connector heads and address the secondary.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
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
struct RuntimeDirectory {
    _lock: std::sync::MutexGuard<'static, ()>,
    _directory: tempfile::TempDir,
    previous: Option<std::ffi::OsString>,
}
impl RuntimeDirectory {
    fn new() -> Self {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let directory = tempfile::tempdir().unwrap();
        let previous = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", directory.path());
        Self {
            _lock: lock,
            _directory: directory,
            previous,
        }
    }
}
impl Drop for RuntimeDirectory {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            std::env::set_var("XDG_RUNTIME_DIR", previous);
        } else {
            std::env::remove_var("XDG_RUNTIME_DIR");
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
        if let mode::Event::Size { width, height } = e {
            s.heads
                .iter_mut()
                .find(|h| h.mode.as_ref() == Some(p))
                .unwrap()
                .size = (width, height);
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
#[test]
fn bl501_two_real_heads_keep_connector_modes_and_targeted_requests() {
    let _runtime = RuntimeDirectory::new();
    let primary = OutputConfig {
        name: "DP-1".into(),
        physical_size: (2560, 1440),
        scale: 1.0,
        ..Default::default()
    };
    let secondary = OutputConfig {
        name: "HDMI-A-1".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        ..Default::default()
    };
    let mut socket = WaylandSocket::bind_with_output(&primary).unwrap();
    socket.add_output(&secondary, (2560, 0));
    let mut state = CompositorState::new(primary);
    state.register_secondary_output(secondary.clone(), (2560, 0));
    let (ours, theirs) = UnixStream::pair().unwrap();
    socket.sync_window_outputs(&state);
    socket.insert_trusted(ours).unwrap();
    let (commands, rx) = mpsc::channel::<u8>();
    let (applied, requests) = mpsc::channel();
    let (reverted, restored) = mpsc::channel();
    let snapshot =
        sankasi_compositor::config::platform_files::PendingDisplayChange::for_state(&state, 15);
    let server = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            socket.poll_clients(&mut state).unwrap();
            for apply in sankasi_compositor::output_management::take_pending_applies() {
                assert!(sankasi_compositor::output_management::apply_pending(
                    &mut state,
                    std::slice::from_ref(&apply)
                ));
                let second = state
                    .outputs
                    .iter()
                    .find(|o| o.config.name == "HDMI-A-1")
                    .unwrap();
                applied
                    .send((
                        apply,
                        state.output.scale,
                        second.config.scale,
                        second.position,
                    ))
                    .unwrap();
                socket.set_secondary_output(&second.config);
                socket.sync_window_outputs(&state);
            }
            match rx.try_recv() {
                Ok(1) => {
                    let mut output = secondary.clone();
                    output.scale = 1.25;
                    state
                        .outputs
                        .iter_mut()
                        .find(|o| o.config.name == output.name)
                        .unwrap()
                        .config = output.clone();
                    assert!(socket.set_secondary_output(&output));
                    socket.sync_window_outputs(&state);
                }
                Ok(2) => {
                    snapshot.revert_state(&mut state);
                    let second = state
                        .outputs
                        .iter()
                        .find(|o| o.config.name == "HDMI-A-1")
                        .unwrap();
                    socket.set_secondary_output(&second.config);
                    socket.sync_window_outputs(&state);
                    reverted
                        .send((state.output.scale, second.config.scale, second.position))
                        .unwrap();
                }
                Ok(0) | Err(mpsc::TryRecvError::Disconnected) => break,
                _ => (),
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let conn = Connection::from_socket(theirs).unwrap();
    let mut queue = conn.new_event_queue::<Client>();
    let q = queue.handle();
    let _registry = conn.display().get_registry(&q, ());
    let mut app = Client::default();
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    assert_eq!(
        app.heads.len(),
        2,
        "the manager must advertise both actual connectors"
    );
    let first = app.heads.iter().find(|h| h.name == "DP-1").unwrap();
    assert_eq!(
        (first.size, first.position, first.scale),
        ((2560, 1440), (0, 0), 1.0)
    );
    let second = app.heads.iter().find(|h| h.name == "HDMI-A-1").unwrap();
    assert_eq!(
        (second.size, second.position, second.scale),
        ((3840, 2160), (2560, 0), 2.0)
    );
    // A mode capability belongs to its connector, even when both heads
    // share the same client. A targeted apply must reject another head's mode.
    let rejected = app.manager.as_ref().unwrap().create_configuration(app.serial, &q, ());
    let target = rejected.enable_head(&second.proxy, &q, ());
    target.set_mode(first.mode.as_ref().unwrap());
    target.set_scale(1.5);
    rejected.apply();
    queue.roundtrip(&mut app).unwrap();
    assert!(app.failed && !app.succeeded, "a foreign head's mode must fail");
    assert!(requests.try_recv().is_err(), "rejection must not queue an apply");
    app.failed = false;
    let second = app.heads.iter().find(|h| h.name == "HDMI-A-1").unwrap();
    let config = app
        .manager
        .as_ref()
        .unwrap()
        .create_configuration(app.serial, &q, ());
    let requested = config.enable_head(&second.proxy, &q, ());
    requested.set_mode(second.mode.as_ref().unwrap());
    requested.set_position(0, 1440);
    requested.set_scale(1.5);
    config.apply();
    // wl_display.sync does not wait for a deferred output Apply. Wait for its
    // actual result; retain the success and all applied-state assertions below.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !app.succeeded && !app.failed {
        queue.roundtrip(&mut app).unwrap();
        assert!(Instant::now() < deadline, "targeted Apply never completed");
    }
    assert!(!app.failed);
    assert!(app.succeeded);
    let (pending, primary_scale, secondary_scale, secondary_position) =
        requests.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        primary_scale, 1.0,
        "a real secondary protocol request must leave the primary untouched"
    );
    assert_eq!(secondary_scale, 1.5);
    assert_eq!(secondary_position, (0, 1440));
    assert_eq!(pending.name.as_deref(), Some("HDMI-A-1"));
    assert_eq!(pending.position, Some((0, 1440)));
    assert_eq!(pending.scale, Some(1.5));
    assert_eq!(pending.custom_mode.map(|m| (m.0, m.1)), Some((3840, 2160)));
    queue.roundtrip(&mut app).unwrap();
    assert_eq!(
        app.heads
            .iter()
            .find(|h| h.name == "HDMI-A-1")
            .unwrap()
            .position,
        (0, 1440),
        "a real client must receive the newly applied logical position"
    );
    let old_serial = app.serial;
    commands.send(1).unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    while app.serial == old_serial && Instant::now() < until {
        queue.roundtrip(&mut app).unwrap();
    }
    assert_ne!(app.serial, old_serial);
    assert_eq!(
        app.heads.len(),
        2,
        "replaced heads must finish, not accumulate stale outputs"
    );
    assert_eq!(
        app.heads
            .iter()
            .find(|h| h.name == "HDMI-A-1")
            .unwrap()
            .scale,
        1.25
    );
    let stale = app
        .manager
        .as_ref()
        .unwrap()
        .create_configuration(old_serial, &q, ());
    let second = app.heads.iter().find(|h| h.name == "HDMI-A-1").unwrap();
    stale.enable_head(&second.proxy, &q, ()).set_scale(2.0);
    stale.apply();
    queue.roundtrip(&mut app).unwrap();
    assert!(app.cancelled, "a stale layout serial must be cancelled");
    assert!(
        requests.try_recv().is_err(),
        "a cancelled configuration must not queue an apply"
    );
    commands.send(2).unwrap();
    assert_eq!(
        restored.recv_timeout(Duration::from_secs(2)).unwrap(),
        (1.0, 2.0, (2560, 0))
    );
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    let second = app.heads.iter().find(|h| h.name == "HDMI-A-1").unwrap();
    assert_eq!(
        (second.scale, second.position),
        (2.0, (2560, 0)),
        "restored layout must reach real clients"
    );
    commands.send(0).unwrap();
    server.join().unwrap();
}

#[test]
fn bl501_untrusted_client_cannot_discover_privileged_output_manager() {
    let _runtime = RuntimeDirectory::new();
    let output = OutputConfig::default();
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let mut state = CompositorState::new(output);
    let (ours, theirs) = UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(ours, false, true)
        .unwrap();
    let (done, rx) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && rx.try_recv().is_err() {
            socket.poll_clients(&mut state).unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    let conn = Connection::from_socket(theirs).unwrap();
    let mut queue = conn.new_event_queue::<Client>();
    let _registry = conn.display().get_registry(&queue.handle(), ());
    let mut app = Client::default();
    queue.roundtrip(&mut app).unwrap();
    assert!(
        app.manager.is_none(),
        "sandboxed app must not reconfigure displays"
    );
    done.send(()).unwrap();
    server.join().unwrap();
}
