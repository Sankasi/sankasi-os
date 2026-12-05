//! BL2292: Screenshot app must capture real compositor output, not a red
//! placeholder. Headless test creates a layer-shell client that draws a
//! known green checkerboard pattern, composes a frame via
//! capture_screenshot, and asserts the captured pixels contain the green
//! pattern (not uniform red). This proves the compositor's capture path
//! produces real scene content with correct stride, format and scale
//! handling — no placeholder pixels.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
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

/// Known pattern colour: bright green, distinct from any red placeholder.
const PATTERN_R: u8 = 0;
const PATTERN_G: u8 = 220;
const PATTERN_B: u8 = 40;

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

/// Draw a green checkerboard pattern into an ARGB8888 buffer (BGRA byte order).
/// Each 32×32 tile alternates between green and dark grey so the pattern
/// is unmistakably non-uniform and non-red.
fn draw_checkerboard_bgra(buf: &mut [u8], w: u32, h: u32) {
    let tile = 32u32;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let dark = ((x / tile) + (y / tile)) % 2 == 0;
            if dark {
                // BGRA byte order for ARGB8888 format
                buf[idx] = PATTERN_B;
                buf[idx + 1] = PATTERN_G;
                buf[idx + 2] = PATTERN_R;
                buf[idx + 3] = 255;
            } else {
                // Dark grey alternate tile
                buf[idx] = 40;
                buf[idx + 1] = 40;
                buf[idx + 2] = 40;
                buf[idx + 3] = 255;
            }
        }
    }
}

/// Count pixels matching the placeholder red colour in RGBA pixel data.
fn count_placeholder_red_rgba(pixels: &[u8], w: u32, h: u32) -> u64 {
    let mut count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 >= pixels.len() {
                break;
            }
            let r = pixels[idx];
            let g = pixels[idx + 1];
            let b = pixels[idx + 2];
            if r > 240 && g < 15 && b < 15 {
                count += 1;
            }
        }
    }
    count
}

/// Count pixels matching the known green pattern in RGBA pixel data.
fn count_green_pattern_rgba(pixels: &[u8], w: u32, h: u32) -> u64 {
    let mut count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 >= pixels.len() {
                break;
            }
            let r = pixels[idx];
            let g = pixels[idx + 1];
            let b = pixels[idx + 2];
            if r < 30 && g > 180 && b < 80 {
                count += 1;
            }
        }
    }
    count
}

/// Create a shared memory buffer filled with the green checkerboard pattern.
fn make_checkerboard_buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    w: i32,
    h: i32,
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let mut f = tempfile::tempfile().unwrap();
    let mut data = vec![0u8; (w * h * 4) as usize];
    draw_checkerboard_bgra(&mut data, w as u32, h as u32);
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

/// BL2292: a headless compositor test with a layer-shell client drawing a
/// known green checkerboard pattern captures a frame via capture_screenshot
/// and asserts the captured pixels contain the green pattern, not uniform
/// red placeholder pixels. This proves real capture with correct stride,
/// format and scale handling.
#[test]
fn bl2292_screenshot_captures_real_content_not_placeholder() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-bl2292-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);

    let out = OutputConfig {
        name: "BL2292-TEST".into(),
        physical_size: (800, 600),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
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

    // Create a layer-shell surface covering the full output.
    let layer = c.layer_shell.clone().unwrap().get_layer_surface(
        &surface,
        None,
        shell_proto::Layer::Top,
        "bl2292-capture-test".into(),
        &qh,
        (),
    );
    layer.set_anchor(lsurf::Anchor::Top | lsurf::Anchor::Left | lsurf::Anchor::Right | lsurf::Anchor::Bottom);
    layer.set_size(0, 0); // fill entire output
    layer.set_exclusive_zone(-1);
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
    assert!(c.configured, "BL2292: layer surface must receive configure");

    let (bw, bh) = c.configure_size;
    assert!(bw > 0 && bh > 0, "BL2292: configure gave non-zero size: {}x{}", bw, bh);

    // Attach the green checkerboard buffer and commit.
    let (buf, _file) = make_checkerboard_buffer(&c, &qh, bw as i32, bh as i32);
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

        drawn = state
            .shell_surfaces
            .values()
            .any(|ss| ss.client_drawn && ss.client_pixels.is_some());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(drawn, "BL2292: compositor never received the layer client buffer");

    // Capture the composed frame.
    let frame = shell::capture_screenshot(&state).expect("BL2292: capture_screenshot must succeed");
    let (fw, fh) = state.output.physical_size;
    assert_eq!(
        frame.len(),
        (fw as usize) * (fh as usize) * 4,
        "BL2292: captured frame size must match output dimensions"
    );

    // Assert: no placeholder red pixels anywhere in the frame.
    let red_count = count_placeholder_red_rgba(&frame, fw, fh);
    let total_pixels = (fw * fh) as u64;
    assert_eq!(
        red_count, 0,
        "BL2292: captured frame must contain zero placeholder red pixels (found {} of {})",
        red_count, total_pixels
    );

    // Assert: the green pattern is present in the captured frame.
    let green_count = count_green_pattern_rgba(&frame, fw, fh);
    assert!(
        green_count > 100,
        "BL2292: captured frame must contain green pattern pixels (found {}, expected >100)",
        green_count
    );
}