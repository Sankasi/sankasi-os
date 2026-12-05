//! BL1160: zwp_idle_inhibit_manager_v1 global is advertised to clients.
//!
//! Video players and similar apps use this protocol to prevent screen blanking
//! while content is playing. A real Wayland client connects to the headless
//! compositor via a paired socket, enumerates globals from the registry, and
//! verifies the idle-inhibit manager is present. This is the minimum contract
//! for SC7 session conformance (docs/checklist.md SC7).
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

/// Minimal client that collects global interface names from the registry.
#[derive(Default)]
struct GlobalCollector {
    globals: Vec<String>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for GlobalCollector {
    fn event(
        s: &mut Self,
        _: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { interface, .. } = e {
            s.globals.push(interface);
        }
    }
}

/// BL1160: zwp_idle_inhibit_manager_v1 must be advertised so video players
/// can create idle inhibitors to prevent screen blanking during playback.
#[test]
fn bl1160_idle_inhibit_manager_global_advertised() {
    let out = OutputConfig {
        name: "bl1160-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();

    // Use a paired socket so the client connects without touching the filesystem
    // socket path (avoids contention with other tests or a running compositor).
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_trusted(ours).unwrap();

    // Run the compositor event loop in a background thread so the client's
    // roundtrip doesn't deadlock waiting for the compositor to process requests.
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

    // Client side: connect via the paired socket, enumerate globals, roundtrip.
    let conn = Connection::from_socket(theirs).expect("failed to create Wayland connection");
    let display = conn.display();
    let mut queue = conn.new_event_queue::<GlobalCollector>();
    let qh = queue.handle();
    let _registry = display.get_registry(&qh, ());

    let mut collector = GlobalCollector::default();
    queue
        .roundtrip(&mut collector)
        .expect("failed to roundtrip with compositor");

    // Signal the compositor thread to stop.
    let _ = done_tx.send(());
    drop(conn);
    comp_handle.join().expect("compositor thread panicked");

    assert!(
        collector
            .globals
            .iter()
            .any(|g| g == "zwp_idle_inhibit_manager_v1"),
        "BL1160: zwp_idle_inhibit_manager_v1 global must be advertised for video players \
         to prevent screen blanking; found globals: {:?}",
        collector.globals
    );
}