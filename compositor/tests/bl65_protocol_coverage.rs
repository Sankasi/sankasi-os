//! BL65: Protocol coverage table test.
//!
//! Connects as a real Wayland client to the headless compositor, enumerates
//! all advertised globals via wl_registry, and asserts that every global
//! marked "Advertised" in docs/protocols.md is present. When a required
//! global is missing, the test fails with a message naming the toolkit(s)
//! that need it.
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

/// Every global that docs/protocols.md marks as "Advertised".
/// If a new global is added to the compositor, add it here too.
const ADVERTISED_GLOBALS: &[(&str, &[&str])] = &[
    ("wl_compositor", &["GTK3", "GTK4", "Qt6", "Firefox"]),
    ("wl_shm", &["GTK3", "GTK4", "Qt6", "Firefox"]),
    ("wl_seat", &["GTK3", "GTK4", "Qt6", "Firefox"]),
    ("wl_output", &["GTK3", "GTK4", "Qt6", "Firefox"]),
    ("xdg_wm_base", &["GTK3", "GTK4", "Qt6", "Firefox"]),
    ("xdg_activation_v1", &["GTK4", "Qt6"]),
    ("zxdg_decoration_manager_v1", &["GTK3", "GTK4", "Qt6"]),
    ("wp_presentation", &["GTK4", "Firefox"]),
    ("zwp_linux_dmabuf_v1", &["GTK4", "Qt6", "Firefox"]),
    ("ext_idle_notifier_v1", &["session"]),
    ("zwp_idle_inhibit_manager_v1", &["Firefox", "video players"]),
    ("zwp_text_input_manager_v3", &["GTK3", "GTK4", "Qt6"]),
    ("zwp_input_method_manager_v2", &["IME (trusted)"]),
    ("zwlr_layer_shell_v1", &["bar", "greeter", "overlay"]),
    ("ext_foreign_toplevel_list_v1", &["bar", "taskbar"]),
    ("zwlr_foreign_toplevel_manager_v1", &["bar", "taskbar"]),
    ("sankasi_workspace_manager_v1", &["bar", "workspace switcher"]),
    ("sankasi_toolbar_manager_v1", &["toolbar clients"]),
    ("sankasi_vibrancy_manager_v1", &["Files", "Settings", "Store"]),
    ("sankasi_titlebar_manager_v1", &["Files", "Settings", "Store", "Terminal"]),
    ("sankasi_motion_manager_v1", &["animation clients"]),
    ("sankasi_a11y_manager_v1", &["accessibility tools"]),
    ("sankasi_inspector_v1", &["debug tools"]),
    ("wl_data_device_manager", &["GTK3", "GTK4", "Qt6", "Firefox"]),
];

#[test]
fn bl65_all_advertised_globals_present() {
    let out = OutputConfig {
        name: "bl65-test".into(),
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

    let conn = Connection::from_socket(theirs).expect("failed to create Wayland connection");
    let display = conn.display();
    let mut queue = conn.new_event_queue::<GlobalCollector>();
    let qh = queue.handle();
    let _registry = display.get_registry(&qh, ());

    let mut collector = GlobalCollector::default();
    queue
        .roundtrip(&mut collector)
        .expect("failed to roundtrip with compositor");

    let _ = done_tx.send(());
    drop(conn);
    comp_handle.join().expect("compositor thread panicked");

    let mut missing = Vec::new();
    for &(global, toolkits) in ADVERTISED_GLOBALS {
        if !collector.globals.iter().any(|g| g == global) {
            missing.push(format!("{} (needed by: {})", global, toolkits.join(", ")));
        }
    }

    assert!(
        missing.is_empty(),
        "BL65: {} advertised global(s) missing from compositor:\n  {}\n\
         All advertised globals: {:?}",
        missing.len(),
        missing.join("\n  "),
        collector.globals
    );
}