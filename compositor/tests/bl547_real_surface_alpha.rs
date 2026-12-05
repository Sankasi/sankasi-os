//! BL547: real alpha-modifier commits combine with live desktop.json policy.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured_count: u32,
    alpha: Option<wp_alpha_modifier_v1::WpAlphaModifierV1>,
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
                "wp_alpha_modifier_v1" => s.alpha = Some(r.bind(name, 1, qh, ())),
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

delegate_noop!(Client: ignore wp_alpha_modifier_v1::WpAlphaModifierV1);
delegate_noop!(Client: ignore wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1);
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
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
    top.set_app_id(format!("bl547-app-{idx}"));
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

enum Command {
    Prepare(u32),
    Commit,
    Factor(u32),
    Destroy,
    Stop,
}

fn check_frame(state: &CompositorState, expected: [u8; 3]) {
    let frame = sankasi_compositor::shell::capture_screenshot(state).unwrap();
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "bl547-opacity-{}-{}-{}.png",
        state.output.buffer_scale(),
        expected[0],
        expected[2]
    ));
    image::save_buffer(
        path,
        &frame,
        state.output.physical_size.0,
        state.output.physical_size.1,
        image::ColorType::Rgba8,
    )
    .unwrap();
    let k = state.output.buffer_scale();
    let at = (((320 * k) * state.output.physical_size.0 + 360 * k) * 4) as usize;
    for channel in 0..3 {
        assert!(
            frame[at + channel].abs_diff(expected[channel]) <= 1,
            "scale {}: composed {:?}, expected {expected:?}",
            state.output.scale,
            &frame[at..at + 3]
        );
    }
}

#[test]
fn real_surface_alpha_and_live_desktop_rules_blend_without_rewriting_buffers() {
    use sankasi_compositor::{config::platform_files, state::Rect};
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
    std::fs::create_dir(runtime.path().join("sankasi")).unwrap();
    let config_path = runtime.path().join("sankasi/desktop.json");
    std::fs::write(
        &config_path,
        r#"{"window_opacity_per_app":{"bl547-app-1":0.5}}"#,
    )
    .unwrap();
    for scale in [1.0, 2.0] {
        let output = OutputConfig {
            name: "BL547".into(),
            physical_size: ((900.0 * scale) as u32, (700.0 * scale) as u32),
            scale,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        // Restore the same real desktop.json before each density case.
        std::fs::write(
            &config_path,
            r#"{"window_opacity_per_app":{"bl547-app-1":0.5}}"#,
        )
        .unwrap();
        let mut state = CompositorState::new(output.clone());
        state.desktop_config = platform_files::load_desktop_settings();
        sankasi_compositor::window_opacity::apply_rules(
            &mut state,
            &platform_files::load_desktop_settings().window_opacity_per_app,
        );
        assert_eq!(
            state.desktop_config.window_opacity_for_app("bl547-app-1"),
            0.5
        );
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket
            .insert_client_as_for_tests(server, false, false)
            .unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let (applied_tx, applied_rx) = mpsc::channel();
        let client = std::thread::spawn(move || {
            let (_, mut q, qh, mut c) = connect(client);
            let back = make_window(&c, &qh, 0);
            let front = make_window(&c, &qh, 1);
            let mut modifier = Some(
                c.alpha
                    .as_ref()
                    .expect("advertise the real wp_alpha_modifier_v1 protocol")
                    .get_surface(&front.0, &qh, ()),
            );
            q.roundtrip(&mut c).unwrap();
            commit_buffer(&c, &qh, &back.0, [200, 0, 0, 255]);
            commit_buffer(&c, &qh, &front.0, [0, 0, 200, 255]);
            q.roundtrip(&mut c).unwrap();
            ready_tx.send(()).unwrap();
            loop {
                match command_rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                    Command::Prepare(alpha) => {
                        modifier.as_ref().unwrap().set_multiplier(alpha);
                        q.roundtrip(&mut c).unwrap();
                        applied_tx.send(()).unwrap();
                        continue;
                    }
                    Command::Commit => {}
                    Command::Factor(alpha) => modifier.as_ref().unwrap().set_multiplier(alpha),
                    Command::Destroy => modifier.take().unwrap().destroy(),
                    Command::Stop => break,
                }
                // State-only commit: no attach, damage or pixel repaint.
                front.0.commit();
                q.roundtrip(&mut c).unwrap();
                applied_tx.send(()).unwrap();
            }
        });
        let deadline = Instant::now() + Duration::from_secs(15);
        while ready_rx.try_recv().is_err() {
            socket.poll_clients(&mut state).unwrap();
            assert!(!client.is_finished(), "real alpha client failed");
            assert!(Instant::now() < deadline, "real clients failed to map");
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut ids: Vec<_> = state.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        assert_eq!(ids.len(), 2);
        for id in &ids {
            let window = state.windows.get_mut(id).unwrap();
            window.geometry = Rect {
                x: 200,
                y: 200,
                width: 320,
                height: 240,
            };
            window.maximized = false;
            window.fullscreen = false;
            window.chrome = false;
            window.ssd_radius = 0;
        }
        state.motion.active.clear();
        sankasi_compositor::windows::set_focus(&mut state, Some(ids[1]));
        for window in state.windows.values_mut() {
            window.focus_t = None;
        }
        socket.poll_clients(&mut state).unwrap();
        let original = state.windows[&ids[1]]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .clone();
        let sequence = state.windows[&ids[1]].client_seq;
        assert_eq!(
            sankasi_compositor::window_opacity::for_window(&state, ids[1]),
            0.5
        );
        assert!(!sankasi_compositor::occlusion::is_window_opaque(
            &state, ids[1]
        ));
        assert!(
            !sankasi_compositor::occlusion::compute_occluded(&state).contains(&ids[0]),
            "the blue background window must remain composed"
        );
        check_frame(&state, [100, 0, 100]);
        command_tx.send(Command::Prepare(u32::MAX / 2)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while applied_rx.try_recv().is_err() {
            socket.poll_clients(&mut state).unwrap();
            assert!(Instant::now() < deadline, "pending multiplier roundtrip");
        }
        socket.poll_clients(&mut state).unwrap();
        assert_eq!(
            sankasi_compositor::window_opacity::for_window(&state, ids[1]),
            0.5,
            "alpha state is double buffered until commit"
        );
        check_frame(&state, [100, 0, 100]);
        for (command, alpha, expected) in [
            (Command::Commit, 0.25, [50, 0, 150]),
            (Command::Factor(0), 0.0, [0, 0, 200]),
            (Command::Factor(u32::MAX), 0.5, [100, 0, 100]),
            (Command::Destroy, 0.5, [100, 0, 100]),
        ] {
            let signature = sankasi_compositor::gpu::base_signature(&state, None)
                .expect("settled frame signature");
            let scene = sankasi_compositor::windows::scene_key(&state);
            let before = sankasi_compositor::window_opacity::for_window(&state, ids[1]);
            command_tx.send(command).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            while applied_rx.try_recv().is_err() {
                socket.poll_clients(&mut state).unwrap();
                assert!(
                    Instant::now() < deadline,
                    "state-only alpha commit timed out"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            socket.poll_clients(&mut state).unwrap();
            let window = &state.windows[&ids[1]];
            assert!(
                (sankasi_compositor::window_opacity::for_window(&state, ids[1]) - alpha).abs()
                    < 0.00001
            );
            let pixels = sankasi_compositor::window_opacity::pixels(
                window,
                sankasi_compositor::window_opacity::for_window(&state, ids[1]),
            )
            .unwrap();
            assert!(
                pixels.pixels[3].abs_diff((alpha * 255.0).round() as u8) <= 1,
                "effective premultiplied pixels carry the requested alpha"
            );
            assert_eq!(
                window.client_seq, sequence,
                "alpha-only commits do not fake client buffer commits"
            );
            assert_eq!(
                window.client_pixels.as_ref().unwrap().pixels,
                original,
                "never accumulate opacity into original pixels"
            );
            if (before - alpha).abs() > 0.00001 {
                assert_ne!(
                    sankasi_compositor::gpu::base_signature(&state, None),
                    Some(signature),
                    "opacity invalidates a cached GPU frame"
                );
            }
            if (before - alpha).abs() > 0.00001 {
                assert_ne!(sankasi_compositor::windows::scene_key(&state), scene);
            }
            check_frame(&state, expected);
        }
        // The normal config loader supplies live values, without any new client buffer.
        for (value, expected) in [(0.8, [160, 0, 40]), (-0.5, [0, 0, 200]), (1.5, [200, 0, 0])] {
            std::fs::write(
                &config_path,
                format!("{{\"window_opacity_per_app\":{{\"bl547-app-1\":{value}}}}}"),
            )
            .unwrap();
            state.desktop_config = platform_files::load_desktop_settings();
            sankasi_compositor::window_opacity::apply_rules(
                &mut state,
                &platform_files::load_desktop_settings().window_opacity_per_app,
            );
            // BL2028: a rule changed under a showing window fades to its value (light.fade), so the frame is read once the fade has run
            sankasi_compositor::window_opacity::settle_scene(&mut state);
            socket.poll_clients(&mut state).unwrap();
            check_frame(&state, expected);
        }
        command_tx.send(Command::Stop).unwrap();
        client.join().unwrap();
    }
}
