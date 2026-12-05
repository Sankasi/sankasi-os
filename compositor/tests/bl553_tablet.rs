//! BL553: the tablet protocol is visible on the actual Wayland connection.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::{
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
use wayland_client::{protocol::wl_registry, Connection, Dispatch, QueueHandle};

#[derive(Default)]
struct Registry(Vec<(String, u32)>);
impl Dispatch<wl_registry::WlRegistry, ()> for Registry {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            interface, version, ..
        } = event
        {
            state.0.push((interface, version));
        }
    }
}

#[test]
#[serial_test::serial(bl553)]
fn bl553_real_wayland_clients_can_discover_the_tablet_manager() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (800, 600),
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let (server, client) = UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(server, false, false)
        .unwrap();
    let client = std::thread::spawn(move || {
        let connection = Connection::from_socket(client).unwrap();
        let mut queue = connection.new_event_queue();
        let _registry = connection.display().get_registry(&queue.handle(), ());
        let mut state = Registry::default();
        queue.roundtrip(&mut state).unwrap();
        state.0
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.is_finished() {
        socket.poll_clients(&mut state).unwrap();
        assert!(
            Instant::now() < deadline,
            "real Wayland registry roundtrip timed out"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let globals = client.join().unwrap();
    assert!(
        globals
            .iter()
            .any(|(name, version)| name == "zwp_tablet_manager_v2" && *version >= 1),
        "normal drawing clients need the tablet-v2 global, advertised globals: {globals:?}"
    );
}

mod stroke {
    use super::*;
    use sankasi_compositor::{
        input::{CollectedEvent, InputSeat},
        state::{Rect, TabletDeviceInfo, TabletToolInfo},
    };
    use std::{
        fs::File,
        io::Write,
        os::{fd::AsFd, unix::fs::FileExt},
    };
    use wayland_client::{
        delegate_noop, event_created_child,
        protocol::{wl_buffer, wl_compositor, wl_seat, wl_shm, wl_shm_pool, wl_surface},
        WEnum,
    };
    use wayland_protocols::{
        wp::tablet::zv2::client::{
            zwp_tablet_manager_v2 as manager, zwp_tablet_seat_v2 as tablet_seat,
            zwp_tablet_tool_v2 as tool, zwp_tablet_v2 as tablet,
        },
        xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
    };

    use wayland_protocols::wp::cursor_shape::v1::client::{
        wp_cursor_shape_device_v1 as shape_device, wp_cursor_shape_manager_v1 as shape_manager,
    };

    #[derive(Debug, Clone)]
    enum Seen {
        In(usize),
        Out(usize),
        Down(usize),
        Up(usize),
        Pressure(usize, u32),
        Tilt(usize, f64, f64),
        Motion(usize, f64, f64),
        Button(usize, u32, bool),
        Frame(u32),
    }
    struct Canvas {
        mem: File,
        pixels: Vec<u8>,
        surface: wl_surface::WlSurface,
        buffer: wl_buffer::WlBuffer,
        busy: bool,
        dirty: bool,
    }
    #[derive(Default)]
    struct Client {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm: Option<xdg_wm_base::XdgWmBase>,
        seat: Option<wl_seat::WlSeat>,
        manager: Option<manager::ZwpTabletManagerV2>,
        configured: Vec<bool>,
        surfaces: Vec<wl_surface::WlSurface>,
        canvases: Vec<Canvas>,
        current: Option<usize>,
        down: bool,
        position: (f64, f64),
        pressure: u32,
        tilt: (f64, f64),
        seen: Vec<Seen>,
        capabilities: Vec<tool::Capability>,
        pen: bool,
        names: Vec<String>,
        hide_pen_cursor: bool,
        named_pen_cursor: bool,
        cursor_serial_offset: u32,
        shape_manager: Option<shape_manager::WpCursorShapeManagerV1>,
        removed_tools: usize,
        removed_tablets: usize,
    }
    impl Client {
        fn paint(&mut self) {
            let Some(i) = self.current else { return };
            let canvas = &mut self.canvases[i];
            if canvas.busy || !canvas.dirty || !self.down || self.pressure == 0 {
                return;
            }
            canvas.dirty = false;
            let (x, y) = self.position;
            if !(0.0..300.0).contains(&x) || !(0.0..300.0).contains(&y) {
                return;
            }
            // An ordinary drawing client consumes the protocol axes, paints a
            // pressure/tilt brush and commits its actual SHM buffer.
            let radius = 2.0 + self.pressure as f64 / 65535.0 * 8.0;
            let (rx, ry) = (
                radius * (1.0 + self.tilt.0.abs() / 90.0),
                radius * (1.0 + self.tilt.1.abs() / 90.0),
            );
            for py in 0..300 {
                for px in 0..300 {
                    if ((px as f64 - x) / rx).powi(2) + ((py as f64 - y) / ry).powi(2) <= 1.0 {
                        let p = (py * 300 + px) * 4;
                        canvas.pixels[p..p + 4].copy_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
            canvas.mem.write_all_at(&canvas.pixels, 0).unwrap();
            canvas.surface.attach(Some(&canvas.buffer), 0, 0);
            canvas.surface.damage_buffer(0, 0, 300, 300);
            canvas.surface.commit();
            canvas.busy = true;
        }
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
                    "wl_seat" => s.seat = Some(r.bind(name, version.min(7), q, ())),
                    "xdg_wm_base" => s.wm = Some(r.bind(name, version.min(3), q, ())),
                    "wp_cursor_shape_manager_v1" => s.shape_manager = Some(r.bind(name, 1, q, ())),
                    "zwp_tablet_manager_v2" => s.manager = Some(r.bind(name, 1, q, ())),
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
    impl Dispatch<xdg_surface::XdgSurface, usize> for Client {
        fn event(
            s: &mut Self,
            x: &xdg_surface::XdgSurface,
            e: xdg_surface::Event,
            i: &usize,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = e {
                x.ack_configure(serial);
                s.configured[*i] = true;
            }
        }
    }
    impl Dispatch<wl_buffer::WlBuffer, usize> for Client {
        fn event(
            s: &mut Self,
            _: &wl_buffer::WlBuffer,
            e: wl_buffer::Event,
            i: &usize,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_buffer::Event::Release = e {
                s.canvases[*i].busy = false;
                s.paint();
            }
        }
    }
    impl Dispatch<tablet_seat::ZwpTabletSeatV2, ()> for Client {
        fn event(
            _: &mut Self,
            _: &tablet_seat::ZwpTabletSeatV2,
            _: tablet_seat::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
        event_created_child!(Client, tablet_seat::ZwpTabletSeatV2, [
            0 => (tablet::ZwpTabletV2, ()), 1 => (tool::ZwpTabletToolV2, ())
        ]);
    }
    impl Dispatch<tablet::ZwpTabletV2, ()> for Client {
        fn event(
            s: &mut Self,
            _: &tablet::ZwpTabletV2,
            e: tablet::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match e {
                tablet::Event::Name { name } => s.names.push(name),
                tablet::Event::Removed => s.removed_tablets += 1,
                _ => {}
            }
        }
    }
    impl Dispatch<tool::ZwpTabletToolV2, ()> for Client {
        fn event(
            s: &mut Self,
            proxy: &tool::ZwpTabletToolV2,
            e: tool::Event,
            _: &(),
            _: &Connection,
            q: &QueueHandle<Self>,
        ) {
            match e {
                tool::Event::Removed => s.removed_tools += 1,
                tool::Event::Type {
                    tool_type: WEnum::Value(tool::Type::Pen),
                } => s.pen = true,
                tool::Event::Capability {
                    capability: WEnum::Value(cap),
                } => s.capabilities.push(cap),
                tool::Event::ProximityIn {
                    surface, serial, ..
                } => {
                    if s.hide_pen_cursor {
                        proxy.set_cursor(serial.wrapping_add(s.cursor_serial_offset), None, 0, 0);
                    }
                    if s.named_pen_cursor {
                        let device =
                            s.shape_manager
                                .as_ref()
                                .unwrap()
                                .get_tablet_tool_v2(proxy, q, ());
                        device.set_shape(
                            serial.wrapping_add(s.cursor_serial_offset),
                            shape_device::Shape::Crosshair,
                        );
                    }
                    let i = s
                        .surfaces
                        .iter()
                        .position(|v| v == &surface)
                        .expect("tablet entered this client's drawing surface");
                    s.current = Some(i);
                    s.seen.push(Seen::In(i));
                }
                tool::Event::ProximityOut => {
                    s.seen.push(Seen::Out(s.current.take().unwrap()));
                    s.down = false;
                }
                tool::Event::Motion { x, y } => {
                    s.position = (x, y);
                    s.seen.push(Seen::Motion(s.current.unwrap(), x, y));
                }
                tool::Event::Pressure { pressure } => {
                    s.pressure = pressure;
                    s.seen.push(Seen::Pressure(s.current.unwrap(), pressure));
                }
                tool::Event::Tilt { tilt_x, tilt_y } => {
                    s.tilt = (tilt_x, tilt_y);
                    s.seen.push(Seen::Tilt(s.current.unwrap(), tilt_x, tilt_y));
                }
                tool::Event::Down { .. } => {
                    s.down = true;
                    s.seen.push(Seen::Down(s.current.unwrap()));
                }
                tool::Event::Up => {
                    s.down = false;
                    s.seen.push(Seen::Up(s.current.unwrap()));
                }
                tool::Event::Button { button, state, .. } => s.seen.push(Seen::Button(
                    s.current.unwrap(),
                    button,
                    state == WEnum::Value(tool::ButtonState::Pressed),
                )),
                tool::Event::Frame { time } => {
                    s.seen.push(Seen::Frame(time));
                    if let Some(i) = s.current {
                        s.canvases[i].dirty = true;
                        s.paint();
                    }
                }
                _ => {}
            }
        }
    }
    delegate_noop!(Client: ignore wl_compositor::WlCompositor);
    delegate_noop!(Client: ignore wl_shm::WlShm);
    delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
    delegate_noop!(Client: ignore wl_surface::WlSurface);
    delegate_noop!(Client: ignore wl_seat::WlSeat);
    delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
    delegate_noop!(Client: ignore manager::ZwpTabletManagerV2);
    delegate_noop!(Client: ignore shape_manager::WpCursorShapeManagerV1);
    delegate_noop!(Client: ignore shape_device::WpCursorShapeDeviceV1);

    struct Fixture {
        _runtime: tempfile::TempDir,
        state: CompositorState,
        seat: InputSeat,
        socket: WaylandSocket,
        conn: Connection,
        q: wayland_client::EventQueue<Client>,
        client: Client,
        _tablet_seat: Option<tablet_seat::ZwpTabletSeatV2>,
        _tops: Vec<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
    }
    impl Fixture {
        fn tick(&mut self) {
            self.seat.process_events(&mut self.state).unwrap();
            self.socket.deliver_tablet_events(&mut self.state);
            self.conn.flush().unwrap();
            self.socket.poll_clients(&mut self.state).unwrap();
            if let Some(g) = self.q.prepare_read() {
                let _ = g.read();
            }
            self.q.dispatch_pending(&mut self.client).unwrap();
        }
        fn until(&mut self, condition: impl Fn(&Self) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                self.tick();
                if condition(self) {
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "tablet condition timed out; removed tools={} tablets={}; client events: {:?}",
                    self.client.removed_tools,
                    self.client.removed_tablets,
                    self.client.seen
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        fn pump(&mut self) {
            for _ in 0..25 {
                self.tick();
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        fn new() -> Self {
            let runtime = tempfile::tempdir().unwrap();
            std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
            std::env::set_var("SANKASI_NO_XWAYLAND", "1");
            let output = OutputConfig {
                physical_size: (800, 600),
                ..Default::default()
            };
            let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
            let (server, client) = UnixStream::pair().unwrap();
            client.set_nonblocking(true).unwrap();
            socket
                .insert_client_as_for_tests(server, false, false)
                .unwrap();
            let conn = Connection::from_socket(client).unwrap();
            let q = conn.new_event_queue();
            conn.display().get_registry(&q.handle(), ());
            let mut f = Self {
                _runtime: runtime,
                state: CompositorState::new(output),
                seat: InputSeat::new_test(800, 600),
                socket,
                conn,
                q,
                client: Client::default(),
                _tablet_seat: None,
                _tops: Vec::new(),
            };
            f.until(|f| {
                f.client.manager.is_some()
                    && f.client.seat.is_some()
                    && f.client.wm.is_some()
                    && f.client.shm.is_some()
                    && f.client.compositor.is_some()
            });
            let qh = f.q.handle();
            f._tablet_seat = Some(f.client.manager.as_ref().unwrap().get_tablet_seat(
                f.client.seat.as_ref().unwrap(),
                &qh,
                (),
            ));
            for i in 0..2 {
                f.client.configured.push(false);
                let surface = f
                    .client
                    .compositor
                    .as_ref()
                    .unwrap()
                    .create_surface(&qh, ());
                f.client.surfaces.push(surface.clone());
                let xs = f
                    .client
                    .wm
                    .as_ref()
                    .unwrap()
                    .get_xdg_surface(&surface, &qh, i);
                let top = xs.get_toplevel(&qh, ());
                top.set_app_id(format!("bl553-canvas-{i}"));
                surface.commit();
                f.until(|f| f.client.configured[i]);
                let mut mem = tempfile::tempfile().unwrap();
                let pixels = vec![255; 300 * 300 * 4];
                mem.write_all(&pixels).unwrap();
                let pool = f.client.shm.as_ref().unwrap().create_pool(
                    mem.as_fd(),
                    pixels.len() as i32,
                    &qh,
                    (),
                );
                let buffer =
                    pool.create_buffer(0, 300, 300, 1200, wl_shm::Format::Argb8888, &qh, i);
                f.client.canvases.push(Canvas {
                    mem,
                    pixels,
                    surface: surface.clone(),
                    buffer: buffer.clone(),
                    busy: true,
                    dirty: false,
                });
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, 300, 300);
                surface.commit();
            }
            f.until(|f| {
                f.state
                    .windows
                    .values()
                    .filter(|w| w.client_pixels.is_some())
                    .count()
                    == 2
                    && f.client.canvases.iter().all(|c| !c.busy)
            });
            for window in f.state.windows.values_mut() {
                let i = usize::from(window.app_id.ends_with('1'));
                window.geometry = Rect {
                    x: if i == 0 { 100 } else { 450 },
                    y: 100,
                    width: 300,
                    height: 300,
                };
                window.maximized = false;
                window.fullscreen = false;
                window.tiled = false;
                window.chrome = false;
                window.ssd_radius = 0;
            }
            f.state.motion.active.clear();
            f.state.retained.entering.clear();
            f
        }
        fn inject(&mut self, event: CollectedEvent, _time: u32) {
            self.seat
                .device_events(vec![metadata(), event], &mut self.state);
            self.pump();
        }
    }
    fn metadata() -> CollectedEvent {
        CollectedEvent::TabletIdentity {
            device: TabletDeviceInfo {
                sysname: "bl553-synthetic".into(),
                name: "BL553 pen".into(),
                vendor: 0x1234,
                product: 0x553,
                syspath: None,
            },
            tool: TabletToolInfo {
                kind: Some(input::event::tablet_tool::TabletToolType::Pen),
                serial: 553,
                hardware_id: 0,
                pressure: true,
                tilt: true,
                distance: true,
                rotation: false,
                slider: false,
                wheel: false,
            },
        }
    }
    fn proximity(on: bool) -> CollectedEvent {
        CollectedEvent::TabletToolProximity {
            x: 200.0,
            y: 270.0,
            in_proximity: on,
            pressure: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.0,
            slider: 0.0,
            distance: 0.2,
        }
    }
    fn tip(down: bool, x: f64) -> CollectedEvent {
        CollectedEvent::TabletToolTip {
            x,
            y: 270.0,
            tip_down: down,
            pressure: if down { 0.25 } else { 0.0 },
            tilt_x: 5.0,
            tilt_y: -6.0,
            rotation: 0.0,
            slider: 0.0,
        }
    }
    fn axis(x: f64, pressure: f64, tx: f64, ty: f64) -> CollectedEvent {
        CollectedEvent::TabletToolAxis {
            x,
            y: 270.0,
            pressure,
            tilt_x: tx,
            tilt_y: ty,
            rotation: 0.0,
            slider: 0.0,
            distance: 0.0,
        }
    }
    fn assert_stroke(f: &mut Fixture) {
        f.until(|f| f.client.seen.iter().any(|e| matches!(e, Seen::Out(1))));
        assert!(
            f.client.pen
                && f.client.capabilities.contains(&tool::Capability::Pressure)
                && f.client.capabilities.contains(&tool::Capability::Tilt)
        );
        assert_eq!(f.state.windows[&f.state.focused_window.unwrap()].app_id, "bl553-canvas-0",
            "tip-down focuses the drawing client; crossing while pressed and hover do not steal its keyboard focus");
        let events = &f.client.seen;
        assert!(
            events.iter().any(|e| matches!(e, Seen::Down(0))),
            "stroke must start on left canvas: {events:?}"
        );
        assert!(
            events.iter().any(|e| matches!(e, Seen::Up(0))),
            "tip-up must return to the grabbed canvas"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Seen::Down(1) | Seen::Up(1))),
            "crossing a window must not move a pressed stroke"
        );
        assert!(
            events.iter().any(
                |e| matches!(e, Seen::Motion(0, x, y) if *x > 450.0 && (*y - 170.0).abs() < 1.0)
            ),
            "pressed motion stays on the original surface outside its bounds"
        );
        let up = events
            .iter()
            .position(|e| matches!(e, Seen::Up(0)))
            .unwrap();
        let right = events
            .iter()
            .position(|e| matches!(e, Seen::In(1)))
            .unwrap();
        assert!(right > up, "hover changes surfaces only after tip-up");
        assert!(events
            .iter()
            .any(|e| matches!(e, Seen::Pressure(0, p) if *p > 12000 && *p < 25000)));
        assert!(events
            .iter()
            .any(|e| matches!(e, Seen::Pressure(0, p) if *p > 40000 && *p < 60000)));
        assert!(events.iter().any(|e| matches!(e, Seen::Tilt(0, x, y) if (*x - 15.0).abs() < 1.0 && (*y + 20.0).abs() < 1.0)),
            "tilt samples from the real client: {:?}", events.iter().filter(|e| matches!(e, Seen::Tilt(..))).collect::<Vec<_>>());
        for pressed in [true, false] {
            assert!(events
                .iter()
                .any(|e| matches!(e, Seen::Button(0, 0x14b, p) if *p == pressed)));
        }
        let times: Vec<_> = events
            .iter()
            .filter_map(|e| {
                if let Seen::Frame(t) = e {
                    Some(*t)
                } else {
                    None
                }
            })
            .collect();
        assert!(times.len() > 8 && times.windows(2).all(|v| v[1] >= v[0]));
        f.until(|f| {
            f.state
                .windows
                .values()
                .find(|w| w.app_id == "bl553-canvas-0")
                .unwrap()
                .client_seq
                > 1
        });
        let left = f
            .state
            .windows
            .values()
            .find(|w| w.app_id == "bl553-canvas-0")
            .unwrap()
            .client_pixels
            .as_ref()
            .unwrap();
        let ink = |cx: i32| {
            (155..185)
                .flat_map(|y| (cx - 15..cx + 15).map(move |x| (x, y)))
                .filter(|&(x, y)| left.pixels[((y * 300 + x) * 4) as usize] == 0)
                .count()
        };
        let evidence = tempfile::Builder::new()
            .prefix("bl553-stroke-")
            .tempdir()
            .unwrap();
        image::save_buffer(
            evidence.path().join("drawing-client.png"),
            &left.pixels,
            300,
            300,
            image::ColorType::Rgba8,
        )
        .unwrap();
        eprintln!(
            "BL553 imported drawing-client buffer: {}",
            evidence.keep().display()
        );
        let (thin, thick) = (ink(100), ink(200));
        assert!(thin > 15 && thick > thin * 2, "the real drawing client must paint a pressure/tilt-dependent stroke: thin={thin} thick={thick}; events={:?}", f.client.seen);
        let right = f
            .state
            .windows
            .values()
            .find(|w| w.app_id == "bl553-canvas-1")
            .unwrap()
            .client_pixels
            .as_ref()
            .unwrap();
        assert!(
            right.pixels.iter().all(|v| *v == 255),
            "the unpressed right canvas must stay blank"
        );
    }
    #[test]
    #[serial_test::serial(bl553)]
    fn bl553_protocol_stroke_paints_pressure_tilt_and_keeps_the_tip_grab() {
        let mut f = Fixture::new();
        f.inject(proximity(true), 1000);
        f.inject(tip(true, 200.0), 1010);
        f.inject(axis(300.0, 0.75, 15.0, -20.0), 1020);
        f.inject(axis(600.0, 0.75, 15.0, -20.0), 1030);
        f.inject(
            CollectedEvent::TabletToolButton {
                button: 0x14b,
                pressed: true,
            },
            1040,
        );
        f.inject(
            CollectedEvent::TabletToolButton {
                button: 0x14b,
                pressed: false,
            },
            1050,
        );
        f.inject(tip(false, 600.0), 1060);
        f.inject(axis(620.0, 0.0, -10.0, 10.0), 1070);
        f.inject(proximity(false), 1080);
        assert_stroke(&mut f);
    }

    #[test]
    #[serial_test::serial(bl553)]
    fn bl553_lock_ends_a_stroke_and_unlock_resumes_hover_without_a_synthetic_press() {
        let mut f = Fixture::new();
        f.inject(proximity(true), 1000);
        f.inject(tip(true, 200.0), 1010);
        f.inject(
            CollectedEvent::TabletToolButton {
                button: 0x14b,
                pressed: true,
            },
            1015,
        );
        f.state.session_lock_state = sankasi_compositor::state::SessionLockState::Locked;
        f.until(|f| f.client.seen.iter().any(|e| matches!(e, Seen::Out(0))));
        assert!(f.client.seen.iter().any(|e| matches!(e, Seen::Up(0))));
        let release = f
            .client
            .seen
            .iter()
            .position(|e| matches!(e, Seen::Button(0, 0x14b, false)))
            .unwrap();
        let out = f
            .client
            .seen
            .iter()
            .position(|e| matches!(e, Seen::Out(0)))
            .unwrap();
        assert!(
            release < out,
            "held barrel buttons must release before proximity-out"
        );
        let count = f.client.seen.len();
        f.inject(axis(300.0, 0.75, 15.0, -20.0), 1020);
        assert_eq!(
            f.client.seen.len(),
            count,
            "locked clients must receive no tablet axes"
        );
        f.state.session_lock_state = sankasi_compositor::state::SessionLockState::Unlocked;
        f.inject(axis(300.0, 0.75, 15.0, -20.0), 1030);
        assert!(
            matches!(f.client.current, Some(0)),
            "hover resumes without requiring a physical proximity cycle"
        );
        assert_eq!(
            f.client
                .seen
                .iter()
                .filter(|e| matches!(e, Seen::Down(_)))
                .count(),
            1,
            "unlock must not synthesize contact from the interrupted physical stroke"
        );
    }

    #[test]
    #[serial_test::serial(bl553)]
    fn bl553_pen_cursor_is_restored_after_proximity_out() {
        let mut f = Fixture::new();
        sankasi_compositor::seat::themed::set_client_shape(
            sankasi_compositor::seat::themed::Shape::Default,
        );
        f.client.hide_pen_cursor = true;
        f.inject(proximity(true), 1000);
        f.until(|_| sankasi_compositor::seat::themed::hidden());
        f.inject(proximity(false), 1010);
        f.until(|_| !sankasi_compositor::seat::themed::hidden());
    }

    #[test]
    #[serial_test::serial(bl553)]
    fn bl553_pen_cursor_requests_validate_enter_serial_and_support_named_shapes() {
        let mut f = Fixture::new();
        sankasi_compositor::seat::themed::set_client_shape(
            sankasi_compositor::seat::themed::Shape::Default,
        );
        f.client.hide_pen_cursor = true;
        f.client.named_pen_cursor = true;
        f.client.cursor_serial_offset = 1;
        f.inject(proximity(true), 1000);
        assert!(!sankasi_compositor::seat::themed::hidden());
        assert_eq!(
            sankasi_compositor::seat::themed::current_name(false),
            "default"
        );
        f.inject(proximity(false), 1010);
        f.client.hide_pen_cursor = false;
        f.client.cursor_serial_offset = 0;
        f.inject(proximity(true), 1020);
        f.until(|_| sankasi_compositor::seat::themed::current_name(false) == "crosshair");
        f.inject(proximity(false), 1030);
        f.until(|_| sankasi_compositor::seat::themed::current_name(false) == "default");
    }

    #[cfg(feature = "uinput-tests")]
    struct Pen {
        child: std::process::Child,
        input: Option<std::process::ChildStdin>,
        output: std::sync::mpsc::Receiver<String>,
    }
    #[cfg(feature = "uinput-tests")]
    impl Pen {
        fn new() -> (Self, std::path::PathBuf) {
            use std::io::BufRead;
            let mut child = std::process::Command::new("python3")
                .args(["-u", "-c", include_str!("fixtures/bl553_uinput.py")])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::inherit())
                .spawn()
                .unwrap();
            let input = child.stdin.take();
            let stdout = child.stdout.take().unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for line in std::io::BufReader::new(stdout).lines() {
                    if tx.send(line.unwrap()).is_err() {
                        break;
                    }
                }
            });
            let pen = Self {
                child,
                input,
                output: rx,
            };
            let path = pen
                .output
                .recv_timeout(Duration::from_secs(10))
                .expect("real uinput pen did not create its private event node");
            assert!(
                path.starts_with("/dev/input/event"),
                "unexpected producer output {path:?}"
            );
            (pen, path.into())
        }
        fn stroke(&mut self, f: &mut Fixture) {
            writeln!(self.input.as_mut().unwrap(), "stroke").unwrap();
            self.input.as_mut().unwrap().flush().unwrap();
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                f.tick();
                if let Ok(line) = self.output.try_recv() {
                    assert_eq!(line, "done stroke");
                    break;
                }
                assert!(Instant::now() < deadline, "real uinput stroke timed out");
                std::thread::sleep(Duration::from_millis(2));
            }
            f.pump();
        }
    }
    #[cfg(feature = "uinput-tests")]
    impl Drop for Pen {
        fn drop(&mut self) {
            self.input.take();
            let deadline = Instant::now() + Duration::from_secs(2);
            while self.child.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
            let rule = format!(
                "/run/udev/rules.d/99-sankasi-bl553-{}.rules",
                self.child.id()
            );
            if std::fs::remove_file(rule).is_ok() {
                let _ = std::process::Command::new("udevadm")
                    .args(["control", "--reload-rules"])
                    .status();
            }
        }
    }
    #[test]
    #[cfg(feature = "uinput-tests")]
    #[serial_test::serial(bl553)]
    fn bl553_uinput_tablet_draws_pressure_and_tilt_stroke() {
        if unsafe { libc::geteuid() } != 0 {
            let output = std::process::Command::new("sudo")
                .arg("-n")
                .arg(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "stroke::bl553_uinput_tablet_draws_pressure_and_tilt_stroke",
                    "--nocapture",
                ])
                .output()
                .expect("real uinput tablet test requires noninteractive test elevation");
            assert!(
                output.status.success(),
                "real uinput child failed:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            eprintln!("{}", String::from_utf8_lossy(&output.stdout));
            return;
        }
        let (mut pen, path) = Pen::new();
        let mut f = Fixture::new();
        f.seat = InputSeat::new_for_test_devices(&[path], 800, 600).unwrap();
        f.pump();
        pen.stroke(&mut f);
        assert_stroke(&mut f);
        assert!(
            f.client
                .names
                .iter()
                .any(|s| s.starts_with("Sankasi BL553 pen ")),
            "the drawing client must discover the actual uinput tablet name"
        );
        pen.input.take();
        f.until(|f| f.client.removed_tools > 0 && f.client.removed_tablets > 0);
        println!("BL553 actual uinput -> libinput -> tablet-v2: pressure/tilt brush painted, tip grab held, barrel buttons and unplug observed");
    }
}
