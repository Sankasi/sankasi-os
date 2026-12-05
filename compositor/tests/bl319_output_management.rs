//! BL319: wlr-output-management-v1 global is advertised and bindable.
//!
//! A headless compositor exposes zwlr_output_manager_v1. A real Wayland client
//! connects, enumerates globals, and verifies the protocol is present so that
//! Settings (and other clients) can discover outputs and submit configuration
//! changes through the standard wlr-output-management protocol.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1;

/// Minimal client that captures the zwlr_output_manager_v1 global name.
struct ManagerClient {
    manager_name: Option<u32>,
}

impl Default for ManagerClient {
    fn default() -> Self {
        Self { manager_name: None }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for ManagerClient {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = e
        {
            if interface == "zwlr_output_manager_v1" {
                let _mgr: zwlr_output_manager_v1::ZwlrOutputManagerV1 =
                    registry.bind(name, version.min(4).max(1), qh, ());
                s.manager_name = Some(name);
            }
        }
    }
}

impl Dispatch<zwlr_output_manager_v1::ZwlrOutputManagerV1, ()> for ManagerClient {
    fn event(
        _: &mut Self,
        _: &zwlr_output_manager_v1::ZwlrOutputManagerV1,
        _: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[test]
fn bl319_output_manager_global_advertised() {
    let out = OutputConfig {
        name: "bl319-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();

    let (done_tx, done_rx) = mpsc::channel::<()>();
    let comp_handle = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            sock.poll_clients(&mut state).ok();
            if done_rx.try_recv().is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    });

    let conn = Connection::from_socket(theirs).expect("connect");
    let display = conn.display();
    let mut queue = conn.new_event_queue::<ManagerClient>();
    let qh = queue.handle();
    let _registry = display.get_registry(&qh, ());

    let mut client = ManagerClient::default();
    queue
        .roundtrip(&mut client)
        .expect("roundtrip with compositor");

    let _ = done_tx.send(());
    drop(conn);
    comp_handle.join().expect("compositor thread panicked");

    assert!(
        client.manager_name.is_some(),
        "zwlr_output_manager_v1 global must be advertised for Settings display configuration"
    );
}