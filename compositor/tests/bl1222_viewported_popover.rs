//! BL1222: real viewported layer popovers retain logical perimeter and GPU elevation.
#![cfg(feature = "wayland")]

use sankasi_compositor::{shell, gpu::{GlContext, GpuCompositor, OffscreenTarget, Target}};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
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
    viewporter: Option<wp_viewporter::WpViewporter>,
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
                "wp_viewporter" => s.viewporter = Some(r.bind(name, 1, qh, ())),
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

delegate_noop!(Client: ignore wp_viewporter::WpViewporter);
delegate_noop!(Client: ignore wp_viewport::WpViewport);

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
    done: impl Fn(&Client, &CompositorState) -> bool,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) && !done(c, state) {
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


fn attach_popover(c: &Client, qh: &QueueHandle<Client>, surface: &wl_surface::WlSurface, scale: u32) -> (wl_buffer::WlBuffer, std::fs::File) {
    let (width, height) = (400 * scale, 200 * scale);
    let mut pm = tiny_skia::Pixmap::new(width, height).unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let factor = 1.25 * scale as f32;
    sankasi_toolkit::controls_skia::fill_round_rect(&mut pm, factor, 0.0, 0.0, 320.0, 160.0, 10.0, theme.panel, 0.72);
    sankasi_toolkit::controls_skia::fill_round_rect(&mut pm, factor, 150.0, 70.0, 20.0, 20.0, 2.0, [203, 61, 96], 1.0);
    let mut bgra = pm.take();
    for p in bgra.chunks_exact_mut(4) { p.swap(0, 2); }
    let mut file = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut file, &bgra).unwrap();
    let pool = c.shm.as_ref().unwrap().create_pool(file.as_fd(), bgra.len() as i32, qh, ());
    let buffer = pool.create_buffer(0, width as i32, height as i32, (width * 4) as i32, wl_shm::Format::Argb8888, qh, ());
    surface.set_buffer_scale(scale as i32);
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, width as i32, height as i32);
    surface.commit();
    pool.destroy();
    (buffer, file)
}

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 4) as usize;
    frame[i..i + 3].try_into().unwrap()
}

#[test]
fn bl1222_viewported_popover_keeps_gpu_frame_shadow_and_resize_damage_at_its_logical_size() {
    let _guard = ENV.lock().unwrap();
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    for scale in [1, 2] {
        let (width, height) = (800 * scale, 600 * scale);
        let output = OutputConfig { physical_size: (width, height), scale: scale as f64, ..Default::default() };
        let mut state = CompositorState::new(output.clone());
        state.cursor_position = (-100.0, -100.0);
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let background = ShellSurfaceId(9_122_200);
        sankasi_compositor::layer_shell::register_layer_surface(&mut state, background, ShellKind::DesktopSurface,
            sankasi_compositor::state::Rect { x: 0, y: 0, width: 800, height: 600 }, 1, 0, None, String::new());
        sankasi_compositor::layer_shell::set_layer_buffer(&mut state, background,
            sankasi_compositor::state::ClientBufferPixels { width: 800, height: 600, scale: 1, pixels: vec![255; 800 * 600 * 4] });
        let gl = GlContext::new(None).expect("BL1222 requires surfaceless Mesa EGL on the build host");
        let target = OffscreenTarget::new(&gl.gl, width, height).unwrap();
        let mut gpu = GpuCompositor::new(gl, Target::Offscreen(target), (width, height), true).unwrap();
        gpu.frame(&state, true, 0).unwrap();
        let before = gpu.read_offscreen().unwrap();
        let (conn, mut q, mut client) = connect(socket.socket_path());
        serve(&conn, &mut q, &mut client, &mut socket, &mut state, 5000,
            |c, _| c.compositor.is_some() && c.shm.is_some() && c.layer_shell.is_some() && c.viewporter.is_some());
        let qh = q.handle();
        let surface = client.compositor.as_ref().unwrap().create_surface(&qh, ());
        let role = client.layer_shell.as_ref().unwrap().get_layer_surface(&surface, None, shell_proto::Layer::Overlay,
            "sankasi-calendar".into(), &qh, ());
        role.set_anchor(lsurf::Anchor::Top | lsurf::Anchor::Left);
        role.set_margin(100, 0, 0, 200);
        role.set_size(320, 160);
        role.set_exclusive_zone(-1);
        surface.commit();
        serve(&conn, &mut q, &mut client, &mut socket, &mut state, 5000, |c, _| c.configured);
        assert_eq!(client.configure_size, (320, 160));
        let viewport = client.viewporter.as_ref().unwrap().get_viewport(&surface, &qh, ());
        viewport.set_destination(320, 160);
        let _buffer = attach_popover(&client, &qh, &surface, scale);
        for (phase, (dest_w, dest_h)) in [(320u32, 160u32), (256, 128)].into_iter().enumerate() {
            state.wayland_dirty = false;
            if phase > 0 {
                // Change only the viewport, retaining the same committed SHM buffer.
                viewport.set_destination(dest_w as i32, dest_h as i32);
                surface.commit();
            }
            serve(&conn, &mut q, &mut client, &mut socket, &mut state, 5000, |_, s|
                s.shell_surfaces.values().any(|ss| ss.namespace == "sankasi-calendar"
                    && ss.client_pixels.is_some() && ss.client_dest == Some((dest_w, dest_h))));
            let panel = state.shell_surfaces.values().find(|ss| ss.namespace == "sankasi-calendar" && ss.client_pixels.is_some()).unwrap();
            assert_eq!(panel.client_dest, Some((dest_w, dest_h)), "the real wp_viewport commit must reach the compositor");
            let cb = panel.client_pixels.as_ref().unwrap();
            assert_eq!((cb.width, cb.height, cb.scale), (400 * scale, 200 * scale, scale));
            let (x, y) = (panel.geometry.x as u32, panel.geometry.y as u32);
            let center = ((x + dest_w / 2) * scale, (y + dest_h / 2) * scale);
            let cpu = shell::capture_screenshot(&state).unwrap();
            // BL3794: the marker is the client's [203, 61, 96] plus the surface's level lift (dark-elevation addendum 2, BL4082), which only brightens it
            let got = pixel(&cpu, width, center.0, center.1);
            assert!((0..3).all(|k| got[k] >= [203, 61, 96][k] && got[k] - [203, 61, 96][k] <= 32), "CPU viewport maps the marker to the logical center: {got:?}");
            let previous = gpu.layered_frames;
            assert!(state.wayland_dirty, "a committed destination change must schedule scene damage");
            // `full` means scene dirty (false is reserved for cursor-only frames).
            gpu.frame(&state, state.wayland_dirty, 0).unwrap();
            assert_eq!(gpu.layered_frames, previous + 1, "evidence must use layered GL, including the resize frame");
            let rendered = gpu.read_offscreen().unwrap();
            let got = pixel(&rendered, width, center.0, center.1);
            assert!((0..3).all(|k| got[k] >= [203, 61, 96][k] && got[k] - [203, 61, 96][k] <= 32), "GPU viewport marker must match the logical panel size at scale {scale}, phase {phase}: {got:?}");
            let contact = (y + dest_h + 2) * scale;
            let ambient = (y + dest_h + 24) * scale;
            let darkness = |row| pixel(&before, width, center.0, row)[0] as i32 - pixel(&rendered, width, center.0, row)[0] as i32;
            assert!(darkness(contact) > darkness(ambient) && darkness(ambient) > 0,
                "contact and ambient shadows must follow the viewport perimeter, not the larger buffer");
            if phase > 0 {
                let old_edge = ((x + 315) * scale, (y + 80) * scale);
                let actual = pixel(&rendered, width, old_edge.0, old_edge.1);
                let expected = pixel(&before, width, old_edge.0, old_edge.1);
                assert!((0..3).all(|c| actual[c].abs_diff(expected[c]) <= 1), "viewport-only shrink must clear old panel/shadow pixels: {actual:?} versus {expected:?}");
            }
            image::save_buffer(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bl1222-viewport-scale-{scale}-phase-{phase}.png")),
                &rendered, width, height, image::ColorType::Rgba8).unwrap();
        }
    }
}


#[test]
fn bl1222_viewport_damage_bounds_follow_logical_destination_and_round_outward() {
    use sankasi_compositor::{gpu::layers::client_part, state::{ClientBufferPixels, Rect}};
    let buffer = ClientBufferPixels { width: 400, height: 200, scale: 1, pixels: Vec::new() };
    for (scale, expected) in [(1, Rect { x: 279, y: 179, width: 18, height: 18 }),
                               (2, Rect { x: 558, y: 358, width: 36, height: 36 })] {
        let destination = Rect { x: 200 * scale as i32, y: 100 * scale as i32, width: 320 * scale, height: 160 * scale };
        assert_eq!(client_part(Some(&buffer), Some((100, 120)), Some((100, 120)), destination, scale), Some(expected));
    }
    assert_eq!(client_part(Some(&buffer), Some((1, 2)), Some((1, 2)),
        Rect { x: 200, y: 100, width: 320, height: 160 }, 1),
        Some(Rect { x: 199, y: 99, width: 4, height: 4 }), "subpixel damage keeps both touched destination pixels");
}

#[test]
fn bl1222_viewport_only_commits_invalidate_cached_composition_without_replacing_pixels() {
    use sankasi_compositor::{gpu, layer_shell, state::{ClientBufferPixels, Rect}};
    let mut state = CompositorState::new(OutputConfig::default());
    let id = ShellSurfaceId(91222);
    layer_shell::register_layer_surface(&mut state, id, ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: 400, height: 200 }, 1, 0, None, String::new());
    layer_shell::set_layer_buffer(&mut state, id, ClientBufferPixels {
        width: 400, height: 200, scale: 1, pixels: vec![255; 400 * 200 * 4],
    });
    let buffer_seq = state.shell_surfaces[&id].buffer_seq;
    let base = gpu::base_signature(&state, None);
    let background = gpu::layers::background_signature(&state);
    state.wayland_dirty = false;
    layer_shell::set_layer_destination(&mut state, id, Some((320, 160)));
    assert!(state.wayland_dirty);
    assert_eq!(state.shell_surfaces[&id].buffer_seq, buffer_seq, "metadata commits retain the imported buffer");
    assert_ne!(gpu::base_signature(&state, None), base);
    assert_ne!(gpu::layers::background_signature(&state), background);
    let resized_base = gpu::base_signature(&state, None);
    state.wayland_dirty = false;
    layer_shell::set_layer_destination(&mut state, id, Some((320, 160)));
    assert!(!state.wayland_dirty, "unchanged metadata must preserve idle frames");
    layer_shell::set_layer_destination(&mut state, id, None);
    assert!(state.wayland_dirty);
    assert_ne!(gpu::base_signature(&state, None), resized_base);
    assert_eq!(gpu::base_signature(&state, None), base, "unsetting restores the buffer's intrinsic mapping");
    assert_eq!(gpu::layers::background_signature(&state), background);
}
