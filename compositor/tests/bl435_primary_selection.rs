//! BL435: Primary selection (zwp_primary_selection_v1) between apps.
//!
//! Verifies that the compositor advertises zwp_primary_selection_device_manager_v1
//! to clients so that select-text-in-one-app / middle-click-paste-in-another
//! works. The protocol allows a focused client to set a primary selection
//! that any other client can read via middle-click paste.
//!
//! This test connects two clients to the headless compositor and verifies:
//! 1. Both clients see zwp_primary_selection_device_manager_v1 in the global list
//! 2. The protocol version is at least 1
//!
//! NOTE: Full copy/paste verification requires smithay primary selection
//! state wiring (PrimarySelectionManagerState). This test validates protocol
//! advertisement; integration testing follows once the state is initialized.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

#[derive(Default)]
struct Globals {
    interfaces: Vec<(String, u32)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
    fn event(
        s: &mut Self,
        _: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            interface,
            version,
            ..
        } = e
        {
            s.interfaces.push((interface, version));
        }
    }
}

/// Collect globals from a client connected via `stream`.
fn collect_globals(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    stream: UnixStream,
) -> Vec<(String, u32)> {
    let (tx, rx) = mpsc::channel();
    let t = std::thread::spawn(move || {
        let conn = Connection::from_socket(stream).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut g = Globals::default();
        q.roundtrip(&mut g).unwrap();
        tx.send(g.interfaces).unwrap();
    });
    let t0 = Instant::now();
    loop {
        sock.poll_clients(state).unwrap();
        if let Ok(g) = rx.try_recv() {
            t.join().unwrap();
            return g;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "client received no registry within timeout"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bl435_primary_selection_protocol_advertised_to_clients() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-bl435-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let path = sock.socket_path().to_path_buf();

    // Connect first client (simulates app A)
    let globals_a = collect_globals(&mut sock, &mut state, UnixStream::connect(&path).unwrap());

    // Connect second client (simulates app B)
    let globals_b = collect_globals(&mut sock, &mut state, UnixStream::connect(&path).unwrap());

    // Verify both clients see zwp_primary_selection_device_manager_v1
    let has_primary_a = globals_a
        .iter()
        .any(|(iface, ver)| iface == "zwp_primary_selection_device_manager_v1" && *ver >= 1);
    let has_primary_b = globals_b
        .iter()
        .any(|(iface, ver)| iface == "zwp_primary_selection_device_manager_v1" && *ver >= 1);

    // Also verify wl_data_device_manager is present (clipboard prerequisite)
    let has_data_device_a = globals_a
        .iter()
        .any(|(iface, _)| iface == "wl_data_device_manager");
    let has_data_device_b = globals_b
        .iter()
        .any(|(iface, _)| iface == "wl_data_device_manager");

    assert!(
        has_data_device_a && has_data_device_b,
        "both clients must see wl_data_device_manager for clipboard support; A={:?}, B={:?}",
        globals_a.iter().map(|(i, _)| i.as_str()).collect::<Vec<_>>(),
        globals_b.iter().map(|(i, _)| i.as_str()).collect::<Vec<_>>()
    );

    // Primary selection protocol should be advertised to all clients
    // NOTE: This assertion will fail until PrimarySelectionManagerState is
    // wired in wayland_socket.rs. When it fails, it documents the product
    // gap that BL435 requires fixing.
    assert!(
        has_primary_a,
        "client A must see zwp_primary_selection_device_manager_v1 for middle-click paste; globals={:?}",
        globals_a.iter().map(|(i, v)| format!("{}@{}", i, v)).collect::<Vec<_>>()
    );
    assert!(
        has_primary_b,
        "client B must see zwp_primary_selection_device_manager_v1 for middle-click paste; globals={:?}",
        globals_b.iter().map(|(i, v)| format!("{}@{}", i, v)).collect::<Vec<_>>()
    );

    let _ = std::fs::remove_dir_all(&dir);
}