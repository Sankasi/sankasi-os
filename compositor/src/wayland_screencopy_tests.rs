//! Actual SHM copy requests: denying one frame must survive a mixed pending batch.
use super::server::WaylandDisplay;
use crate::{
    output::Transform,
    state::{CompositorState, OutputConfig},
};
use std::{
    fs::File,
    io::Write,
    os::{
        fd::AsFd,
        unix::{fs::FileExt, net::UnixStream},
    },
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool},
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager,
};

#[derive(Default)]
struct Client {
    shm: Option<wl_shm::WlShm>,
    output: Option<wl_output::WlOutput>,
    manager: Option<manager::ZwlrScreencopyManagerV1>,
    buffers: [Option<File>; 2],
    ready: [bool; 2],
    failed: [bool; 2],
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_shm" => s.shm = Some(registry.bind(name, 1, qh, ())),
                "wl_output" => s.output = Some(registry.bind(name, version.min(4), qh, ())),
                "zwlr_screencopy_manager_v1" => {
                    s.manager = Some(registry.bind(name, version.min(3), qh, ()))
                }
                _ => {}
            }
        }
    }
}
impl Dispatch<frame::ZwlrScreencopyFrameV1, usize> for Client {
    fn event(
        s: &mut Self,
        proxy: &frame::ZwlrScreencopyFrameV1,
        event: frame::Event,
        id: &usize,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Buffer {
                width,
                height,
                stride,
                ..
            } => {
                let size = stride as usize * height as usize;
                let mut file = tempfile::tempfile().unwrap();
                file.write_all(&vec![0xa5; size]).unwrap();
                let pool = s
                    .shm
                    .as_ref()
                    .unwrap()
                    .create_pool(file.as_fd(), size as i32, qh, ());
                let buffer = pool.create_buffer(
                    0,
                    width as i32,
                    height as i32,
                    stride as i32,
                    wl_shm::Format::Argb8888,
                    qh,
                    (),
                );
                proxy.copy(&buffer);
                s.buffers[*id] = Some(file);
            }
            frame::Event::Ready { .. } => s.ready[*id] = true,
            frame::Event::Failed => s.failed[*id] = true,
            _ => {}
        }
    }
}
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_output::WlOutput);
delegate_noop!(Client: ignore manager::ZwlrScreencopyManagerV1);

#[test]
fn bl629_mixed_pending_captures_never_write_denied_clients_shm() {
    let _consent = crate::screencopy_protocol::hold_user_screencopy(true);
    let config = OutputConfig {
        name: "BL629".into(),
        physical_size: (320, 200),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    };
    let mut state = CompositorState::new(config.clone());
    let mut server = WaylandDisplay::new(&config).unwrap();
    let (client_socket, server_socket) = UnixStream::pair().unwrap();
    server.insert_client_with(server_socket, true, false).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || {
        let connection = Connection::from_socket(client_socket).unwrap();
        let mut queue = connection.new_event_queue();
        let qh = queue.handle();
        connection.display().get_registry(&qh, ());
        let mut client = Client::default();
        queue.roundtrip(&mut client).unwrap();
        let manager = client.manager.as_ref().expect("real screencopy global");
        let output = client.output.as_ref().unwrap();
        let denied = manager.capture_output(0, output, &qh, 0);
        let _allowed = manager.capture_output(0, output, &qh, 1);
        tx.send(denied.id().protocol_id()).unwrap();
        while !(0..2).all(|i| client.ready[i] || client.failed[i]) {
            queue.roundtrip(&mut client).unwrap();
        }
        let bytes: Vec<Vec<u8>> = client
            .buffers
            .iter()
            .map(|file| {
                let file = file.as_ref().unwrap();
                let mut bytes = vec![0; file.metadata().unwrap().len() as usize];
                file.read_exact_at(&mut bytes, 0).unwrap();
                bytes
            })
            .collect();
        (client.ready, client.failed, bytes)
    });
    let until = Instant::now() + Duration::from_secs(8);
    let mut denied_id = None;
    let mut partitioned = false;
    while !client.is_finished() && Instant::now() < until {
        server.dispatch_clients().unwrap();
        if denied_id.is_none() {
            denied_id = rx.try_recv().ok();
        }
        if !partitioned
            && server
                .state
                .screencopy_frames
                .values()
                .filter(|f| f.pending_copy)
                .count()
                == 2
        {
            let denied_id = denied_id.expect("client supplied the actual denied frame id");
            let (_, denied) = server
                .state
                .screencopy_frames
                .iter_mut()
                .find(|(id, _)| id.protocol_id() == denied_id)
                .unwrap();
            denied.consent_granted = false;
            partitioned = true;
        }
        if partitioned {
            server.drain_pending_buffers(&mut state);
            server.display.flush_clients().unwrap();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(client.is_finished(), "real screencopy client timed out");
    let (ready, failed, bytes) = client.join().unwrap();
    assert!(
        partitioned,
        "both real SHM copy requests must be pending together"
    );
    assert!(ready[1] && !failed[1], "the consented capture must succeed");
    assert!(
        bytes[1].iter().any(|b| *b != 0xa5),
        "the allowed SHM buffer must receive composed pixels"
    );
    assert!(
        failed[0] && !ready[0],
        "a denied frame must emit failed and never ready"
    );
    assert!(
        bytes[0].iter().all(|b| *b == 0xa5),
        "denied SHM must remain byte-for-byte untouched even beside an allowed capture"
    );
}

/// BL9946 (PC5): each client that came and went left its wl_output in the compositor's table for good, and every pass walked it.
#[test]
fn the_outputs_of_clients_that_left_are_forgotten() {
    let config = OutputConfig { name: "OUTPUTS".into(), physical_size: (320, 200), scale: 1.0, refresh_hz: 60, transform: Transform::Normal };
    let mut state = CompositorState::new(config.clone());
    let mut server = WaylandDisplay::new(&config).unwrap();
    for _ in 0..20 {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        server.insert_client_with(server_socket, true, false).unwrap();
        let client = std::thread::spawn(move || {
            let connection = Connection::from_socket(client_socket).unwrap();
            let mut queue = connection.new_event_queue();
            connection.display().get_registry(&queue.handle(), ());
            let mut client = Client::default();
            queue.roundtrip(&mut client).unwrap();
            queue.roundtrip(&mut client).unwrap();
            assert!(client.output.is_some());
        });
        let until = Instant::now() + Duration::from_secs(10);
        while !client.is_finished() && Instant::now() < until {
            server.dispatch_clients().unwrap();
            server.drain_pending_buffers(&mut state);
            server.display.flush_clients().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        client.join().unwrap();
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(&mut state);
        server.display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    let known = server.state.wl_output_to_index.len();
    assert!((1..=2).contains(&known), "{known} outputs known after 20 clients came and went");
}
