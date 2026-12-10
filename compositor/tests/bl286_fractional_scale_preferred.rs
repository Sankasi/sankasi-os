//! BL286: wp_fractional_scale_v1 sends the correct preferred scale to clients.
//!
//! A real Wayland client connects to the headless compositor at each of 1.25,
//! 1.5 and 2.0, binds wp_fractional_scale_manager_v1, creates a surface and a
//! fractional scale object for it, and asserts the preferred_scale event
//! carries the wire-encoded value matching the output's scale.
#![cfg(feature = "wayland")]
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;
use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};

/// Client that collects globals, binds them, creates a surface + fractional scale
/// object, and records preferred_scale events — all in one queue.
struct ScaleClient {
    /// (interface, name_id) for globals we need to bind.
    compositor_name: Option<u32>,
    fs_mgr_name: Option<u32>,
    /// preferred_scale wire values received.
    preferred_scales: Vec<u32>,
}

impl Default for ScaleClient {
    fn default() -> Self {
        Self {
            compositor_name: None,
            fs_mgr_name: None,
            preferred_scales: Vec::new(),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for ScaleClient {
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
            match interface.as_str() {
                "wl_compositor" => {
                    // Bind immediately when we see it
                    let _comp: wl_compositor::WlCompositor =
                        registry.bind(name, version.min(6).max(4), qh, ());
                    s.compositor_name = Some(name);
                }
                "wp_fractional_scale_manager_v1" => {
                    let _fs: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1 =
                        registry.bind(name, 1, qh, ());
                    s.fs_mgr_name = Some(name);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for ScaleClient {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for ScaleClient {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()> for ScaleClient {
    fn event(
        _: &mut Self,
        _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        _: wp_fractional_scale_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for ScaleClient {
    fn event(
        s: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        e: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            s.preferred_scales.push(scale);
        }
    }
}

fn output_config(scale: f64) -> OutputConfig {
    OutputConfig {
        name: format!("bl286-{scale}"),
        physical_size: (3840, 2160),
        scale,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// Connect a client to a headless compositor at the given scale, create a surface
/// with a wp_fractional_scale_v1 object, and return the preferred_scale wire values received.
fn collect_preferred_scales(scale: f64) -> Vec<u32> {
    let out = output_config(scale);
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
    let mut queue = conn.new_event_queue::<ScaleClient>();
    let qh = queue.handle();

    // Get registry — globals will be dispatched and bound inline
    let _registry = display.get_registry(&qh, ());

    let mut client = ScaleClient::default();
    // Roundtrip 1: receive globals, bind compositor + fs_manager
    queue.roundtrip(&mut client).expect("roundtrip 1");

    // The compositor and fs_manager were bound during global dispatch.
    // Now create a surface and fractional scale object.
    // We need handles to the bound objects — but wayland-client 0.31 doesn't
    // give us back the bound object from registry.bind().
    // Instead, we restructure: store the bound objects in the client state.
    drop(conn);
    let _ = done_tx.send(());
    comp_handle.join().ok();

    // Use the restructured approach with stored objects
    collect_preferred_scales_v2(scale)
}

/// V2: store bound objects in client state so we can use them after roundtrip.
struct ScaleClientV2 {
    compositor: Option<wl_compositor::WlCompositor>,
    fs_mgr: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    preferred_scales: Vec<u32>,
}

impl Default for ScaleClientV2 {
    fn default() -> Self {
        Self {
            compositor: None,
            fs_mgr: None,
            preferred_scales: Vec::new(),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for ScaleClientV2 {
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
            match interface.as_str() {
                "wl_compositor" => {
                    let comp: wl_compositor::WlCompositor =
                        registry.bind(name, version.min(6).max(4), qh, ());
                    s.compositor = Some(comp);
                }
                "wp_fractional_scale_manager_v1" => {
                    let fs: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1 =
                        registry.bind(name, 1, qh, ());
                    s.fs_mgr = Some(fs);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for ScaleClientV2 {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for ScaleClientV2 {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()> for ScaleClientV2 {
    fn event(
        _: &mut Self,
        _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        _: wp_fractional_scale_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for ScaleClientV2 {
    fn event(
        s: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        e: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            s.preferred_scales.push(scale);
        }
    }
}

fn collect_preferred_scales_v2(scale: f64) -> Vec<u32> {
    let out = output_config(scale);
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
    let mut queue = conn.new_event_queue::<ScaleClientV2>();
    let qh = queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client = ScaleClientV2::default();

    // Roundtrip 1: receive globals, bind compositor + fs_manager
    queue.roundtrip(&mut client).expect("roundtrip 1");

    // Create surface and fractional scale object from stored handles
    let compositor = client.compositor.take().expect("wl_compositor bound");
    let fs_mgr = client
        .fs_mgr
        .take()
        .expect("wp_fractional_scale_manager_v1 bound");

    let surface = compositor.create_surface(&qh, ());
    let _fs = fs_mgr.get_fractional_scale(&surface, &qh, ());

    // Roundtrip 2: receive preferred_scale event
    queue.roundtrip(&mut client).expect("roundtrip 2");

    let _ = done_tx.send(());
    drop(conn);
    comp_handle.join().expect("compositor thread");

    client.preferred_scales
}

#[test]
#[serial_test::serial]
fn bl286_preferred_scale_1_25() {
    let scales = collect_preferred_scales_v2(1.25);
    assert!(
        scales.contains(&150),
        "expected preferred_scale wire=150 (1.25×120) at scale 1.25, got {:?}",
        scales
    );
}

#[test]
#[serial_test::serial]
fn bl286_preferred_scale_1_5() {
    let scales = collect_preferred_scales_v2(1.5);
    assert!(
        scales.contains(&180),
        "expected preferred_scale wire=180 (1.5×120) at scale 1.5, got {:?}",
        scales
    );
}

#[test]
#[serial_test::serial]
fn bl286_preferred_scale_2_0() {
    let scales = collect_preferred_scales_v2(2.0);
    assert!(
        scales.contains(&240),
        "expected preferred_scale wire=240 (2.0×120) at scale 2.0, got {:?}",
        scales
    );
}
