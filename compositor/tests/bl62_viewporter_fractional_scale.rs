//! BL62: wp_viewporter + wp_fractional_scale_v1 globals are advertised and bindable.
//!
//! A real Wayland client connects to the headless compositor via a paired socket,
//! enumerates globals from the registry, and verifies both protocols are present.
//! This is the minimum contract GTK4 and Firefox require to render non-blank
//! frames on fractional-scale outputs.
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

#[test]
fn bl62_viewporter_and_fractional_scale_globals_advertised() {
    let out = OutputConfig {
        name: "bl62-test".into(),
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
            // Check if the client has finished and signalled completion.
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
        collector.globals.iter().any(|g| g == "wp_viewporter"),
        "wp_viewporter global must be advertised for GTK4/Firefox rendering; \
         found globals: {:?}",
        collector.globals
    );

    assert!(
        collector
            .globals
            .iter()
            .any(|g| g == "wp_fractional_scale_manager_v1"),
        "wp_fractional_scale_manager_v1 global must be advertised for fractional-scale outputs; \
         found globals: {:?}",
        collector.globals
    );
}