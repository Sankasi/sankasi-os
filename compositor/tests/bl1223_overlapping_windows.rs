//! BL1223: two mapped Wayland windows retain rounded corners and swap elevation on focus.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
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
    configured_count: u32,
    last_maximized: bool,
    viewporter: Option<wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter>,
    fractional: Option<wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    preferred_scales: [u32; 2],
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
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3, qh, ())),
                "wp_viewporter" => s.viewporter = Some(r.bind(name, 1, qh, ())),
                "wp_fractional_scale_manager_v1" => s.fractional = Some(r.bind(name, 1, qh, ())),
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
    top.set_app_id(format!("leak-win-{}", idx));
    surface.commit();
    (surface, xs, top)
}

fn commit_buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
    color: [u8; 4],
) {
    use std::io::Write;
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(&color.repeat(320 * 240)).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), 320 * 240 * 4, qh, ());
    let buf = pool.create_buffer(0, 320, 240, 1280, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 320, 240);
    surface.commit();
}

#[test]
#[serial_test::serial]
fn overlapping_real_windows_swap_elevation_and_keep_fourteen_pixel_corners() {
    check_primary_overlapping_windows(false, true, false);
}

#[test]
#[serial_test::serial]
fn overlapping_real_windows_restore_corners_and_elevation_after_maximizing() {
    check_primary_overlapping_windows(true, true, false);
}

#[test]
#[serial_test::serial]
fn overlapping_real_windows_keep_distinct_elevation_and_corners_with_light_chrome() {
    check_primary_overlapping_windows(false, false, false);
}

#[test]
#[serial_test::serial]
fn overlapping_real_windows_restore_corners_and_elevation_after_minimizing() {
    check_primary_overlapping_windows(false, true, true);
}

fn check_primary_overlapping_windows(cycle_maximize: bool, dark: bool, cycle_minimize: bool) {
    use sankasi_compositor::state::{ClientBufferPixels, Rect, ShellKind, ShellSurfaceId};
    use sankasi_compositor::{layer_shell, shell, ssd, windows};
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("bl1223-{}", std::process::id()),
    );
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let output = OutputConfig {
            name: "BL1223".into(),
            physical_size: ((1100.0 * scale) as u32, (800.0 * scale) as u32),
            scale,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(output.clone());
        state.windows_dark = dark;
        let variant = if dark { "" } else { "light-" };
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let (_, mut q, qh, mut c) = connect(client);
            let a = make_window(&c, &qh, 0);
            let b = make_window(&c, &qh, 1);
            q.roundtrip(&mut c).unwrap();
            assert_eq!(c.configured_count, 2, "both real xdg surfaces configured");
            commit_buffer(&c, &qh, &a.0, [80, 150, 220, 255]);
            commit_buffer(&c, &qh, &b.0, [210, 160, 70, 255]);
            q.roundtrip(&mut c).unwrap();
            ready_tx.send(()).unwrap();
            while let Some(expected_maximized) = stop_rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                let previous = c.configured_count;
                q.roundtrip(&mut c).unwrap();
                assert!(c.configured_count > previous, "titlebar action must configure the real client");
                assert_eq!(c.last_maximized, expected_maximized,
                    "the real xdg_toplevel must receive the corresponding maximized state");
                ready_tx.send(()).unwrap();
            }
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            socket.poll_clients(&mut state).unwrap();
            if ready_rx.try_recv().is_ok() {
                break;
            }
            assert!(!thread.is_finished(), "real client failed");
            assert!(Instant::now() < deadline, "mapping timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        assert_eq!(ids.len(), 2);
        if cycle_maximize || cycle_minimize {
            // Finish the normal open-maximized policy before arranging the
            // floating review fixture. Otherwise its deferred toggle and the
            // titlebar toggle would cancel each other in the same frame.
            socket.apply_maximize_toggles(&mut state);
            assert!(state.pending_maximize_toggle.is_empty());
        }
        // Place actual mapped buffers in an overlapping floating arrangement. No fabricated client pixels.
        for (i, id) in ids.iter().enumerate() {
            let w = state.windows.get_mut(id).unwrap();
            let pixels = w.client_pixels.as_ref().expect("real SHM commit imported");
            assert_eq!((pixels.width, pixels.height), (320, 240));
            assert!(w.client_seq > 0);
            w.geometry = Rect {
                x: 200 + i as i32 * 220,
                y: 200 + i as i32 * 100,
                width: 320,
                height: 240,
            };
            w.maximized = false;
            w.fullscreen = false;
            w.tiled = false;
            w.chrome = true;
            assert_eq!(ssd::window_radius(w), 14);
        }
        if cycle_maximize {
            for id in &ids {
                let original = state.windows[id].geometry;
                let sequence = state.windows[id].client_seq;
                let original_pixels = state.windows[id].client_pixels.as_ref().unwrap().pixels.clone();
                for maximized in [true, false] {
                    state.pending_maximize_toggle.push(*id);
                    socket.apply_maximize_toggles(&mut state);
                    assert_eq!(state.windows[id].maximized, maximized);
                    assert_eq!(ssd::window_radius(&state.windows[id]), if maximized { 0 } else { 14 });
                    stop_tx.send(Some(maximized)).unwrap();
                    let deadline = Instant::now() + Duration::from_secs(20);
                    loop {
                        socket.poll_clients(&mut state).unwrap();
                        if ready_rx.try_recv().is_ok() { break; }
                        assert!(!thread.is_finished(), "real client configure failed");
                        assert!(Instant::now() < deadline, "maximize configure acknowledgement timed out");
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
                assert_eq!(state.windows[id].geometry, original, "restore must recover the floating rectangle");
                assert_eq!(state.windows[id].client_seq, sequence, "configure acknowledgements preserve mapped content");
                assert_eq!(state.windows[id].client_pixels.as_ref().unwrap().pixels, original_pixels);
            }
        }
        state.motion.active.clear();
        let bg = ShellSurfaceId(9123);
        layer_shell::register_layer_surface(
            &mut state,
            bg,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: 1100,
                height: 800,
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
                width: 1100,
                height: 800,
                scale: 1,
                pixels: vec![255; 1100 * 800 * 4],
            },
        );
        let pixel = |frame: &[u8], x: f64, y: f64| -> [u8; 3] {
            let n =
                ((((y * scale) as u32 * output.physical_size.0) + (x * scale) as u32) * 4) as usize;
            [frame[n], frame[n + 1], frame[n + 2]]
        };
        if cycle_minimize {
            let samples = [(250.0, 350.0), (680.0, 400.0)];
            let colors = [[220, 150, 80], [70, 160, 210]];
            for (i, id) in ids.iter().enumerate() {
                let geometry = state.windows[id].geometry;
                let sequence = state.windows[id].client_seq;
                windows::activate(&mut state, *id);
                state.motion.active.clear();
                let visible = shell::capture_screenshot(&state).unwrap();
                assert_eq!(pixel(&visible, samples[i].0, samples[i].1), colors[i]);

                windows::minimize(&mut state, *id);
                assert!(state.windows[id].minimized);
                assert!(!state.windows[id].focused);
                assert_ne!(state.focused_window, Some(*id));
                state.motion.active.clear();
                let hidden = shell::capture_screenshot(&state).unwrap();
                assert_eq!(pixel(&hidden, samples[i].0, samples[i].1), [255; 3],
                    "scale {scale}: minimizing must remove the actual client pixels");
                assert_eq!(pixel(&hidden, samples[1 - i].0, samples[1 - i].1), colors[1 - i],
                    "minimizing one client must preserve the other mapped window");

                // Dock and Alt+Tab use this same activation path to restore.
                windows::activate(&mut state, *id);
                assert!(!state.windows[id].minimized);
                assert!(state.windows[id].focused);
                assert_eq!(state.focused_window, Some(*id));
                assert_eq!(state.windows[id].geometry, geometry);
                assert_eq!(state.windows[id].client_seq, sequence);
                assert_eq!(ssd::window_radius(&state.windows[id]), 14);
                state.motion.active.clear();
                let restored = shell::capture_screenshot(&state).unwrap();
                assert_eq!(pixel(&restored, samples[i].0, samples[i].1), colors[i],
                    "scale {scale}: activation must restore the real client buffer");
            }
        }
        let mut gpu = (scale == 1.0 || scale == 2.0).then(|| {
            let gl = GlContext::new(None).expect("BL1223 GPU review requires surfaceless Mesa EGL on the build host");
            let (width, height) = output.physical_size;
            let target = OffscreenTarget::new(&gl.gl, width, height).unwrap();
            GpuCompositor::new(gl, Target::Offscreen(target), (width, height), true).unwrap()
        });
        let mut gpu_frames = Vec::new();
        let mut frames = Vec::new();
        for (i, focused) in ids.iter().enumerate() {
            windows::set_focus(&mut state, Some(*focused));
            for w in state.windows.values_mut() {
                w.focus_t = Some(Instant::now() - Duration::from_secs(1));
            }
            let frame = shell::capture_screenshot(&state).unwrap();
            assert_eq!(
                pixel(&frame, 470.0, 350.0),
                if i == 0 {
                    [220, 150, 80]
                } else {
                    [70, 160, 210]
                },
                "focus raises the actual client buffer"
            );
            // Inspect the foreground window: the rear one can lie beneath its graded shadow.
            for id in [focused] {
                let w = &state.windows[id];
                let x = w.geometry.x as f64;
                let y = (w.geometry.y + w.geometry.height as i32 - 2) as f64;
                // Uniform real client content must remain intact beyond the corner arc.
                let content = pixel(&frame, x + 14.0, y - 14.0);
                assert_ne!(
                    pixel(&frame, x, y),
                    content,
                    "outer bottom corner is clipped at scale {scale}"
                );
                assert_eq!(
                    pixel(&frame, x + 14.0, y),
                    content,
                    "14 px arc ends in intact client content at scale {scale}"
                );
                let right = x + w.geometry.width as f64 - 1.0;
                assert_ne!(pixel(&frame, right, y), content,
                    "outer right bottom corner is clipped at scale {scale}");
                assert_eq!(pixel(&frame, right - 14.0, y), content,
                    "the right 14 px arc preserves real client pixels at scale {scale}");
            }
            let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "bl1223-overlap-{variant}{}-focus-{i}.png",
                (scale * 100.0) as u32
            ));
            image::save_buffer(
                path,
                &frame,
                output.physical_size.0,
                output.physical_size.1,
                image::ColorType::Rgba8,
            )
            .unwrap();
            frames.push(frame);
            if let Some(gpu) = gpu.as_mut() {
                let previous = gpu.layered_frames;
                gpu.frame(&state, true, 0).unwrap();
                assert_eq!(gpu.layered_frames, previous + 1, "every GPU capture must use layered GL composition");
                let rendered = gpu.read_offscreen().unwrap();
                assert_eq!(pixel(&rendered, 470.0, 350.0), if i == 0 { [220, 150, 80] } else { [70, 160, 210] },
                    "GPU focus must raise the actual mapped client buffer");
                let w = &state.windows[focused];
                let x = w.geometry.x as f64;
                let bottom = (w.geometry.y + w.geometry.height as i32 - 2) as f64;
                let right = x + w.geometry.width as f64 - 1.0;
                let content = pixel(&rendered, x + 14.0, bottom - 14.0);
                assert_eq!(content, if i == 0 { [220, 150, 80] } else { [70, 160, 210] }, "GPU corner probes must inspect real client content");
                for (corner, inner) in [(x, x + 14.0), (right, right - 14.0)] {
                    assert_ne!(pixel(&rendered, corner, bottom), content, "GPU must clip the 14 px outer corner at scale {scale}");
                    assert_eq!(pixel(&rendered, inner, bottom), content, "GPU 14 px arc must preserve interior pixels at scale {scale}");
                }
                image::save_buffer(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                    "bl1223-overlap-{variant}{}-gpu-focus-{i}.png", (scale * 100.0) as u32)),
                    &rendered, output.physical_size.0, output.physical_size.1, image::ColorType::Rgba8).unwrap();
                gpu_frames.push(rendered);
            }
        }
        // Deactivating both actual clients must leave each at the same settled
        // e3 elevation it had while the other client was focused.
        windows::set_focus(&mut state, None);
        for w in state.windows.values_mut() {
            assert!(!w.focused, "clearing focus deactivates both mapped clients");
            w.focus_t = Some(Instant::now() - Duration::from_secs(1));
        }
        let unfocused = shell::capture_screenshot(&state).unwrap();
        let lum = |p: [u8; 3]| p.into_iter().map(u32::from).sum::<u32>();
        for (i, (x, bottom)) in [(250.0, 441.0), (680.0, 541.0)].into_iter().enumerate() {
            let mut distinct = 0;
            for distance in [12.0, 24.0, 40.0, 60.0] {
                let active = lum(pixel(&frames[i], x, bottom + distance));
                let inactive = lum(pixel(&frames[1 - i], x, bottom + distance));
                assert_eq!(pixel(&unfocused, x, bottom + distance),
                    pixel(&frames[1 - i], x, bottom + distance),
                    "scale {scale} window {i}: losing global focus must preserve its settled e3 shadow");
                assert!(
                    active <= inactive,
                    "scale {scale} window {i}: e4 {active} must be deeper than e3 {inactive}"
                );
                distinct += usize::from(active + 3 < inactive);
            }
            assert!(
                distinct >= 3,
                "scale {scale} window {i}: visibly distinct elevation at {distinct}/4 distances"
            );
        }
        if let Some(gpu) = gpu.as_mut() {
            let previous = gpu.layered_frames;
            gpu.frame(&state, true, 0).unwrap();
            assert_eq!(gpu.layered_frames, previous + 1, "clearing focus must still use layered GL composition");
            let gpu_unfocused = gpu.read_offscreen().unwrap();
            for (i, (x, bottom)) in [(250.0, 441.0), (680.0, 541.0)].into_iter().enumerate() {
                let mut distinct = 0;
                for distance in [12.0, 24.0, 40.0, 60.0] {
                    let active = lum(pixel(&gpu_frames[i], x, bottom + distance));
                    let inactive = lum(pixel(&gpu_frames[1 - i], x, bottom + distance));
                    assert_eq!(pixel(&gpu_unfocused, x, bottom + distance), pixel(&gpu_frames[1 - i], x, bottom + distance),
                        "GPU scale {scale} window {i}: losing global focus must preserve settled e3 pixels");
                    assert!(active <= inactive, "GPU scale {scale} window {i}: e4 {active} must be deeper than e3 {inactive}");
                    distinct += usize::from(active + 3 < inactive);
                }
                assert!(distinct >= 3, "GPU scale {scale} window {i}: distinct elevation at {distinct}/4 distances");
            }
        }
        stop_tx.send(None).unwrap();
        thread.join().unwrap();
    }
}

/// The backend enters a monitor view before drawing each secondary. Exercise
/// that exact CPU/GPU path with real mapped clients and a different anchor DPI.
#[test]
#[serial_test::serial]
fn overlapping_real_windows_keep_corners_and_elevation_on_a_negative_origin_hidpi_output() {
    use sankasi_compositor::state::{ClientBufferPixels, Rect, ShellKind, ShellSurfaceId};
    use sankasi_compositor::{layer_shell, shell, ssd, windows};
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("bl1223-secondary-{}", std::process::id()),
    );
    for scale in [1.25, 1.5, 1.75, 2.0] {
        let anchor = OutputConfig {
            name: "ANCHOR".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            ..Default::default()
        };
        let output = OutputConfig {
            name: "HIDPI-LEFT".into(),
            physical_size: ((1100.0 * scale) as u32, (800.0 * scale) as u32),
            scale,
            ..Default::default()
        };
        let origin = (-1100, -100);
        let mut state = CompositorState::new(anchor.clone());
        state.register_secondary_output(output.clone(), origin);
        let mut socket = WaylandSocket::bind_with_output(&anchor).unwrap();
        socket.add_output(&output, origin);
        socket.sync_window_outputs(&state);
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let (_, mut queue, qh, mut client) = connect(client);
            let a = make_window(&client, &qh, 100);
            let b = make_window(&client, &qh, 101);
            queue.roundtrip(&mut client).unwrap();
            assert_eq!(client.configured_count, 2);
            commit_buffer(&client, &qh, &a.0, [80, 150, 220, 255]);
            commit_buffer(&client, &qh, &b.0, [210, 160, 70, 255]);
            queue.roundtrip(&mut client).unwrap();
            ready_tx.send(()).unwrap();
            stop_rx.recv_timeout(Duration::from_secs(60)).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            socket.poll_clients(&mut state).unwrap();
            if ready_rx.try_recv().is_ok() {
                break;
            }
            assert!(
                !thread.is_finished() && Instant::now() < deadline,
                "secondary clients did not map"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        assert_eq!(ids.len(), 2);
        for (i, id) in ids.iter().enumerate() {
            let window = state.windows.get_mut(id).unwrap();
            let buffer = window.client_pixels.as_ref().expect("actual SHM pixels");
            assert_eq!((buffer.width, buffer.height), (320, 240));
            assert!(window.client_seq > 0);
            window.geometry = Rect {
                x: origin.0 + 200 + i as i32 * 220,
                y: origin.1 + 200 + i as i32 * 100,
                width: 320,
                height: 240,
            };
            window.chrome = true;
            window.maximized = false;
            window.fullscreen = false;
            window.tiled = false;
            assert_eq!(ssd::window_radius(window), 14);
        }
        state.motion.active.clear();
        let background = ShellSurfaceId(9124);
        layer_shell::register_layer_surface(
            &mut state,
            background,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: 1100,
                height: 800,
            },
            1,
            0,
            None,
            String::new(),
        );
        // Secondary wallpapers are decoded per monitor. A layer explicitly
        // bound to this output supplies a deterministic contrast desktop.
        state.shell_surfaces.get_mut(&background).unwrap().output_id =
            Some(sankasi_compositor::output::OutputId("sankasi-output-1".into()));
        layer_shell::set_layer_buffer(
            &mut state,
            background,
            ClientBufferPixels {
                width: 1100,
                height: 800,
                scale: 1,
                pixels: vec![255; 1100 * 800 * 4],
            },
        );
        let pixel = |frame: &[u8], x: f64, y: f64| -> [u8; 3] {
            let offset =
                (((y * scale) as u32 * output.physical_size.0 + (x * scale) as u32) * 4) as usize;
            [frame[offset], frame[offset + 1], frame[offset + 2]]
        };
        let lum = |p: [u8; 3]| p.into_iter().map(u32::from).sum::<u32>();
        let mut gpu = (scale == 2.0).then(|| {
            let gl =
                GlContext::new(None).expect("secondary GPU review requires headless EGL on the build host");
            let (w, h) = output.physical_size;
            let target = OffscreenTarget::new(&gl.gl, w, h).unwrap();
            GpuCompositor::new(gl, Target::Offscreen(target), (w, h), true).unwrap()
        });
        let mut frames = Vec::new();
        let mut gpu_frames = Vec::new();
        for (i, focused) in ids.iter().enumerate() {
            windows::set_focus(&mut state, Some(*focused));
            for window in state.windows.values_mut() {
                window.focus_t = Some(Instant::now() - Duration::from_secs(1));
            }
            let global: Vec<_> = ids.iter().map(|id| state.windows[id].geometry).collect();
            let view = state.enter_output_view(1).unwrap();
            let cpu = shell::compose_secondary_frame(&state, 1).unwrap();
            assert_eq!(
                pixel(&cpu, 10.0, 10.0),
                [255; 3],
                "the contrast backdrop must reach the actual monitor view"
            );
            assert_eq!(
                pixel(&cpu, 470.0, 350.0),
                if i == 0 {
                    [220, 150, 80]
                } else {
                    [70, 160, 210]
                },
                "focus raises the real client on the secondary output"
            );
            let window = &state.windows[focused];
            let x = window.geometry.x as f64;
            let bottom = (window.geometry.y + window.geometry.height as i32 - 2) as f64;
            let right = x + window.geometry.width as f64 - 1.0;
            let content = pixel(&cpu, x + 14.0, bottom - 14.0);
            assert_eq!(
                content,
                if i == 0 {
                    [220, 150, 80]
                } else {
                    [70, 160, 210]
                }
            );
            for (outer, inner) in [(x, x + 14.0), (right, right - 14.0)] {
                assert_ne!(
                    pixel(&cpu, outer, bottom),
                    content,
                    "secondary scale {scale}: outer corner must clip actual client pixels"
                );
                assert_eq!(
                    pixel(&cpu, inner, bottom),
                    content,
                    "secondary scale {scale}: the 14 px arc must end in intact client pixels"
                );
            }
            let edge = ssd::edge_rect(window);
            let top = edge.y as f64 + 1.0;
            for (outer, inner) in [
                (edge.x as f64, edge.x as f64 + 14.0),
                (
                    (edge.x + edge.width as i32 - 1) as f64,
                    (edge.x + edge.width as i32 - 15) as f64,
                ),
            ] {
                assert!(
                    lum(pixel(&cpu, outer, top)) > lum(pixel(&cpu, inner, top)) + 60,
                    "secondary scale {scale}: rounded top corners must expose the bright backdrop"
                );
            }
            image::save_buffer(
                std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                    "bl1223-secondary-{}-cpu-focus-{i}.png",
                    (scale * 100.0) as u32
                )),
                &cpu,
                output.physical_size.0,
                output.physical_size.1,
                image::ColorType::Rgba8,
            )
            .unwrap();
            if let Some(gpu) = gpu.as_mut() {
                let previous = gpu.layered_frames;
                gpu.frame(&state, true, 0).unwrap();
                assert_eq!(
                    gpu.layered_frames,
                    previous + 1,
                    "the secondary capture must use actual layered GL"
                );
                let rendered = gpu.read_offscreen().unwrap();
                assert_eq!(pixel(&rendered, 470.0, 350.0), pixel(&cpu, 470.0, 350.0));
                for (outer, inner) in [(x, x + 14.0), (right, right - 14.0)] {
                    assert_ne!(
                        pixel(&rendered, outer, bottom),
                        content,
                        "secondary GPU corner must clip the mapped buffer"
                    );
                    assert_eq!(
                        pixel(&rendered, inner, bottom),
                        content,
                        "secondary GPU must retain the client beyond the arc"
                    );
                }
                image::save_buffer(
                    std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                        .join(format!("bl1223-secondary-200-gpu-focus-{i}.png")),
                    &rendered,
                    output.physical_size.0,
                    output.physical_size.1,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                gpu_frames.push(rendered);
            }
            state.leave_output_view(view);
            assert_eq!(state.output.name, anchor.name);
            assert!(state.view_output.is_none());
            for (id, geometry) in ids.iter().zip(global) {
                assert_eq!(
                    state.windows[id].geometry, geometry,
                    "drawing must restore global negative-origin geometry"
                );
            }
            frames.push(cpu);
        }
        windows::set_focus(&mut state, None);
        for window in state.windows.values_mut() {
            window.focus_t = Some(Instant::now() - Duration::from_secs(1));
        }
        let view = state.enter_output_view(1).unwrap();
        let unfocused = shell::compose_secondary_frame(&state, 1).unwrap();
        let gpu_unfocused = gpu.as_mut().map(|gpu| {
            gpu.frame(&state, true, 0).unwrap();
            gpu.read_offscreen().unwrap()
        });
        state.leave_output_view(view);
        for (i, (x, bottom)) in [(250.0, 441.0), (680.0, 541.0)].into_iter().enumerate() {
            let mut distinct = 0;
            let mut gpu_distinct = 0;
            for distance in [12.0, 24.0, 40.0, 60.0] {
                let active = pixel(&frames[i], x, bottom + distance);
                let inactive = pixel(&frames[1 - i], x, bottom + distance);
                assert!(
                    lum(active) <= lum(inactive),
                    "secondary e4 must remain deeper than e3"
                );
                assert_eq!(
                    pixel(&unfocused, x, bottom + distance),
                    inactive,
                    "clearing focus must retain the secondary's settled e3 pixels"
                );
                distinct += usize::from(lum(active) + 3 < lum(inactive));
                if let Some(unfocused) = &gpu_unfocused {
                    let active = pixel(&gpu_frames[i], x, bottom + distance);
                    let inactive = pixel(&gpu_frames[1 - i], x, bottom + distance);
                    assert!(
                        lum(active) <= lum(inactive),
                        "secondary GPU e4 must remain deeper than e3"
                    );
                    assert_eq!(pixel(unfocused, x, bottom + distance), inactive);
                    gpu_distinct += usize::from(lum(active) + 3 < lum(inactive));
                }
            }
            assert!(
                distinct >= 3,
                "secondary scale {scale}: visibly distinct CPU e4/e3 at {distinct}/4 distances"
            );
            if gpu_unfocused.is_some() {
                assert!(
                    gpu_distinct >= 3,
                    "secondary GPU: visibly distinct elevation at {gpu_distinct}/4 distances"
                );
            }
        }
        stop_tx.send(()).unwrap();
        thread.join().unwrap();
    }
}

#[path = "support/bl1223_cx8_viewports.rs"]
mod cx8_viewports;
