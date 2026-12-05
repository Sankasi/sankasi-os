//! Odd-sized fractional client buffers exercise viewport sampling as well as output scaling.
use super::*;
use sankasi_compositor::state::{ClientBufferPixels, Rect, ShellKind, ShellSurfaceId};
use sankasi_compositor::{layer_shell, shell, ssd, windows};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

delegate_noop!(Client: ignore wp_viewporter::WpViewporter);
delegate_noop!(Client: ignore wp_viewport::WpViewport);
delegate_noop!(Client: ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, usize> for Client {
    fn event(
        client: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            client.preferred_scales[*index] = scale;
        }
    }
}

#[test]
#[serial_test::serial]
fn overlapping_viewported_clients_keep_corners_and_elevation_at_fractional_scales() {
    use std::io::Write;
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("bl1223-viewport-{}", std::process::id()),
    );
    for scale in [1.25_f64, 1.5, 1.75] {
        let output = OutputConfig {
            name: "BL1223-viewports".into(),
            physical_size: ((900.0 * scale) as u32, (700.0 * scale) as u32),
            scale,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let (_connection, mut queue, qh, mut c) = connect(client);
            let surfaces = [make_window(&c, &qh, 0), make_window(&c, &qh, 1)];
            let mut viewports = Vec::new();
            let mut fractional = Vec::new();
            for (i, (surface, xs, _)) in surfaces.iter().enumerate() {
                let viewport = c
                    .viewporter
                    .as_ref()
                    .expect("viewporter advertised")
                    .get_viewport(surface, &qh, ());
                viewport.set_destination(321, 241);
                xs.set_window_geometry(0, 0, 321, 241);
                fractional.push(
                    c.fractional
                        .as_ref()
                        .expect("fractional scale advertised")
                        .get_fractional_scale(surface, &qh, i),
                );
                viewports.push(viewport);
            }
            queue.roundtrip(&mut c).unwrap();
            assert_eq!(c.configured_count, 2);
            for (i, (surface, _, _)) in surfaces.iter().enumerate() {
                let (width, height) = (
                    (321.0 * scale).round() as i32,
                    (241.0 * scale).round() as i32,
                );
                let mut file = tempfile::tempfile().unwrap();
                let bgra = [[200, 100, 30, 255], [120, 170, 40, 255]][i];
                file.write_all(&bgra.repeat((width * height) as usize))
                    .unwrap();
                let pool =
                    c.shm
                        .as_ref()
                        .unwrap()
                        .create_pool(file.as_fd(), width * height * 4, &qh, ());
                let buffer = pool.create_buffer(
                    0,
                    width,
                    height,
                    width * 4,
                    wl_shm::Format::Argb8888,
                    &qh,
                    (),
                );
                surface.set_buffer_scale(1);
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, width, height);
                surface.commit();
            }
            queue.roundtrip(&mut c).unwrap();
            assert_eq!(c.preferred_scales, [(scale * 120.0).round() as u32; 2]);
            ready_tx.send(()).unwrap();
            stop_rx.recv_timeout(Duration::from_secs(90)).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            socket.poll_clients(&mut state).unwrap();
            if ready_rx.try_recv().is_ok() {
                break;
            }
            assert!(!thread.is_finished(), "fractional client failed");
            assert!(
                Instant::now() < deadline,
                "fractional client mapping timed out"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        assert_eq!(ids.len(), 2);
        for (i, id) in ids.iter().enumerate() {
            let window = state.windows.get_mut(id).unwrap();
            let pixels = window
                .client_pixels
                .as_ref()
                .expect("real fractional SHM imported");
            assert_eq!(
                (pixels.width, pixels.height, pixels.scale),
                (
                    (321.0 * scale).round() as u32,
                    (241.0 * scale).round() as u32,
                    1
                )
            );
            assert_eq!(
                window.client_dest,
                Some((321, 241)),
                "viewport destination survives import"
            );
            window.geometry = Rect {
                x: 100 + i as i32 * 180,
                y: 120 + i as i32 * 100,
                width: 321,
                height: 241,
            };
            window.maximized = false;
            window.fullscreen = false;
            window.tiled = false;
            window.chrome = true;
            assert_eq!(ssd::window_radius(window), 14);
        }
        state.motion.active.clear();
        let bg = ShellSurfaceId(912312);
        layer_shell::register_layer_surface(
            &mut state,
            bg,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: 900,
                height: 700,
            },
            1,
            0,
            None,
            String::new(),
        );
        layer_shell::set_layer_buffer(
            &mut state,
            bg,
            ClientBufferPixels {
                width: 900,
                height: 700,
                scale: 1,
                pixels: vec![255; 900 * 700 * 4],
            },
        );
        let pixel = |frame: &[u8], x: f64, y: f64| -> [u8; 3] {
            let offset =
                (((y * scale) as u32 * output.physical_size.0 + (x * scale) as u32) * 4) as usize;
            frame[offset..offset + 3].try_into().unwrap()
        };
        for dark in [true, false] {
            state.windows_dark = dark;
            let mut frames = Vec::new();
            for (i, focused) in ids.iter().enumerate() {
                windows::set_focus(&mut state, Some(*focused));
                for window in state.windows.values_mut() {
                    window.focus_t = Some(Instant::now() - Duration::from_secs(1));
                }
                let frame = shell::capture_screenshot(&state).unwrap();
                let color = [[30, 100, 200], [40, 170, 120]][i];
                assert_eq!(
                    pixel(&frame, 350.0, 280.0),
                    color,
                    "focus raises the viewport client"
                );
                let g = state.windows[focused].geometry;
                image::save_buffer(
                    std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                        "bl1223-viewport-{}-dark-{dark}-focus-{i}.png",
                        (scale * 100.0) as u32
                    )),
                    &frame,
                    output.physical_size.0,
                    output.physical_size.1,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                let title = ssd::titlebar_rect(&state.windows[focused]);
                assert!(
                    title.height > 0,
                    "the server draws the real client's titlebar"
                );
                let top = title.y as f64 + 2.0;
                // The accent ribbon occupies x+20..54 at the top; compare
                // with undecorated chrome beyond it, at the same vertical row.
                for (outer, inner, reference) in [
                    (g.x as f64, g.x as f64 + 14.0, g.x as f64 + 80.0),
                    (
                        (g.x + g.width as i32 - 1) as f64,
                        (g.x + g.width as i32 - 15) as f64,
                        (g.x + g.width as i32 - 41) as f64,
                    ),
                ] {
                    let chrome = pixel(&frame, reference, top);
                    assert_ne!(pixel(&frame, outer, top), chrome,
                        "fractional titlebar outer corner clipped: {scale}, dark={dark}, window={i}");
                    let inside = pixel(&frame, inner, top);
                    for channel in 0..3 {
                        assert!(inside[channel].abs_diff(chrome[channel]) <= 3,
                            "14px titlebar arc preserves its interior: {scale}, dark={dark}, window={i}, inside={inside:?}, reference={chrome:?}, title={title:?}, x={inner}, ref_x={reference}, y={top}");
                    }
                }
                let bottom = (g.y + g.height as i32 - 2) as f64;
                for (outer, inner) in [
                    (g.x as f64, g.x as f64 + 14.0),
                    (
                        (g.x + g.width as i32 - 1) as f64,
                        (g.x + g.width as i32 - 15) as f64,
                    ),
                ] {
                    assert_ne!(
                        pixel(&frame, outer, bottom),
                        color,
                        "fractional viewport outer corner clipped: {scale}, dark={dark}"
                    );
                    assert_eq!(
                        pixel(&frame, inner, bottom),
                        color,
                        "14px corner preserves fractional client interior: {scale}, dark={dark}"
                    );
                }
                // At two logical pixels above the bottom, these points straddle the 14 px corner. BL1550 made window corners continuous
                // above the 10 px small-control radius (fluid.md 11.3: a superellipse of exponent 3.2 in the corner square, not a
                // circle), so the corner's edge two rows up lies at x = 14 - (14^3.2 - 12^3.2)^(1/3.2) = 3.56 px from the side: x+2.5
                // is outside it, x+5.5 inside it, while a 20 px corner (edge at 6.48 px) would still clip x+5.5 and a square one would
                // not clip x+2.5. (The circle this once asserted put the edge at 6.8 px.) Checked on the raster, independently of
                // window_radius's metadata.
                assert_ne!(
                    pixel(&frame, g.x as f64 + 2.5, bottom),
                    color,
                    "14px continuous corner excludes x+2.5 near the bottom: {scale}, dark={dark}"
                );
                // (x+5.5 is within three device pixels of the corner's anti-aliased edge: the client colour to within two levels, never the
                // desktop behind it)
                let near = pixel(&frame, g.x as f64 + 5.5, bottom);
                assert!(
                    (0..3).all(|c| near[c].abs_diff(color[c]) <= 2),
                    "14px continuous corner includes x+5.5 near the bottom: {scale}, dark={dark}, got {near:?}, want {color:?}"
                );
                assert_eq!(
                    pixel(&frame, g.x as f64 + 10.0, bottom),
                    color,
                    "14px corner includes x+10 near the bottom: {scale}, dark={dark}"
                );
                frames.push(frame);
            }
            for (i, (x, bottom)) in [(130.0, 361.0), (580.0, 461.0)].into_iter().enumerate() {
                let mut distinct = 0;
                for distance in [12.0, 24.0, 40.0, 60.0] {
                    let luminance = |p: [u8; 3]| p.into_iter().map(u32::from).sum::<u32>();
                    let active = luminance(pixel(&frames[i], x, bottom + distance));
                    let inactive = luminance(pixel(&frames[1 - i], x, bottom + distance));
                    assert!(active <= inactive, "fractional client e4 must be deeper than e3: {scale}, dark={dark}, window={i}");
                    distinct += usize::from(active + 3 < inactive);
                }
                assert!(distinct >= 3, "fractional client elevations must be visibly distinct at 3/4 distances: {scale}, dark={dark}, window={i}, distinct={distinct}");
            }
        }
        stop_tx.send(()).unwrap();
        thread.join().unwrap();
    }
}
