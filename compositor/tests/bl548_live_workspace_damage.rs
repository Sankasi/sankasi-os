//! BL548: live SHM damage reaches CPU/Mesa workspace previews and the native bar response.
#![cfg(feature = "wayland")]
use base64::Engine;
use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    shell::overview,
    state::{CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    fs::File,
    os::{fd::AsFd, unix::fs::FileExt},
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const W: u32 = 1280;
const H: u32 = 720;
const CW: u32 = 640;
const CH: u32 = 360;
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    releases: usize,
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
                "wl_compositor" => s.compositor = Some(r.bind(name, 4.min(version), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        o: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            o.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        o: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            o.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_buffer::WlBuffer,
        e: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = e {
            s.releases += 1;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
struct Surface {
    surface: wl_surface::WlSurface,
    _xdg: xdg_surface::XdgSurface,
    _top: xdg_toplevel::XdgToplevel,
    _buffer: wl_buffer::WlBuffer,
    file: File,
}
struct Peer {
    conn: Connection,
    q: wayland_client::EventQueue<Client>,
    client: Client,
    surface: Option<Surface>,
}
struct World {
    state: CompositorState,
    socket: WaylandSocket,
    peers: Vec<Peer>,
    scale: u32,
}
impl World {
    fn new(scale: u32) -> Self {
        let mut world = Self {
            state: CompositorState::new(OutputConfig {
                physical_size: (W * scale, H * scale),
                scale: scale as f64,
                ..Default::default()
            }),
            socket: WaylandSocket::bind_headless(),
            peers: Vec::new(),
            scale,
        };
        world.socket.set_output(&world.state.output);
        world
    }
    fn tick(&mut self) {
        for p in &self.peers {
            p.conn.flush().unwrap();
        }
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.send_configures(&mut self.state);
        sankasi_compositor::workspace_thumbnails::tick(&self.state);
        for p in &mut self.peers {
            if let Some(g) = p.q.prepare_read() {
                let _ = g.read();
            }
            p.q.dispatch_pending(&mut p.client).unwrap();
        }
    }
    #[track_caller]
    fn until(&mut self, condition: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            self.tick();
            if condition(self) {
                return;
            }
            assert!(Instant::now() < end, "real preview client timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn add(&mut self, top: bool) -> WindowId {
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        self.socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let n = self.peers.len();
        self.peers.push(Peer {
            conn,
            q,
            client: Client::default(),
            surface: None,
        });
        self.until(|s| {
            let p = &s.peers[n].client;
            p.compositor.is_some() && p.shm.is_some() && p.wm.is_some()
        });
        let p = &self.peers[n];
        let q = p.q.handle();
        let surface = p.client.compositor.as_ref().unwrap().create_surface(&q, ());
        let xdg = p
            .client
            .wm
            .as_ref()
            .unwrap()
            .get_xdg_surface(&surface, &q, ());
        let role = xdg.get_toplevel(&q, ());
        let app = if top {
            "bl548-live-top"
        } else {
            "bl548-live-bottom"
        };
        role.set_app_id(app.into());
        surface.commit();
        self.until(|s| s.peers[n].client.configured);
        let (bw, bh) = (CW * self.scale, CH * self.scale);
        let file = tempfile::tempfile().unwrap();
        let pixels = pattern(bw, bh, top, false);
        file.write_all_at(&pixels, 0).unwrap();
        let pool = self.peers[n].client.shm.as_ref().unwrap().create_pool(
            file.as_fd(),
            pixels.len() as i32,
            &q,
            (),
        );
        let buffer = pool.create_buffer(
            0,
            bw as i32,
            bh as i32,
            (bw * 4) as i32,
            wl_shm::Format::Argb8888,
            &q,
            (),
        );
        surface.set_buffer_scale(self.scale as i32);
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, bw as i32, bh as i32);
        surface.commit();
        pool.destroy();
        self.peers[n].surface = Some(Surface {
            surface,
            _xdg: xdg,
            _top: role,
            _buffer: buffer,
            file,
        });
        self.until(|s| {
            s.state
                .windows
                .values()
                .any(|w| w.app_id == app && w.client_pixels.is_some())
                && s.peers[n].client.releases > 0
        });
        *self
            .state
            .windows
            .iter()
            .find(|(_, w)| w.app_id == app)
            .unwrap()
            .0
    }
    fn bar_images(&mut self) -> (String, Vec<Vec<u8>>) {
        let (send, receive) = std::sync::mpsc::channel();
        // The launch handler grants the native bar shell identity before calling
        // this same request/cache path; that credential gate has separate tests.
        let worker = std::thread::spawn(move || {
            send.send(sankasi_compositor::workspace_thumbnails::request(
                "ws-thumbs",
                true,
            ))
            .unwrap();
        });
        let end = Instant::now() + Duration::from_secs(5);
        let answer = loop {
            self.tick();
            if let Ok(answer) = receive.try_recv() {
                break answer;
            }
            assert!(
                Instant::now() < end,
                "native bar thumbnail request timed out"
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        worker.join().unwrap();
        let mut words = answer.split_whitespace();
        assert_eq!(
            words.next(),
            Some("ok"),
            "native bar rejected request: {answer}"
        );
        let count: usize = words.next().unwrap().parse().unwrap();
        assert_eq!(count, self.state.pane.workspaces().len());
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(words.next().unwrap())
            .unwrap();
        assert_eq!(bytes.len(), count * 64 * 40 * 4);
        let images = bytes
            .chunks_exact(64 * 40 * 4)
            .map(|p| p.to_vec())
            .collect();
        (answer, images)
    }
    fn damage_top(&mut self, id: WindowId) {
        let before = self.state.windows[&id].client_seq;
        let releases = self.peers[1].client.releases;
        let (bw, bh) = (CW * self.scale, CH * self.scale);
        let px = pattern(bw, bh, true, true);
        let s = self.peers[1].surface.as_ref().unwrap();
        // Reuse the released buffer, repaint only its right third, and send exactly that damage.
        let x = 2 * bw / 3;
        for y in 0..bh {
            let start = ((y * bw + x) * 4) as usize;
            let end = ((y + 1) * bw * 4) as usize;
            s.file.write_all_at(&px[start..end], start as u64).unwrap();
        }
        s.surface.attach(Some(&s._buffer), 0, 0);
        s.surface
            .damage_buffer(x as i32, 0, (bw - x) as i32, bh as i32);
        s.surface.commit();
        self.until(|s| {
            s.state.windows[&id].client_seq != before && s.peers[1].client.releases > releases
        });
        assert!(
            self.state.wayland_dirty,
            "inactive client damage must request a desktop frame"
        );
    }
}
fn pattern(w: u32, h: u32, top: bool, changed: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..h {
        for x in 0..w {
            let rgba = if !top {
                [210, 40, 60, 255]
            } else if x < w / 3 {
                [0, 0, 0, 0]
            } else if x < 2 * w / 3 {
                [0, 100, 0, 128]
            } else if changed {
                [40, 70, 220, 255]
            } else {
                [30, 200, 80, 255]
            };
            out.extend_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);
        }
    }
    out
}
fn piece(state: &CompositorState, s: u32) -> overview::Piece {
    overview::pieces(state, W * s, H * s, s)
        .into_iter()
        .find(|p| p.part == overview::Part::Strips)
        .unwrap()
}
fn sample(
    px: &[u8],
    width: u32,
    origin: (i32, i32),
    strip: Rect,
    scale: u32,
    part: u32,
) -> [u8; 3] {
    let gx = (strip.x as f64
        + (160.0 + CW as f64 * (part as f64 + 0.5) / 3.0) * strip.width as f64 / W as f64)
        * scale as f64;
    let gy = (strip.y as f64 + 280.0 * strip.height as f64 / H as f64) * scale as f64;
    let i =
        ((gy as i32 - origin.1) as usize * width as usize + (gx as i32 - origin.0) as usize) * 4;
    px[i..i + 3].try_into().unwrap()
}
fn sample_bar(image: &[u8], part: u32) -> [u8; 3] {
    let x = ((160.0 + CW as f64 * (part as f64 + 0.5) / 3.0) * 64.0 / W as f64) as usize;
    let y = (280.0 * 40.0 / H as f64) as usize;
    image[(y * 64 + x) * 4..(y * 64 + x) * 4 + 3]
        .try_into()
        .unwrap()
}
fn expect(actual: [u8; 3], wanted: [u8; 3], label: &str) {
    assert!(
        actual.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 1),
        "{label}: {actual:?} expected {wanted:?}"
    );
}
#[test]
#[serial_test::serial(gpu)]
fn real_client_transparency_and_partial_damage_reach_cpu_and_gpu_workspace_previews() {
    for scale in [1, 2] {
        let mut f = World::new(scale);
        let bottom = f.add(false);
        let top = f.add(true);
        for id in [bottom, top] {
            windows::move_window_to_workspace(&mut f.state, id, 1);
        }
        for id in [bottom, top] {
            let w = f.state.windows.get_mut(&id).unwrap();
            w.chrome = false;
            w.maximized = false;
            w.ssd_radius = 0;
            w.geometry = Rect {
                x: 160,
                y: 100,
                width: CW,
                height: CH,
            };
        }
        f.state.motion.active.clear();
        f.state.retained.entering.clear();
        assert_eq!(f.state.pane.active_workspace(), 0);
        assert!(!windows::is_window_visible(&f.state, top));
        overview::open(&mut f.state);
        f.state.overview.as_mut().unwrap().opened = Instant::now() - Duration::from_secs(1);
        let strip = overview::layout_now(&f.state).unwrap().strips[1];
        let first = piece(&f.state, scale);
        let expected = [[210, 40, 60], [105, 120, 30], [30, 200, 80]];
        for n in 0..3 {
            expect(
                sample(
                    &first.px,
                    first.rect.width,
                    (first.rect.x, first.rect.y),
                    strip,
                    scale,
                    n,
                ),
                expected[n as usize],
                "GPU upload preview before damage",
            );
        }
        let (bar_before, _) = f.bar_images();
        assert_eq!(
            f.bar_images().0,
            bar_before,
            "unchanged client commits keep the native bar response stable"
        );
        let gl = GlContext::new(None).expect("BL548 requires Mesa surfaceless EGL on the build host");
        let target = OffscreenTarget::new(&gl.gl, W * scale, H * scale).unwrap();
        let mut gpu =
            GpuCompositor::new(gl, Target::Offscreen(target), (W * scale, H * scale), true)
                .unwrap();
        for changed in [false, true] {
            if changed {
                f.state.wayland_dirty = false;
                f.damage_top(top);
            }
            let cpu = sankasi_compositor::shell::capture_screenshot(&f.state).unwrap();
            let layered_before = gpu.layered_frames;
            gpu.frame(&f.state, f.state.wayland_dirty, 0).unwrap();
            assert_eq!(
                gpu.layered_frames,
                layered_before + 1,
                "every preview frame must exercise layered overview rendering"
            );
            let frame = gpu.read_offscreen().unwrap();
            for (backend, px) in [("CPU", &cpu), ("GPU", &frame)] {
                for n in 0..3 {
                    let want = if changed && n == 2 {
                        [40, 70, 220]
                    } else {
                        expected[n as usize]
                    };
                    expect(
                        sample(px, W * scale, (0, 0), strip, scale, n),
                        want,
                        backend,
                    );
                }
            }
            let (bar, images) = f.bar_images();
            for n in 0..3 {
                let want = if changed && n == 2 {
                    [40, 70, 220]
                } else {
                    expected[n as usize]
                };
                expect(sample_bar(&images[1], n), want, "native bar response");
            }
            if changed {
                assert_ne!(
                    bar, bar_before,
                    "real inactive-workspace damage invalidates the bar response cache"
                );
            } else {
                assert_eq!(bar, bar_before);
            }
            let now = piece(&f.state, scale);
            if changed {
                assert_ne!(
                    first.key, now.key,
                    "partial client commit must invalidate GPU preview upload"
                );
            } else {
                assert_eq!(
                    first.key, now.key,
                    "unchanged preview must keep its upload key"
                );
            }
            assert_eq!(
                f.state.pane.active_workspace(),
                0,
                "previewing and updating a hidden workspace must not activate it"
            );
        }
    }
}
