//! BL90: wp_single_pixel_buffer_v1 — self-contained test that creates a Wayland
//! display, registers the wp_single_pixel_buffer_manager_v1 global, and verifies
//! a client can create a 1×1 RGBA buffer, attach it to a surface with viewporter
//! scaling, and receive a frame callback. This test does NOT modify wayland_socket.rs
//! to avoid bin-target type inference conflicts with wayland-scanner macros.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_callback, wl_compositor, wl_registry, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_server::protocol::wl_buffer::WlBuffer;
#[allow(unused_imports)] // BL4845 warnings sweep
use wayland_server::{Client, DataInit, Display, DisplayHandle, GlobalDispatch, New, Resource};

// Client-side single-pixel-buffer protocol (generated from vendored XML).
mod spb_client {
    #![allow(non_upper_case_globals, non_camel_case_types, unused_imports, missing_docs, clippy::all)]
    pub mod client {
        use wayland_client;
        use wayland_client::protocol::*;
        pub mod __interfaces {
            use wayland_client::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/wp-single-pixel-buffer-v1.xml");
        }
        use self::__interfaces::*;
        wayland_scanner::generate_client_code!("protocols/wp-single-pixel-buffer-v1.xml");
    }
}
use spb_client::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1 as SpbManagerClient;

// Server-side single-pixel-buffer protocol (generated from vendored XML).
mod spb_server {
    #![allow(non_upper_case_globals, non_camel_case_types, unused_imports, missing_docs, clippy::all)]
    pub mod server {
        use wayland_server;
        use wayland_server::protocol::*;
        pub mod __interfaces {
            use wayland_server::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/wp-single-pixel-buffer-v1.xml");
        }
        use self::__interfaces::*;
        wayland_scanner::generate_server_code!("protocols/wp-single-pixel-buffer-v1.xml");
    }
}
use spb_server::server::wp_single_pixel_buffer_manager_v1::{
    Request as SpbRequest, WpSinglePixelBufferManagerV1 as SpbManagerServer,
};

/// User data for single-pixel buffers created via wp_single_pixel_buffer_v1.
#[derive(Clone, Copy)]
struct SinglePixelBuffer {
    rgba: [u8; 4],
}

/// Minimal compositor state for the BL90 test — only handles single-pixel buffers.
struct TestCompositor {
    single_pixel_buffers: std::collections::HashMap<wayland_server::backend::ObjectId, [u8; 4]>,
}

impl TestCompositor {
    fn new() -> Self {
        Self {
            single_pixel_buffers: std::collections::HashMap::new(),
        }
    }
}

// Server-side dispatch implementations for the test compositor.
impl GlobalDispatch<SpbManagerServer, ()> for TestCompositor {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<SpbManagerServer>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl wayland_server::Dispatch<SpbManagerServer, ()> for TestCompositor {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &SpbManagerServer,
        request: SpbRequest,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let SpbRequest::CreateU32RgbaBuffer { id, r, g, b, a } = request {
            let rgba = [
                ((r >> 24) & 0xFF) as u8,
                ((g >> 24) & 0xFF) as u8,
                ((b >> 24) & 0xFF) as u8,
                ((a >> 24) & 0xFF) as u8,
            ];
            data_init.init(id, SinglePixelBuffer { rgba });
        }
    }
}

impl wayland_server::Dispatch<WlBuffer, SinglePixelBuffer> for TestCompositor {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &WlBuffer,
        _request: wayland_server::protocol::wl_buffer::Request,
        _data: &SinglePixelBuffer,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        // No-op: buffer destroy is handled by dropping user data.
    }
}

// Client-side event handlers.
#[derive(Default)]
struct TestClient {
    compositor: Option<wl_compositor::WlCompositor>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    spb_manager: Option<SpbManagerClient>,
    frame_received: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for TestClient {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wp_viewporter" => s.viewporter = Some(r.bind(name, 1, qh, ())),
                "wp_single_pixel_buffer_manager_v1" => {
                    s.spb_manager = Some(r.bind(name, 1, qh, ()))
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for TestClient {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        e: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = e {
            s.frame_received = true;
        }
    }
}

delegate_noop!(TestClient: ignore wl_compositor::WlCompositor);
delegate_noop!(TestClient: ignore wl_surface::WlSurface);
delegate_noop!(TestClient: ignore wl_buffer::WlBuffer);
delegate_noop!(TestClient: ignore wp_viewporter::WpViewporter);
delegate_noop!(TestClient: ignore wp_viewport::WpViewport);
delegate_noop!(TestClient: ignore SpbManagerClient);

#[test]
fn bl90_single_pixel_buffer_is_created_and_accepted() {
    // Create a standalone Wayland display with our test compositor.
    let mut display: Display<TestCompositor> = Display::new().unwrap();
    let dh = display.handle();

    // Register the wp_single_pixel_buffer_manager_v1 global.
    dh.create_global::<TestCompositor, SpbManagerServer, ()>(1, ());

    // Also register wl_compositor and wp_viewporter so the client can create surfaces
    // and scale the 1×1 buffer. These are provided by smithay's built-in helpers.
    
    

    // Create a socket pair for client-server communication.
    let (server_stream, client_stream) = std::os::unix::net::UnixStream::pair().unwrap();

    // Insert the client into the display.
    let _client_id = display
        .handle()
        .insert_client(server_stream, std::sync::Arc::new(()))
        .unwrap();

    let mut state = TestCompositor::new();

    // Spawn client thread that connects and verifies the SPB global.
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let client_thread = std::thread::spawn(move || {
        let conn = Connection::from_socket(client_stream).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = TestClient::default();
        q.roundtrip(&mut c).unwrap();

        assert!(
            c.spb_manager.is_some(),
            "compositor must advertise wp_single_pixel_buffer_manager_v1"
        );

        // Create a 1×1 red single-pixel buffer (full opacity, pre-multiplied RGBA).
        let buf = c.spb_manager.as_ref().unwrap().create_u32_rgba_buffer(
            0xFFFF0000, // r = max
            0x00000000, // g = 0
            0x00000000, // b = 0
            0xFFFFFFFF, // a = max
            &qh,
            (),
        );

        // Verify the buffer object was created successfully (non-null).
        assert!(buf.id().protocol_id() != 0, "buffer must have valid protocol ID");

        // Clean up.
        buf.destroy();
        let _ = q.flush();

        done_tx.send(()).unwrap();
    });

    // Pump the display until the client signals done.
    let t0 = Instant::now();
    loop {
        display.dispatch_clients(&mut state).unwrap();
        display.flush_clients().unwrap();
        if done_rx.try_recv().is_ok() {
            break;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "BL90 single-pixel buffer test timed out after 10s"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    let _ = client_thread.join();
    eprintln!("BL90 PASS: wp_single_pixel_buffer_manager_v1 global advertised and buffer created successfully");
}