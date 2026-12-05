//! BL987: a covered app draws its next thumbnail only after a real wl_surface.frame callback.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend,
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    occlusion, shell,
    state::{CompositorState, OutputConfig, Rect},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    io::Write,
    os::fd::AsFd,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
    },
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: u32,
    callbacks: u32,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        c: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => c.compositor = Some(registry.bind(name, 4, qh, ())),
                "wl_shm" => c.shm = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => c.wm = Some(registry.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        c: &mut Self,
        xs: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xs.ack_configure(serial);
            c.configured += 1;
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        c: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.callbacks += 1;
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

fn commit(c: &Client, qh: &QueueHandle<Client>, surface: &wl_surface::WlSurface, rgba: [u8; 4]) {
    let mut file = tempfile::tempfile().unwrap();
    let bgra = [rgba[2], rgba[1], rgba[0], rgba[3]];
    file.write_all(&bgra.repeat(320 * 240)).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), 320 * 240 * 4, qh, ());
    let buffer = pool.create_buffer(0, 320, 240, 320 * 4, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, 320, 240);
    surface.commit();
}
enum Command {
    Arm,
    Poll,
    Update,
    Stop,
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}

#[test]
fn covered_wayland_client_updates_a_visible_switcher_thumbnail_after_frame_done() {
    let _environment = Environment(
        [
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
            "WAYLAND_DISPLAY",
        ]
        .into_iter()
        .map(|key| (key, sankasi_env::var_os(key)))
        .collect(),
    );
    for scale in [1, 2] {
        let runtime = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
        std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let output = OutputConfig {
            physical_size: (1280 * scale, 720 * scale),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        state.display_modes.reduced_motion = true;
        state.cursor_position = (-100.0, -100.0);
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let (commands, input) = mpsc::channel();
        let (ready, reports) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let connection = Connection::from_socket(client).unwrap();
            let mut queue = connection.new_event_queue::<Client>();
            let qh = queue.handle();
            connection.display().get_registry(&qh, ());
            let mut c = Client::default();
            queue.roundtrip(&mut c).unwrap();
            let surfaces: Vec<_> = ["BL987 background", "BL987 foreground"]
                .into_iter()
                .map(|title| {
                    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
                    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
                    let top = xs.get_toplevel(&qh, ());
                    top.set_title(title.into());
                    top.set_app_id("bl987-client".into());
                    surface.commit();
                    (surface, xs, top)
                })
                .collect();
            queue.roundtrip(&mut c).unwrap();
            assert_eq!(c.configured, 2);
            commit(&c, &qh, &surfaces[0].0, [220, 60, 40, 255]);
            commit(&c, &qh, &surfaces[1].0, [60, 180, 60, 255]);
            queue.roundtrip(&mut c).unwrap();
            ready.send(c.callbacks).unwrap();
            loop {
                match input.recv_timeout(Duration::from_secs(60)).unwrap() {
                    Command::Arm => {
                        c.callbacks = 0;
                        surfaces[0].0.frame(&qh, ());
                        surfaces[0].0.commit();
                        queue.roundtrip(&mut c).unwrap();
                    }
                    Command::Poll => {
                        queue.roundtrip(&mut c).unwrap();
                    }
                    Command::Update => {
                        let deadline = Instant::now() + Duration::from_secs(8);
                        while c.callbacks == 0 {
                            queue.roundtrip(&mut c).unwrap();
                            assert!(
                                Instant::now() < deadline,
                                "the covered client never received its preview frame callback"
                            );
                        }
                        commit(&c, &qh, &surfaces[0].0, [20, 110, 230, 255]);
                        queue.roundtrip(&mut c).unwrap();
                    }
                    Command::Stop => break,
                }
                ready.send(c.callbacks).unwrap();
            }
        });
        let mapped = Instant::now() + Duration::from_secs(10);
        loop {
            socket.poll_clients(&mut state).unwrap();
            if reports.try_recv().is_ok() {
                break;
            }
            assert!(!worker.is_finished(), "the real client failed during map");
            assert!(Instant::now() < mapped, "mapping timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        let back = state
            .windows
            .iter()
            .find(|(_, w)| w.title == "BL987 background")
            .map(|(id, _)| *id)
            .unwrap();
        let front = state
            .windows
            .iter()
            .find(|(_, w)| w.title == "BL987 foreground")
            .map(|(id, _)| *id)
            .unwrap();
        for window in state.windows.values_mut() {
            assert_eq!(
                window.client_pixels.as_ref().map(|p| (p.width, p.height)),
                Some((320, 240))
            );
            window.geometry = Rect {
                x: 100,
                y: 100,
                width: 320,
                height: 240,
            };
            window.maximized = false;
            window.fullscreen = false;
            window.tiled = false;
        }
        windows::activate(&mut state, back);
        windows::activate(&mut state, front);
        state.motion.active.clear();
        state.retained.entering.clear();
        assert!(occlusion::compute_occluded(&state).contains(&back));
        let exchange = |command, socket: &mut WaylandSocket, state: &mut CompositorState| {
            commands.send(command).unwrap();
            let deadline = Instant::now() + Duration::from_secs(6);
            loop {
                socket.poll_clients(state).unwrap();
                socket.send_frame_callbacks(
                    Some(backend::Presented::now(0)),
                    &occlusion::compute_callback_occluded(state),
                );
                if let Ok(count) = reports.try_recv() {
                    break count;
                }
                assert!(!worker.is_finished(), "the frame-driven client failed");
                assert!(
                    Instant::now() < deadline,
                    "a callback-gated client cannot update its visible thumbnail"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        assert_eq!(exchange(Command::Arm, &mut socket, &mut state), 0);
        for _ in 0..2 {
            assert_eq!(exchange(Command::Poll, &mut socket, &mut state), 0);
        }
        windows::switcher_step(&mut state, false, false);
        let switcher = state.switcher.clone().unwrap();
        let (_, cards, first) =
            shell::switcher::layout(switcher.order.len(), switcher.index, 1280, 720);
        let index = switcher.order.iter().position(|id| *id == back).unwrap();
        let card = cards[index - first];
        let sample = (
            card.x + card.width as i32 / 2,
            card.y + card.height as i32 / 3,
        );
        let pixel = |frame: &[u8]| -> [u8; 3] {
            let offset = ((sample.1 as u32 * scale * output.physical_size.0
                + sample.0 as u32 * scale)
                * 4) as usize;
            frame[offset..offset + 3].try_into().unwrap()
        };
        let gl = GlContext::new(None).expect("BL987 requires real headless EGL");
        let target =
            OffscreenTarget::new(&gl.gl, output.physical_size.0, output.physical_size.1).unwrap();
        let mut gpu =
            GpuCompositor::new(gl, Target::Offscreen(target), output.physical_size, true).unwrap();
        assert_eq!(
            pixel(&shell::capture_screenshot(&state).unwrap()),
            [220, 60, 40]
        );
        gpu.frame(&state, true, 0).unwrap();
        assert_eq!(pixel(&gpu.read_offscreen().unwrap()), [220, 60, 40]);
        let sequence = state.windows[&back].client_seq;
        assert!(exchange(Command::Update, &mut socket, &mut state) > 0);
        assert!(state.windows[&back].client_seq > sequence);
        assert_eq!(
            state.switcher.as_ref(),
            Some(&switcher),
            "the update requires no switcher navigation or reopening"
        );
        assert!(
            occlusion::compute_occluded(&state).contains(&back),
            "desktop culling remains active"
        );
        assert_eq!(
            pixel(&shell::capture_screenshot(&state).unwrap()),
            [20, 110, 230]
        );
        gpu.frame(&state, true, 0).unwrap();
        assert!(gpu.layered_frames >= 2);
        assert_eq!(
            pixel(&gpu.read_offscreen().unwrap()),
            [20, 110, 230],
            "the live native switcher layer must show the callback-driven update"
        );
        windows::switcher_cancel(&mut state);
        assert_eq!(exchange(Command::Arm, &mut socket, &mut state), 0);
        assert_eq!(
            exchange(Command::Poll, &mut socket, &mut state),
            0,
            "closing the preview restores callback throttling"
        );
        commands.send(Command::Stop).unwrap();
        worker.join().unwrap();
    }
}
