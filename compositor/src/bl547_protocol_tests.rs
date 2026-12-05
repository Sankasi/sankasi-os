//! BL547: real SHM client + alpha-modifier commits, with measured composition.
use super::server;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use std::io::Write;
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::{
    wp::alpha_modifier::v1::client::{wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1},
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};

const APP: &str = "org.example.opacity";
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    alpha: Option<wp_alpha_modifier_v1::WpAlphaModifierV1>,
    configured: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wp_alpha_modifier_v1" => s.alpha = Some(r.bind(name, 1, q, ())),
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
        surface: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore wp_alpha_modifier_v1::WpAlphaModifierV1);
delegate_noop!(Client: ignore wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1);

enum Command {
    Commit,
    Destroy,
    Quit,
}
fn pump(
    server: &mut server::WaylandDisplay,
    state: &mut CompositorState,
    stages: &mpsc::Receiver<&str>,
    expected: &str,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        if let Ok(stage) = stages.try_recv() {
            assert_eq!(stage, expected);
            return;
        }
        assert!(
            Instant::now() < deadline,
            "real opacity client timed out at {expected}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn load_policy(state: &mut CompositorState, path: &std::path::Path, value: &str) {
    std::fs::write(path, value).unwrap();
    let config: crate::config::platform_files::DesktopConfig =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    crate::window_opacity::apply_rules(state, &config.window_opacity_per_app);
}
fn assert_pixels(state: &CompositorState, id: WindowId, expected_rgb: [u8; 3], expected_alpha: u8) {
    let window = &state.windows[&id];
    let frame = crate::shell::capture_screenshot(state).unwrap();
    let i = ((80 * state.output.physical_size.0 + 80) * 4) as usize;
    for channel in 0..3 {
        assert!(
            frame[i + channel].abs_diff(expected_rgb[channel]) <= 1,
            "real composition channel {channel}: {:?} vs {expected_rgb:?}",
            &frame[i..i + 4]
        );
    }
    assert_eq!(
        frame[i + 3],
        255,
        "composition over an opaque window remains opaque"
    );
    let client = crate::state::window_pixels(window).unwrap();
    assert_eq!(
        &client.pixels[..4],
        &[200, 80, 40, 255],
        "retained premultiplied client pixels are not rewritten"
    );
    let mut surface = vec![0u8; (128 * 96 * 4) as usize];
    crate::shell::blit_rgba_scaled_backdrop_with_opacity(
        &mut surface,
        128,
        96,
        (0, 0),
        (&client.pixels, client.width, client.height, client.scale),
        1,
        None,
        true,
        None,
        crate::window_opacity::for_window(state, id),
    );
    assert!(
        surface[3].abs_diff(expected_alpha) <= 1,
        "actual rendered surface alpha {} vs {expected_alpha}",
        surface[3]
    );
    for c in 0..3 {
        assert!(
            surface[c] <= surface[3],
            "scaled surface remains premultiplied"
        );
    }
}

#[test]
fn bl547_real_alpha_commits_multiply_live_app_rules_and_preserve_underlying_windows() {
    let config = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (320, 240),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    state.display_modes.reduced_transparency = true;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    load_policy(
        &mut state,
        &path,
        r#"{"window_opacity_per_app":{"org.example.opacity":0.5}}"#,
    );
    let back = WindowId(9000);
    let geometry = Rect {
        x: 40,
        y: 40,
        width: 128,
        height: 96,
    };
    crate::windows::add_window(
        &mut state,
        back,
        "Behind".into(),
        geometry,
        "org.example.background".into(),
    );
    let window = state.windows.get_mut(&back).unwrap();
    window.geometry = geometry;
    window.chrome = false;
    window.ssd_radius = 0;
    window.maximized = false;
    window.client_pixels = Some(ClientBufferPixels {
        width: 128,
        height: 96,
        scale: 1,
        pixels: [20, 60, 100, 255].repeat(128 * 96),
    });
    let mut server = server::WaylandDisplay::new(&config).unwrap();
    server.state.alpha_modifier_state =
        Some(smithay::wayland::alpha_modifier::AlphaModifierState::new::<
            server::WaylandServerState,
        >(&server.display.handle()));
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, false, false).unwrap();
    let (stage_tx, stage_rx) = mpsc::channel();
    let (command_tx, command_rx) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut queue = conn.new_event_queue::<Client>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Client::default();
        queue.roundtrip(&mut s).unwrap();
        let surface = s.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xdg = s.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_app_id(APP.into());
        surface.commit();
        while !s.configured {
            queue.roundtrip(&mut s).unwrap();
        }
        let mut file = tempfile::tempfile().unwrap();
        let pixels = [40u8, 80, 200, 255].repeat(128 * 96);
        file.write_all(&pixels).unwrap();
        let pool = s
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
        let buffer = pool.create_buffer(0, 128, 96, 128 * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 128, 96);
        surface.commit();
        queue.roundtrip(&mut s).unwrap();
        let alpha = s
            .alpha
            .as_ref()
            .expect("alpha modifier global must be advertised")
            .get_surface(&surface, &qh, ());
        alpha.set_multiplier(u32::MAX / 2);
        queue.roundtrip(&mut s).unwrap();
        stage_tx.send("pending").unwrap();
        while let Ok(command) = command_rx.recv() {
            let stage = match command {
                Command::Commit => "committed",
                Command::Destroy => {
                    alpha.destroy();
                    "destroyed"
                }
                Command::Quit => return,
            };
            surface.commit(); // Deliberately no attach and no damage.
            queue.roundtrip(&mut s).unwrap();
            stage_tx.send(stage).unwrap();
        }
    });
    pump(&mut server, &mut state, &stage_rx, "pending");
    let id = state
        .windows
        .values()
        .find(|w| w.app_id == APP)
        .expect("actual xdg client mapped")
        .id;
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry = geometry;
    window.chrome = false;
    window.ssd_radius = 0;
    window.maximized = false;
    let sequence = window.client_seq;
    assert_eq!(
        state.window_surface_alpha.get(&id).copied().unwrap_or(1.0),
        1.0,
        "set_multiplier is pending until surface.commit"
    );
    assert_eq!(
        crate::window_opacity::for_window(&state, id),
        0.5,
        "desktop.json rule applies at admission"
    );
    state.motion.active.clear();
    crate::windows::set_focus(&mut state, Some(id));
    assert_pixels(&state, id, [110, 70, 70], 128);
    command_tx.send(Command::Commit).unwrap();
    pump(&mut server, &mut state, &stage_rx, "committed");
    assert_eq!(
        state.window_surface_alpha[&id],
        (u32::MAX / 2) as f64 / u32::MAX as f64
    );
    assert_eq!(
        state.windows[&id].client_seq, sequence,
        "a multiplier-only commit retains the buffer"
    );
    assert_pixels(&state, id, [65, 65, 85], 64);
    load_policy(
        &mut state,
        &path,
        r#"{"window_opacity_per_app":{"org.example.opacity":0.8}}"#,
    );
    assert_pixels(&state, id, [92, 68, 76], 102);
    load_policy(&mut state, &path, r#"{"window_opacity_per_app":{}}"#);
    assert_pixels(&state, id, [110, 70, 70], 128);
    command_tx.send(Command::Destroy).unwrap();
    pump(&mut server, &mut state, &stage_rx, "destroyed");
    assert_eq!(
        state.window_surface_alpha.get(&id).copied().unwrap_or(1.0),
        1.0
    );
    assert_pixels(&state, id, [200, 80, 40], 255);
    command_tx.send(Command::Quit).unwrap();
    client.join().unwrap();
}
