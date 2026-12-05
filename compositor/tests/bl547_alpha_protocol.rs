//! BL547: actual wl_shm client and wp_alpha_modifier double buffering, over a
//! real lower window. JSON changes and protocol requests must change pixels.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    config::platform_files::{load_desktop_settings, LiveDesktop},
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
    window_opacity, windows,
};
use std::{
    collections::{BTreeSet, HashMap},
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::{
    wp::alpha_modifier::v1::client::{wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1},
    wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1},
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};
#[derive(Default, Clone)]
struct Observed {
    outputs: HashMap<u32, String>,
    entered: BTreeSet<u32>,
    scales: Vec<u32>,
    configures: Vec<(i32, i32, Vec<u32>)>,
}
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    alpha: Option<wp_alpha_modifier_v1::WpAlphaModifierV1>,
    configured: bool,
    fractional: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    observed: Arc<Mutex<Observed>>,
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
            ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(6), q, ())),
                "wl_output" => {
                    let _: wl_output::WlOutput = r.bind(name, version.min(4), q, ());
                }
                "wp_fractional_scale_manager_v1" => s.fractional = Some(r.bind(name, 1, q, ())),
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
        w: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            w.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        x: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(Client:ignore wl_compositor::WlCompositor);
delegate_noop!(Client:ignore wl_shm::WlShm);
delegate_noop!(Client:ignore wl_shm_pool::WlShmPool);

delegate_noop!(Client:ignore wl_buffer::WlBuffer);

delegate_noop!(Client:ignore wp_alpha_modifier_v1::WpAlphaModifierV1);
delegate_noop!(Client:ignore wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1);
delegate_noop!(Client:ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
impl Dispatch<wl_output::WlOutput, ()> for Client {
    fn event(
        s: &mut Self,
        o: &wl_output::WlOutput,
        e: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = e {
            s.observed
                .lock()
                .unwrap()
                .outputs
                .insert(o.id().protocol_id(), name);
        }
    }
}
impl Dispatch<wl_surface::WlSurface, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_surface::WlSurface,
        e: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_surface::Event::Enter { output } => {
                s.observed
                    .lock()
                    .unwrap()
                    .entered
                    .insert(output.id().protocol_id());
            }
            wl_surface::Event::Leave { output } => {
                s.observed
                    .lock()
                    .unwrap()
                    .entered
                    .remove(&output.id().protocol_id());
            }
            _ => {}
        }
    }
}
impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        e: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            s.observed.lock().unwrap().scales.push(scale);
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(
        s: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
            ..
        } = e
        {
            let states = states
                .chunks_exact(4)
                .map(|s| u32::from_ne_bytes(s.try_into().unwrap()))
                .collect();
            s.observed
                .lock()
                .unwrap()
                .configures
                .push((width, height, states));
        }
    }
}
#[path = "support/bl547_premultiplied.rs"]
mod premultiplied;

enum Op {
    Set(u32, bool),
    Commit,
    Destroy(bool),
    Stop,
}
struct Actor {
    tx: mpsc::Sender<Op>,
    ack: mpsc::Receiver<()>,
    stream: UnixStream,
    thread: Option<std::thread::JoinHandle<()>>,
    observed: Arc<Mutex<Observed>>,
}
impl Actor {
    fn spawn(path: &std::path::Path, format: wl_shm::Format) -> Self {
        Self::spawn_for(path, format, "bl547-opacity")
    }
    fn spawn_for(path: &std::path::Path, format: wl_shm::Format, app: &str) -> Self {
        let alpha = if format == wl_shm::Format::Xrgb8888 { 0 } else { 255 };
        Self::spawn_pixels(path, format, app, [220u8, 60, 20, alpha].repeat(320 * 200))
    }
    fn spawn_pixels(
        path: &std::path::Path,
        format: wl_shm::Format,
        app: &str,
        pixels: Vec<u8>,
    ) -> Self {
        assert_eq!(pixels.len(), 320 * 200 * 4);
        let app = app.to_string();
        let observed = Arc::new(Mutex::new(Observed::default()));
        let observation = observed.clone();
        let stream = UnixStream::connect(path).unwrap();
        let connection = stream.try_clone().unwrap();
        let (tx, rx) = mpsc::channel();
        let (ready, ack) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let conn = Connection::from_socket(connection).unwrap();
            let mut q = conn.new_event_queue();
            let h = q.handle();
            conn.display().get_registry(&h, ());
            let mut c = Client {
                observed: observation,
                ..Default::default()
            };
            q.roundtrip(&mut c).unwrap();
            let surface = c.compositor.as_ref().unwrap().create_surface(&h, ());
            let _fractional = c
                .fractional
                .as_ref()
                .unwrap()
                .get_fractional_scale(&surface, &h, ());
            let x = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &h, ());
            let top = x.get_toplevel(&h, ());
            top.set_app_id(app);
            top.set_title("BL547 protocol fixture".into());
            surface.commit();
            while !c.configured {
                q.roundtrip(&mut c).unwrap();
            }
            let mut f = tempfile::tempfile().unwrap();
            let (w, height) = (320, 200);
            f.write_all(&pixels).unwrap();
            let pool = c
                .shm
                .as_ref()
                .unwrap()
                .create_pool(f.as_fd(), w * height * 4, &h, ());
            let buffer = pool.create_buffer(0, w, height, w * 4, format, &h, ());
            let mut modifier = Some(
                c.alpha
                    .as_ref()
                    .expect("alpha-modifier global must be advertised")
                    .get_surface(&surface, &h, ()),
            );
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, w, height);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            ready.send(()).unwrap();
            while let Ok(op) = rx.recv() {
                match op {
                    Op::Set(value, commit) => {
                        modifier.as_ref().unwrap().set_multiplier(value);
                        if commit {
                            surface.commit();
                        }
                    }
                    Op::Commit => surface.commit(),
                    Op::Destroy(commit) => {
                        modifier.take().unwrap().destroy();
                        if commit {
                            surface.commit();
                        }
                    }
                    Op::Stop => {
                        ready.send(()).unwrap();
                        break;
                    }
                }
                q.roundtrip(&mut c).unwrap();
                ready.send(()).unwrap();
            }
        });
        Self {
            tx,
            ack,
            stream,
            thread: Some(thread),
            observed,
        }
    }
    fn wait(&self, socket: &mut WaylandSocket, state: &mut CompositorState) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            socket.poll_clients(state).unwrap();
            match self.ack.try_recv() {
                Ok(()) => return,
                Err(mpsc::TryRecvError::Disconnected) => panic!("real alpha client disconnected"),
                _ => {}
            }
            assert!(
                Instant::now() < deadline,
                "real alpha client did not acknowledge"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn command(&self, op: Op, socket: &mut WaylandSocket, state: &mut CompositorState) {
        self.tx.send(op).unwrap();
        self.wait(socket, state);
    }
}
impl Drop for Actor {
    fn drop(&mut self) {
        let _ = self.tx.send(Op::Stop);
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[test]
#[serial_test::serial]
fn bl547_real_alpha_protocol_commits_multiply_live_json_policy_and_restore_on_destroy() {
    for format in [wl_shm::Format::Argb8888, wl_shm::Format::Xrgb8888] {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        std::env::set_var("XDG_RUNTIME_DIR", dir.path());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
        std::env::set_var(
            "SANKASI_WAYLAND_SOCKET",
            format!("wayland-bl547-{}", std::process::id()),
        );
        let config = dir.path().join("config/sankasi/desktop.json");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(
            &config,
            r#"{"window_opacity_per_app":{"bl547-opacity":0.5},"other":"preserved"}"#,
        )
        .unwrap();
        let out = OutputConfig {
            physical_size: (640, 480),
            ..Default::default()
        };
        let mut state = CompositorState::new(out.clone());
        state.desktop_config = load_desktop_settings();
        window_opacity::apply_rules(&mut state, &load_desktop_settings().window_opacity_per_app);
        state.display_modes.reduced_motion = true;
        state.window_rules =
            toml::from_str("[[rules]]\napp_id='bl547-opacity'\nopacity=0.25\n").unwrap();
        let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
        windows::add_window(
            &mut state,
            WindowId(9999),
            "Under".into(),
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            "under".into(),
        );
        {
            let under = state.windows.get_mut(&WindowId(9999)).unwrap();
            under.chrome = false;
            under.ssd_radius = 0;
            under.client_pixels = Some(ClientBufferPixels {
                width: 640,
                height: 480,
                scale: 1,
                pixels: [180u8, 30, 20, 255].repeat(640 * 480),
            });
        }
        let client = Actor::spawn(socket.socket_path(), format);
        client.wait(&mut socket, &mut state);
        let id = *state
            .windows
            .iter()
            .find(|(_, w)| w.app_id == "bl547-opacity")
            .unwrap()
            .0;
        state.motion.active.clear();
        state.retained.entering.clear();
        let check = |state: &CompositorState, expected: [u8; 3], alpha: u8| {
            let ws = &state.windows[&id];
            let frame = capture_screenshot(state).unwrap();
            let x = (ws.geometry.x + 32) as usize;
            let y = (ws.geometry.y + 32) as usize;
            let i = (y * 640 + x) * 4;
            for c in 0..3 {
                assert!(
                    (frame[i + c] as i32 - expected[c] as i32).abs() <= 2,
                    "actual composed RGB {:?}, expected {:?}",
                    &frame[i..i + 4],
                    expected
                );
            }
            assert_eq!(
                window_opacity::pixels(ws, window_opacity::for_window(state, id))
                    .unwrap()
                    .pixels[3],
                alpha
            );
            assert_eq!(
                ws.client_pixels.as_ref().unwrap().pixels[3],
                255,
                "protocol state must not mutate source pixels"
            );
        };
        check(&state, [100, 45, 120], 128);
        let seq = state.windows[&id].client_seq;
        client.command(Op::Set(0, false), &mut socket, &mut state);
        check(&state, [100, 45, 120], 128);
        client.command(Op::Commit, &mut socket, &mut state);
        check(&state, [180, 30, 20], 0);
        assert_eq!(
            state.windows[&id].client_seq, seq,
            "alpha-only commit uses the retained buffer"
        );
        client.command(Op::Set(u32::MAX / 2, true), &mut socket, &mut state);
        check(&state, [140, 38, 70], 64);
        client.command(Op::Destroy(false), &mut socket, &mut state);
        check(&state, [140, 38, 70], 64);
        client.command(Op::Commit, &mut socket, &mut state);
        check(&state, [100, 45, 120], 128);
        let mut watch = LiveDesktop::new();
        std::fs::write(
            &config,
            r#"{"window_opacity_per_app":{"bl547-opacity":0.75},"other":"preserved"}"#,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            socket.poll_clients(&mut state).unwrap();
            if let Some(cfg) = watch.poll() {
                assert!(window_opacity::apply_rules(
                    &mut state,
                    &cfg.window_opacity_per_app
                ));
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        check(&state, [60, 53, 170], 191);
        assert!(window_opacity::apply_rules(&mut state, &Default::default()));
        check(&state, [140, 38, 70], 64);
        state.window_rules.rules.clear();
        // BL3705: the window-rules table is read when the rules are applied (the scene holds the fallback opacity), so clearing it behind
        // the scene's back changes nothing until the rules change again (a reload that changed a rule)
        window_opacity::apply_rules(&mut state, &std::collections::HashMap::from([("bl547-opacity".to_string(), 1.0)]));
        assert!(window_opacity::apply_rules(&mut state, &Default::default()));
        window_opacity::settle_scene(&mut state);
        check(&state, [20, 60, 220], 255);
        client.command(Op::Stop, &mut socket, &mut state);
    }
}

#[test]
#[serial_test::serial]
fn bl572_bound_workspace_move_notifies_the_real_client_of_output_scale_and_size() {
    use sankasi_compositor::state::{OutputId, OutputInfo};
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("wayland-bl572-{}", std::process::id()),
    );
    let first = OutputConfig {
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    };
    let second = OutputConfig {
        physical_size: (600, 450),
        scale: 1.5,
        ..Default::default()
    };
    let mut state = CompositorState::new(first.clone());
    state.outputs.push(OutputInfo {
        id: OutputId(9),
        config: second.clone(),
        position: (640, 0),
        active: true,
        primary: false,
    });
    state.display_modes.reduced_motion = true;
    state
        .pane
        .set_workspace_output(0, Some(state.outputs[0].id.0));
    state.pane.set_workspace_output(1, Some(9));
    assert!(sankasi_compositor::output_workspaces::switch(
        &mut state, 1, 1
    ));
    let mut socket = WaylandSocket::bind_with_output(&first).unwrap();
    socket.add_output(&second, (640, 0));
    let client = Actor::spawn_for(
        socket.socket_path(),
        wl_shm::Format::Argb8888,
        "bl572-output-client",
    );
    client.wait(&mut socket, &mut state);
    let id = state
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "bl572-output-client")
        .map(|(id, _)| *id)
        .unwrap();
    windows::set_window_workspace(&mut state, id, Some(0));
    {
        let w = state.windows.get_mut(&id).unwrap();
        w.chrome = false;
        w.fullscreen = false;
        w.maximized = false;
        w.geometry = Rect {
            x: 80,
            y: 80,
            width: 320,
            height: 200,
        };
    }
    let settle =
        |socket: &mut WaylandSocket, state: &mut CompositorState, scale: u32, output: &str| {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                socket.sync_window_outputs(state);
                socket.send_configures(state);
                socket.sync_window_list(state);
                client.command(Op::Commit, socket, state);
                let observed = client.observed.lock().unwrap().clone();
                let entered: Vec<_> = observed
                    .entered
                    .iter()
                    .filter_map(|id| observed.outputs.get(id).map(String::as_str))
                    .collect();
                if observed.scales.last() == Some(&scale) && entered == [output] {
                    return observed;
                }
                assert!(
                    Instant::now() < deadline,
                    "wire scales {:?}, entered {:?}, expected {scale} on {output}",
                    observed.scales,
                    entered
                );
            }
        };
    let before = settle(&mut socket, &mut state, 120, "sankasi-output-0");
    let configure_count = before.configures.len();
    assert!(windows::move_window_to_workspace(&mut state, id, 1));
    assert_eq!(
        state.windows[&id].geometry,
        Rect {
            x: 720,
            y: 80,
            width: 320,
            height: 200
        }
    );
    let right = settle(&mut socket, &mut state, 180, "sankasi-output-1");
    assert!(
        right.configures[configure_count..]
            .iter()
            .any(|(w, h, states)| (*w, *h) == (320, 200)
                && !states.contains(&u32::from(xdg_toplevel::State::Resizing))),
        "the move must configure size without an interactive-resize flag: {:?}",
        right.configures
    );
    assert!(windows::move_window_to_workspace(&mut state, id, 0));
    assert_eq!(state.windows[&id].geometry.x, 80);
    settle(&mut socket, &mut state, 120, "sankasi-output-0");
    client.command(Op::Stop, &mut socket, &mut state);
}
