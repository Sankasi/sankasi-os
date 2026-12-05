//! Real Wayland zoom/scroll client and headless server used by BL543 tests.
#![allow(dead_code)]
use sankasi_compositor::{
    input::InputSeat,
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
};
use std::{
    io::{Seek, SeekFrom, Write},
    os::fd::AsFd,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2, zwp_tablet_pad_v2, zwp_tablet_seat_v2, zwp_tablet_tool_v2, zwp_tablet_v2,
};
use wayland_protocols::{
    wp::pointer_gestures::zv1::client::{zwp_pointer_gesture_pinch_v1, zwp_pointer_gestures_v1},
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Observed {
    Begin(u32),
    Scale(f64),
    End(bool),
    Scroll(f64),
    Stop,
    TabletName(String),
    TabletPressure(u32),
    TabletTilt(f64, f64),
    TabletMotion(f64, f64),
    TabletIn,
    TabletOut,
    TabletDown,
    TabletUp,
}

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    gestures: Option<zwp_pointer_gestures_v1::ZwpPointerGesturesV1>,
    tablet_manager: Option<zwp_tablet_manager_v2::ZwpTabletManagerV2>,
    tablet_pressure: u32,
    tablet_position: (f64, f64),
    tablet_down: bool,
    configured: bool,
    surface: Option<wl_surface::WlSurface>,
    buffer: Option<wl_buffer::WlBuffer>,
    pixels: Option<std::fs::File>,
    observed: Arc<Mutex<Vec<Observed>>>,
}
impl Client {
    fn draw_zoom(&mut self, scale: f64) {
        let side = (64.0 * scale).round().clamp(1.0, 240.0) as usize;
        let mut bytes = vec![16u8; 256 * 256 * 4];
        for pixel in bytes.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        for y in 8..8 + side {
            for x in 8..8 + side {
                bytes[(y * 256 + x) * 4..(y * 256 + x + 1) * 4].fill(255);
            }
        }
        let file = self.pixels.as_mut().unwrap();
        file.seek(SeekFrom::Start(0)).unwrap();
        file.write_all(&bytes).unwrap();
        let surface = self.surface.as_ref().unwrap();
        surface.attach(self.buffer.as_ref(), 0, 0);
        surface.damage_buffer(0, 0, 256, 256);
        surface.commit();
    }
}
impl Client {
    fn draw_tablet(&mut self) {
        if self.pixels.is_none() {
            return;
        }
        let radius = (self.tablet_pressure as f64 / 65535.0 * 24.0)
            .round()
            .max(1.0) as i32;
        let (cx, cy) = (
            self.tablet_position.0.round() as i32,
            self.tablet_position.1.round() as i32,
        );
        let mut bytes = vec![16u8; 256 * 256 * 4];
        for y in 0..256i32 {
            for x in 0..256i32 {
                let index = (y as usize * 256 + x as usize) * 4;
                bytes[index + 3] = 255;
                if (x - cx).pow(2) + (y - cy).pow(2) <= radius * radius {
                    // XRGB8888 is B,G,R,X in memory; the compositor converts to RGBA.
                    bytes[index..index + 4].copy_from_slice(&[255, 0, 0, 255]);
                }
            }
        }
        let file = self.pixels.as_mut().unwrap();
        file.seek(SeekFrom::Start(0)).unwrap();
        file.write_all(&bytes).unwrap();
        let surface = self.surface.as_ref().unwrap();
        surface.attach(self.buffer.as_ref(), 0, 0);
        surface.damage_buffer(0, 0, 256, 256);
        surface.commit();
    }
}
impl Dispatch<zwp_tablet_seat_v2::ZwpTabletSeatV2, ()> for Client {
    fn event(
        _: &mut Self,
        _: &zwp_tablet_seat_v2::ZwpTabletSeatV2,
        _: zwp_tablet_seat_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
    event_created_child!(Client, zwp_tablet_seat_v2::ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (zwp_tablet_v2::ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (zwp_tablet_tool_v2::ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (zwp_tablet_pad_v2::ZwpTabletPadV2, ())
    ]);
}
impl Dispatch<zwp_tablet_v2::ZwpTabletV2, ()> for Client {
    fn event(
        c: &mut Self,
        _: &zwp_tablet_v2::ZwpTabletV2,
        event: zwp_tablet_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_v2::Event::Name { name } = event {
            c.observed.lock().unwrap().push(Observed::TabletName(name));
        }
    }
}
impl Dispatch<zwp_tablet_tool_v2::ZwpTabletToolV2, ()> for Client {
    fn event(
        c: &mut Self,
        _: &zwp_tablet_tool_v2::ZwpTabletToolV2,
        event: zwp_tablet_tool_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_tablet_tool_v2::Event as E;
        let observation = match event {
            E::Pressure { pressure } => {
                c.tablet_pressure = pressure;
                Some(Observed::TabletPressure(pressure))
            }
            E::Tilt { tilt_x, tilt_y } => Some(Observed::TabletTilt(tilt_x, tilt_y)),
            E::Motion { x, y } => {
                c.tablet_position = (x, y);
                Some(Observed::TabletMotion(x, y))
            }
            E::ProximityIn { .. } => Some(Observed::TabletIn),
            E::ProximityOut => {
                c.tablet_down = false;
                Some(Observed::TabletOut)
            }
            E::Down { .. } => {
                c.tablet_down = true;
                Some(Observed::TabletDown)
            }
            E::Up => {
                c.tablet_down = false;
                Some(Observed::TabletUp)
            }
            E::Frame { .. } => {
                if c.tablet_down {
                    c.draw_tablet();
                }
                None
            }
            _ => None,
        };
        if let Some(observation) = observation {
            c.observed.lock().unwrap().push(observation);
        }
    }
}
delegate_noop!(Client: ignore zwp_tablet_manager_v2::ZwpTabletManagerV2);
delegate_noop!(Client: ignore zwp_tablet_pad_v2::ZwpTabletPadV2);

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(registry.bind(name, version.min(4), qh, ())),
                "wl_shm" => s.shm = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(registry.bind(name, 1, qh, ())),
                "wl_seat" => s.seat = Some(registry.bind(name, version.min(7), qh, ())),
                "zwp_tablet_manager_v2" => {
                    s.tablet_manager = Some(registry.bind(name, version.min(1), qh, ()))
                }
                "zwp_pointer_gestures_v1" => {
                    s.gestures = Some(registry.bind(name, version.min(3), qh, ()))
                }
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
        s: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1,
        event: zwp_pointer_gesture_pinch_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_pointer_gesture_pinch_v1::Event as E;
        match event {
            E::Begin { fingers, .. } => s.observed.lock().unwrap().push(Observed::Begin(fingers)),
            E::Update { scale, .. } => {
                s.observed.lock().unwrap().push(Observed::Scale(scale));
                s.draw_zoom(scale);
            }
            E::End { cancelled, .. } => s
                .observed
                .lock()
                .unwrap()
                .push(Observed::End(cancelled != 0)),
            _ => {}
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Axis { value, .. } => {
                s.observed.lock().unwrap().push(Observed::Scroll(value))
            }
            wl_pointer::Event::AxisStop { .. } => s.observed.lock().unwrap().push(Observed::Stop),
            _ => {}
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore zwp_pointer_gestures_v1::ZwpPointerGesturesV1);

pub struct Harness {
    pub state: CompositorState,
    pub socket: WaylandSocket,
    pub seat: InputSeat,
    pub window: WindowId,
    pub observed: Arc<Mutex<Vec<Observed>>>,
    stop: Arc<AtomicBool>,
    client: Option<std::thread::JoinHandle<()>>,
    _runtime: tempfile::TempDir,
}
impl Harness {
    pub fn new() -> Self {
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        Self::with_output(out)
    }
    pub fn with_output(out: OutputConfig) -> Self {
        let runtime = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
        let (logical_w, logical_h) = out.logical_size();
        let state = CompositorState::new(out.clone());
        let socket = WaylandSocket::bind_with_output(&out).unwrap();
        let path = socket.socket_path().to_path_buf();
        let observed = Arc::new(Mutex::new(Vec::new()));
        let report = observed.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let client = std::thread::spawn(move || {
            let connection =
                Connection::from_socket(std::os::unix::net::UnixStream::connect(path).unwrap())
                    .unwrap();
            let mut queue = connection.new_event_queue();
            let qh = queue.handle();
            connection.display().get_registry(&qh, ());
            let mut c = Client {
                observed: report,
                ..Client::default()
            };
            queue.roundtrip(&mut c).unwrap();
            let pointer = c.seat.as_ref().expect("wl_seat").get_pointer(&qh, ());
            let _pinch = c
                .gestures
                .as_ref()
                .expect("native pointer gestures global")
                .get_pinch_gesture(&pointer, &qh, ());
            let _tablet_seat = c
                .tablet_manager
                .as_ref()
                .map(|manager| manager.get_tablet_seat(c.seat.as_ref().unwrap(), &qh, ()));
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
            let top = xs.get_toplevel(&qh, ());
            top.set_app_id("bl543.zoom-client".into());
            surface.commit();
            while !c.configured {
                queue.roundtrip(&mut c).unwrap();
            }
            let file = tempfile::tempfile().unwrap();
            file.set_len(256 * 256 * 4).unwrap();
            let pool = c
                .shm
                .as_ref()
                .unwrap()
                .create_pool(file.as_fd(), 256 * 256 * 4, &qh, ());
            let buffer =
                pool.create_buffer(0, 256, 256, 256 * 4, wl_shm::Format::Xrgb8888, &qh, ());
            c.surface = Some(surface);
            c.buffer = Some(buffer);
            c.pixels = Some(file);
            c.draw_zoom(1.0);
            while !thread_stop.load(Ordering::Relaxed) {
                queue.roundtrip(&mut c).unwrap();
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let mut result = Self {
            state,
            socket,
            seat: InputSeat::new_test(logical_w, logical_h),
            window: WindowId(0),
            observed,
            stop,
            client: Some(client),
            _runtime: runtime,
        };
        result.wait(|h| {
            h.state
                .windows
                .values()
                .any(|w| w.app_id == "bl543.zoom-client" && w.client_pixels.is_some())
        });
        result.window = result
            .state
            .windows
            .values()
            .find(|w| w.app_id == "bl543.zoom-client")
            .unwrap()
            .id;
        let geometry = result.state.windows[&result.window].geometry;
        result.seat.cursor.x = (geometry.x + 80) as f64;
        result.seat.cursor.y = (geometry.y + 80) as f64;
        result
    }
    pub fn tick(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.deliver_pointer_events(&mut self.state);
    }
    pub fn wait(&mut self, condition: impl Fn(&Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until {
            self.tick();
            if condition(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "headless gesture condition timed out; observed={:?}",
            self.observed.lock().unwrap()
        );
    }
    pub fn blue_pixels(&self) -> usize {
        self.state.windows[&self.window]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .chunks_exact(4)
            .filter(|p| p[2] > 200 && p[0] < 30 && p[1] < 30)
            .count()
    }
    pub fn white_pixels(&self) -> usize {
        self.state.windows[&self.window]
            .client_pixels
            .as_ref()
            .unwrap()
            .pixels
            .chunks_exact(4)
            .filter(|p| p[..3] == [255, 255, 255])
            .count()
    }
}
impl Drop for Harness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let until = Instant::now() + Duration::from_secs(2);
        while self
            .client
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
            && Instant::now() < until
        {
            let _ = self.socket.poll_clients(&mut self.state);
            std::thread::sleep(Duration::from_millis(2));
        }
        if !std::thread::panicking() {
            assert!(
                self.client.as_ref().unwrap().is_finished(),
                "Wayland test client did not shut down"
            );
            self.client
                .take()
                .unwrap()
                .join()
                .expect("Wayland test client failed");
        } else if self
            .client
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            let _ = self.client.take().unwrap().join();
        }
    }
}
