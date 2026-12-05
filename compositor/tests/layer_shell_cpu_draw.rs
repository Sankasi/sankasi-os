//! Headless test: a layer-shell surface with a committed buffer must appear
//! in the CPU-composed frame. Regression for the test machine where the native top bar
//! bound layer-shell and logged "entering main loop" but nothing rendered —
//! the CPU composition path was not drawing client-drawn layer surfaces.
//!
//! This test creates a minimal layer-shell client inline (no external binary),
//! commits an opaque red buffer, composes a CPU frame via capture_screenshot,
//! and asserts that pixels in the surface's geometry are red (not the desktop
//! background colour). If the CPU draw path skips client-drawn layer surfaces,
//! this test fails.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell_proto, zwlr_layer_surface_v1 as lsurf,
};

static ENV: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell_proto::ZwlrLayerShellV1>,
    configured: bool,
    configure_size: (u32, u32),
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            ls.ack_configure(serial);
            s.configured = true;
            s.configure_size = (width, height);
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell_proto::ZwlrLayerShellV1);

fn connect(path: &std::path::Path) -> (Connection, wayland_client::EventQueue<Client>, Client) {
    let stream = std::os::unix::net::UnixStream::connect(path).unwrap();
    stream.set_nonblocking(true).unwrap();
    let conn = Connection::from_socket(stream).unwrap();
    let q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    (conn, q, Client::default())
}

fn serve(
    conn: &Connection,
    q: &mut wayland_client::EventQueue<Client>,
    c: &mut Client,
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    ms: u64,
    done: impl Fn(&Client) -> bool,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) && !done(c) {
        let _ = conn.flush();
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Some(guard) = q.prepare_read() {
            let _ = guard.read();
        }
        q.dispatch_pending(c).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn make_opaque_red_buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    w: i32,
    h: i32,
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let mut f = tempfile::tempfile().unwrap();
    // Opaque red pixels: R=255, G=0, B=0, A=255 in ARGB8888 (little-endian: BGRA)
    let pixel: [u8; 4] = [0, 0, 255, 255]; // BGRA
    let data: Vec<u8> = pixel.iter().copied().cycle().take((w * h * 4) as usize).collect();
    std::io::Write::write_all(&mut f, &data).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, qh, ());
    (
        pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, qh, ()),
        f,
    )
}

#[test]
fn layer_shell_client_buffer_appears_in_cpu_frame() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-layer-cpu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    // Disable shell filter so the inline client can bind layer-shell.
    sock.shell_filter_off_for_tests();
    let path = sock.socket_path().to_path_buf();

    // Connect a minimal layer-shell client.
    let (conn, mut q, mut c) = connect(&path);
    serve(
        &conn,
        &mut q,
        &mut c,
        &mut sock,
        &mut state,
        5000,
        |c| c.compositor.is_some() && c.shm.is_some() && c.layer_shell.is_some(),
    );

    let qh = q.handle();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let layer = c.layer_shell.clone().unwrap().get_layer_surface(
        &surface,
        None,
        shell_proto::Layer::Top,
        "test-layer-cpu".into(),
        &qh,
        (),
    );
    layer.set_anchor(lsurf::Anchor::Top | lsurf::Anchor::Left | lsurf::Anchor::Right);
    layer.set_size(0, 28); // full-width, 28px tall (like the top bar)
    layer.set_exclusive_zone(28);
    layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
    surface.commit();

    // Wait for configure.
    serve(
        &conn,
        &mut q,
        &mut c,
        &mut sock,
        &mut state,
        5000,
        |c| c.configured,
    );
    assert!(c.configured, "layer surface received configure");

    let (bw, bh) = c.configure_size;
    assert!(bw > 0 && bh > 0, "configure gave non-zero size: {}x{}", bw, bh);

    // Create and attach an opaque red buffer, then commit.
    let (buf, _file) = make_opaque_red_buffer(&c, &qh, bw as i32, bh as i32);
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, bw as i32, bh as i32);
    surface.commit();

    // Pump until the compositor marks the surface as client_drawn with pixels.
    let t0 = Instant::now();
    let mut drawn = false;
    while t0.elapsed() < Duration::from_secs(10) && !drawn {
        let _ = conn.flush();
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Some(guard) = q.prepare_read() {
            let _ = guard.read();
        }
        q.dispatch_pending(&mut c).unwrap();

        // Check if any TopBar-like layer surface has client_pixels populated.
        drawn = state
            .shell_surfaces
            .values()
            .any(|ss| ss.client_drawn && ss.client_pixels.is_some());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(drawn, "compositor never received the layer client buffer");

    // Compose a CPU frame and verify red pixels appear in the surface region.
    let frame = shell::capture_screenshot(&state).expect("capture_screenshot succeeded");
    let fw = state.output.physical_size.0 as usize;
    let fh = state.output.physical_size.1 as usize;
    assert_eq!(
        frame.len(),
        fw * fh * 4,
        "frame buffer size mismatch"
    );

    // The surface is anchored top-left, so check pixels at (10, 10) which should
    // be inside the 28px-tall surface. Red in RGBA = [255, 0, 0, 255].
    let px = 10usize;
    let py = 10usize;
    let idx = (py * fw + px) * 4;
    let r = frame[idx];
    let g = frame[idx + 1];
    let b = frame[idx + 2];
    let a = frame[idx + 3];

    assert!(
        r > 200 && g < 50 && b < 50 && a > 200,
        "CPU frame at ({}, {}) should be red from layer client buffer, got RGBA=({},{},{},{}). \
         The CPU composition path is not drawing client-drawn layer surfaces.",
        px, py, r, g, b, a
    );

    let _ = std::fs::remove_dir_all(&dir);
}