//! BL1223: viewport-only commits resize real overlapping floating-window chrome.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    configured_count: u32,
    last_maximized: bool,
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
                "wp_viewporter" => s.viewporter = Some(r.bind(name, 1, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        xs: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured_count += 1;
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wp_viewporter::WpViewporter);
delegate_noop!(Client: ignore wp_viewport::WpViewport);
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(
        client: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure { states, .. } = event {
            client.last_maximized = states.chunks_exact(4).any(|value| {
                u32::from_ne_bytes(value.try_into().unwrap()) == xdg_toplevel::State::Maximized as u32
            });
        }
    }
}
/// Connect and bind globals using a single event queue (matches HD6 pattern).
fn connect(
    stream: std::os::unix::net::UnixStream,
) -> (
    Connection,
    wayland_client::EventQueue<Client>,
    QueueHandle<Client>,
    Client,
) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, qh, c)
}

fn make_window(
    c: &Client,
    qh: &QueueHandle<Client>,
    idx: usize,
) -> (
    wl_surface::WlSurface,
    xdg_surface::XdgSurface,
    xdg_toplevel::XdgToplevel,
) {
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let top = xs.get_toplevel(qh, ());
    top.set_app_id(format!("bl1223-viewport-{}", idx));
    surface.commit();
    (surface, xs, top)
}

fn attach_pattern(c: &Client, qh: &QueueHandle<Client>, surface: &wl_surface::WlSurface, marker: bool)
    -> (wl_buffer::WlBuffer, std::fs::File) {
    use std::io::Write;
    let mut pixels = [110u8, 70, 40, 255].repeat(400 * 300);
    if marker {
        for y in 140..160 { for x in 190..210 {
            pixels[(y * 400 + x) * 4..(y * 400 + x) * 4 + 4].copy_from_slice(&[96, 61, 203, 255]);
        }}
    } else {
        pixels = [210u8, 160, 70, 255].repeat(400 * 300);
    }
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&pixels).unwrap();
    let pool = c.shm.as_ref().unwrap().create_pool(file.as_fd(), pixels.len() as i32, qh, ());
    let buffer = pool.create_buffer(0, 400, 300, 1600, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, 400, 300);
    surface.commit();
    pool.destroy();
    (buffer, file)
}

#[test]
#[serial_test::serial]
fn viewport_only_resizes_keep_real_floating_window_corners_and_elevation() {
    use sankasi_compositor::{layer_shell, shell, ssd, windows};
    use sankasi_compositor::state::{ClientBufferPixels, Rect, ShellKind, ShellSurfaceId};
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    for scale in [1u32, 2] {
        let output = OutputConfig { physical_size: (800 * scale, 600 * scale), scale: scale as f64, ..Default::default() };
        let mut state = CompositorState::new(output.clone());
        state.cursor_position = (-100.0, -100.0);
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket.insert_client_as_for_tests(server, true, false).unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (change_tx, change_rx) = mpsc::channel::<Option<(i32, i32)>>();
        let thread = std::thread::spawn(move || {
            let (_, mut queue, qh, mut client) = connect(client);
            let a = make_window(&client, &qh, 0);
            let b = make_window(&client, &qh, 1);
            queue.roundtrip(&mut client).unwrap();
            assert_eq!(client.configured_count, 2);
            let va = client.viewporter.as_ref().unwrap().get_viewport(&a.0, &qh, ());
            let vb = client.viewporter.as_ref().unwrap().get_viewport(&b.0, &qh, ());
            va.set_destination(320, 240);
            vb.set_destination(320, 240);
            let _buffers = (attach_pattern(&client, &qh, &a.0, true), attach_pattern(&client, &qh, &b.0, false));
            queue.roundtrip(&mut client).unwrap();
            ready_tx.send(()).unwrap();
            while let Ok(Some((w, h))) = change_rx.recv_timeout(Duration::from_secs(60)) {
                va.set_destination(w, h);
                a.0.commit(); // Retain the exact same SHM attachment.
                queue.roundtrip(&mut client).unwrap();
                ready_tx.send(()).unwrap();
            }
        });
        let pump = |socket: &mut WaylandSocket, state: &mut CompositorState| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                socket.poll_clients(state).unwrap();
                if ready_rx.try_recv().is_ok() { break; }
                assert!(!thread.is_finished() && Instant::now() < deadline, "real client commit timed out");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        pump(&mut socket, &mut state);
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        assert_eq!(ids.len(), 2);
        state.pending_maximize_toggle.clear();
        for (i, id) in ids.iter().enumerate() {
            let window = state.windows.get_mut(id).unwrap();
            window.geometry = Rect { x: 120 + i as i32 * 140, y: 140 + i as i32 * 80, width: 320, height: 240 };
            window.maximized = false;
            window.fullscreen = false;
            window.tiled = false;
            window.chrome = true;
        }
        let bg = ShellSurfaceId(9_122_300);
        layer_shell::register_layer_surface(&mut state, bg, ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: 800, height: 600 }, 0, 0, None, String::new());
        layer_shell::set_layer_buffer(&mut state, bg, ClientBufferPixels {
            width: 800, height: 600, scale: 1, pixels: vec![255; 800 * 600 * 4],
        });
        let gl = GlContext::new(None).expect("BL1223 requires surfaceless Mesa EGL");
        let target = OffscreenTarget::new(&gl.gl, 800 * scale, 600 * scale).unwrap();
        let mut gpu = GpuCompositor::new(gl, Target::Offscreen(target), output.physical_size, true).unwrap();
        let pixel = |frame: &[u8], x: i32, y: i32| -> [u8; 3] {
            let i = (((y as u32 * scale) * (800 * scale) + x as u32 * scale) * 4) as usize;
            frame[i..i + 3].try_into().unwrap()
        };
        let retained_pixels = state.windows[&ids[0]].client_pixels.as_ref().unwrap().pixels.clone();
        for (phase, dest) in [(320u32, 240u32), (256, 192), (200, 150), (320, 240)].into_iter().enumerate() {
            if phase > 0 {
                state.wayland_dirty = false;
                change_tx.send(Some((dest.0 as i32, dest.1 as i32))).unwrap();
                pump(&mut socket, &mut state);
                assert!(state.wayland_dirty, "a viewport-only commit must schedule composition");
            }
            let window = &state.windows[&ids[0]];
            assert_eq!(window.client_dest, Some(dest), "the real viewport-only commit must update window mapping");
            assert_eq!((window.geometry.width, window.geometry.height), dest, "the floating frame must follow committed logical size");
            assert_eq!((window.geometry.x, window.geometry.y), (120, 140), "resizing must preserve the floating position");
            let buffer = window.client_pixels.as_ref().unwrap();
            assert_eq!((buffer.width, buffer.height), (400, 300), "no new buffer was attached");
            assert_eq!(buffer.pixels, retained_pixels, "metadata commits must retain the original client pixels, including after GPU readback");
            assert_eq!(ssd::window_radius(window), 14);
            windows::set_focus(&mut state, Some(ids[0]));
            state.motion.active.clear();
            for w in state.windows.values_mut() { w.focus_t = Some(Instant::now() - Duration::from_secs(1)); }
            let cpu = shell::capture_screenshot(&state).unwrap();
            let previous = gpu.layered_frames;
            gpu.frame(&state, true, 0).unwrap();
            assert_eq!(gpu.layered_frames, previous + 1);
            let rendered = gpu.read_offscreen().unwrap();
            for (backend, frame) in [("cpu", &cpu), ("gpu", &rendered)] {
                image::save_buffer(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bl1223-viewport-{backend}-scale-{scale}-phase-{phase}.png")),
                    frame, 800 * scale, 600 * scale, image::ColorType::Rgba8).unwrap();
            }
            // Idle residency keeps raw pixels on the GPU. The viewport must
            // still size drawing and corner clipping, then survive the next commit.
            let idle = Instant::now();
            gpu.release_idle(&mut state, idle);
            assert!(gpu.release_idle(&mut state, idle + Duration::from_secs(3)) >= 1);
            assert!(state.windows[&ids[0]].client_released);
            assert!(state.windows[&ids[0]].client_pixels.as_ref().unwrap().pixels.is_empty());
            gpu.frame(&state, true, 0).unwrap();
            let resident = gpu.read_offscreen().unwrap();
            for (backend, frame) in [("CPU", &cpu), ("GPU", &rendered), ("resident GPU", &resident)] {
                assert_eq!(pixel(frame, 120 + dest.0 as i32 / 2, 140 + dest.1 as i32 / 2), [203, 61, 96],
                    "viewport resize must move the actual client marker to the new logical centre");
                let bottom = 140 + dest.1 as i32 - 2;
                let right = 120 + dest.0 as i32 - 1;
                for (corner, inner) in [(120, 134), (right, right - 14)] {
                    assert_ne!(pixel(frame, corner, bottom), [40, 70, 110], "{backend} scale={scale} phase={phase} corner={corner}: the outer 14 px corner stays clipped");
                    assert_eq!(pixel(frame, inner, bottom), [40, 70, 110], "{backend} scale={scale} phase={phase}: the 14 px arc preserves real client pixels");
                }
                assert_eq!(pixel(frame, 550, 320), [70, 160, 210], "the overlapping rear window must remain intact");
            }
            windows::set_focus(&mut state, None);
            for w in state.windows.values_mut() { w.focus_t = Some(Instant::now() - Duration::from_secs(1)); }
            let inactive = shell::capture_screenshot(&state).unwrap();
            gpu.frame(&state, true, 0).unwrap();
            let inactive_gpu = gpu.read_offscreen().unwrap();
            assert!(pixel(&cpu, 100, 204)[0] < pixel(&inactive, 100, 204)[0], "active e4 must be stronger than inactive e3 after resize");
            assert!(pixel(&rendered, 100, 204)[0] < pixel(&inactive_gpu, 100, 204)[0], "GPU elevation must follow focus after resize");
        }
        change_tx.send(None).unwrap();
        thread.join().unwrap();
    }
}
