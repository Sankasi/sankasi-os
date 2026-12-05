//! BL553: real kernel tablet -> libinput -> native seat -> tablet-v2 client.
use super::*;
use crate::state::OutputConfig;
use crate::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2 as manager, zwp_tablet_pad_v2 as pad, zwp_tablet_seat_v2 as tablet_seat,
    zwp_tablet_tool_v2 as tool, zwp_tablet_v2 as tablet,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    manager: Option<manager::ZwpTabletManagerV2>,
    configured: bool,
    tablets: Vec<tablet::ZwpTabletV2>,
    tools: Vec<tool::ZwpTabletToolV2>,
    names: Vec<String>,
    usb_ids: Vec<(u32, u32)>,
    capabilities: Vec<tool::Capability>,
    types: Vec<tool::Type>,
    serials: Vec<u64>,
    hardware_ids: Vec<u64>,
    pressures: Vec<u32>,
    tilts: Vec<(f64, f64)>,
    motions: Vec<(f64, f64)>,
    frames: Vec<u32>,
    order: Vec<&'static str>,
    buttons: Vec<(u32, tool::ButtonState)>,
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
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3.min(version), q, ())),
                "wl_seat" => s.seat = Some(r.bind(name, 7.min(version), q, ())),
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
            wm.pong(serial)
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
            s.configured = true
        }
    }
}
impl Dispatch<tablet_seat::ZwpTabletSeatV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &tablet_seat::ZwpTabletSeatV2,
        e: tablet_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            tablet_seat::Event::TabletAdded { id } => s.tablets.push(id),
            tablet_seat::Event::ToolAdded { id } => s.tools.push(id),
            _ => {}
        }
    }
    event_created_child!(Client, tablet_seat::ZwpTabletSeatV2, [0 => (tablet::ZwpTabletV2, ()), 1 => (tool::ZwpTabletToolV2, ()), 2 => (pad::ZwpTabletPadV2, ())]);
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
            tablet::Event::Id { vid, pid } => s.usb_ids.push((vid, pid)),
            tablet::Event::Removed => s.order.push("tablet-removed"),
            _ => {}
        }
    }
}
impl Dispatch<tool::ZwpTabletToolV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &tool::ZwpTabletToolV2,
        e: tool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wayland_client::WEnum::Value;
        match e {
            tool::Event::Type {
                tool_type: Value(t),
            } => s.types.push(t),
            tool::Event::Capability {
                capability: Value(c),
            } => s.capabilities.push(c),
            tool::Event::HardwareSerial {
                hardware_serial_hi,
                hardware_serial_lo,
            } => s
                .serials
                .push((u64::from(hardware_serial_hi) << 32) | u64::from(hardware_serial_lo)),
            tool::Event::HardwareIdWacom {
                hardware_id_hi,
                hardware_id_lo,
            } => s
                .hardware_ids
                .push((u64::from(hardware_id_hi) << 32) | u64::from(hardware_id_lo)),
            tool::Event::ProximityIn { .. } => s.order.push("in"),
            tool::Event::ProximityOut => s.order.push("out"),
            tool::Event::Down { .. } => s.order.push("down"),
            tool::Event::Up => s.order.push("up"),
            tool::Event::Pressure { pressure } => s.pressures.push(pressure),
            tool::Event::Tilt { tilt_x, tilt_y } => s.tilts.push((tilt_x, tilt_y)),
            tool::Event::Motion { x, y } => s.motions.push((x, y)),
            tool::Event::Frame { time } => s.frames.push(time),
            tool::Event::Button {
                button,
                state: Value(state),
                ..
            } => s.buttons.push((button, state)),
            tool::Event::Removed => s.order.push("tool-removed"),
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
delegate_noop!(Client: ignore manager::ZwpTabletManagerV2);

delegate_noop!(Client: ignore pad::ZwpTabletPadV2);
struct Fixture {
    state: CompositorState,
    seat: InputSeat,
    socket: WaylandSocket,
    conn: Connection,
    q: wayland_client::EventQueue<Client>,
    client: Client,
    objects: Option<(
        wl_surface::WlSurface,
        xdg_surface::XdgSurface,
        xdg_toplevel::XdgToplevel,
        Option<tablet_seat::ZwpTabletSeatV2>,
        wl_buffer::WlBuffer,
    )>,
}
impl Fixture {
    fn tick(&mut self) {
        self.seat.process_events(&mut self.state).unwrap();
        self.socket.deliver_pointer_events(&mut self.state);
        self.conn.flush().unwrap();
        self.socket.poll_clients(&mut self.state).unwrap();
        if let Some(g) = self.q.prepare_read() {
            let _ = g.read();
        }
        self.q.dispatch_pending(&mut self.client).unwrap();
    }
    fn until(&mut self, done: impl Fn(&Self) -> bool) {
        let end = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(5));
        loop {
            self.tick();
            if done(self) {
                return;
            }
            assert!(
                Instant::now() < end,
                "live Wayland/input condition timed out"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn new() -> Self {
        Self::new_with_bind(true)
    }
    fn new_with_bind(bind_tablet: bool) -> Self {
        let output = OutputConfig {
            physical_size: (1920, 1080),
            scale: 1.0,
            ..Default::default()
        };
        let mut socket = WaylandSocket::bind_headless();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        socket
            .insert_client_as_for_tests(server, true, false)
            .unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut f = Self {
            state: CompositorState::new(output),
            seat: InputSeat::new_test(1920, 1080),
            socket,
            conn,
            q,
            client: Client::default(),
            objects: None,
        };
        f.until(|f| {
            f.client.compositor.is_some()
                && f.client.shm.is_some()
                && f.client.wm.is_some()
                && f.client.seat.is_some()
                && f.client.manager.is_some()
        });
        let tablets = bind_tablet.then(|| {
            f.client.manager.as_ref().unwrap().get_tablet_seat(
                f.client.seat.as_ref().unwrap(),
                &qh,
                (),
            )
        });
        let surface = f
            .client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&qh, ());
        let xs = f
            .client
            .wm
            .as_ref()
            .unwrap()
            .get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id("bl553-drawing-client".into());
        surface.commit();
        f.until(|f| f.client.configured);
        let mut mem = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut mem, &[80, 120, 160, 255].repeat(320 * 240)).unwrap();
        let pool = f
            .client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(mem.as_fd(), 320 * 240 * 4, &qh, ());
        let buffer = pool.create_buffer(0, 320, 240, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 320, 240);
        surface.commit();
        f.until(|f| f.state.windows.values().any(|w| w.client_pixels.is_some()));
        let id = *f.state.windows.keys().next().unwrap();
        let w = f.state.windows.get_mut(&id).unwrap();
        w.geometry = crate::state::Rect {
            x: 100,
            y: 100,
            width: 320,
            height: 240,
        };
        w.chrome = false;
        w.ssd_radius = 0;
        f.state.motion.active.clear();
        f.state.retained.entering.clear();
        f.seat.cursor.x = 200.0;
        f.seat.cursor.y = 180.0;
        f.objects = Some((surface, xs, top, tablets, buffer));
        f
    }
}
struct Pad {
    child: std::process::Child,
    input: Option<std::process::ChildStdin>,
    output: std::sync::mpsc::Receiver<String>,
}
impl Drop for Pad {
    fn drop(&mut self) {
        // EOF lets Python destroy its device and private seat rule normally.
        self.input.take();
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(2));
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        // A killed producer cannot run finally; clean only its PID-owned rule.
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

impl Pad {
    fn new() -> (Self, String) {
        use std::io::BufRead;
        let mut child = std::process::Command::new("python3")
            .args(["-u", "-c", include_str!("bl553_uinput.py")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let pad = Self {
            child,
            input: Some(input),
            output: rx,
        };
        let path = pad
            .output
            .recv_timeout(sankasi_test_timing::scaled(Duration::from_secs(8)))
            .expect("uinput producer must create its event node");
        assert!(
            path.starts_with("/dev/input/event"),
            "unexpected producer output: {path}"
        );
        (pad, path)
    }
    fn run(&mut self, mode: &str, f: &mut Fixture) {
        use std::io::Write;
        writeln!(self.input.as_mut().unwrap(), "{mode}").unwrap();
        self.input.as_mut().unwrap().flush().unwrap();
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(8));
        loop {
            f.tick();
            if let Ok(line) = self.output.try_recv() {
                assert_eq!(line, format!("done {mode}"));
                break;
            }
            assert!(Instant::now() < until, "uinput {mode} timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
        // Dispatch the release packet and flush its resulting Wayland events.
        for _ in 0..30 {
            f.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

#[test]
#[serial_test::serial(bl553)]
fn bl553_uinput_tablet_reaches_a_live_drawing_client() {
    if unsafe { libc::geteuid() } != 0 {
        // BL4274: a host without passwordless sudo cannot run the real uinput child: the test is skipped there, not red
        if !std::process::Command::new("sudo").args(["-n", "true"]).output().map(|o| o.status.success()).unwrap_or(false) {
            eprintln!("skipped: this test re-runs itself with `sudo -n` for uinput and the host has no passwordless sudo");
            return;
        }
        let output = std::process::Command::new("sudo")
            .arg("-n")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "input::bl553_tests::bl553_uinput_tablet_reaches_a_live_drawing_client",
                "--nocapture",
            ])
            .output()
            .expect("real uinput test requires noninteractive sudo");
        assert!(
            output.status.success(),
            "real tablet child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        eprintln!("{}", String::from_utf8_lossy(&output.stdout));
        return;
    }
    let (mut pad, path) = Pad::new();
    let mut li = input::Libinput::new_from_path(LibinputInterface);
    let device = li
        .path_add_device(&path)
        .expect("libinput must accept the real tablet");
    assert!(device.has_capability(input::DeviceCapability::TabletTool));
    let mut f = Fixture::new();
    f.seat.libinput = Some(li);
    f.seat.test_mode = false;
    pad.run("prime", &mut f);
    assert_eq!(
        f.client.order,
        ["in", "out"],
        "real device must report its full initial proximity cycle"
    );
    f.client.order.clear();
    f.client.motions.clear();
    pad.run("hover", &mut f);
    f.until(|f| f.client.order.contains(&"in"));
    assert_eq!(f.client.tablets.len(), 1);
    assert_eq!(f.client.tools.len(), 1);
    assert_eq!(f.client.usb_ids, [(0x1234, 0x5678)]);
    assert!(f.client.names[0].starts_with("Sankasi BL553 tablet "));
    assert!(f.client.types.contains(&tool::Type::Pen));
    for cap in [
        tool::Capability::Pressure,
        tool::Capability::Tilt,
        tool::Capability::Distance,
    ] {
        assert!(
            f.client.capabilities.contains(&cap),
            "native capability {cap:?} must reach clients"
        );
    }
    let (x, y) = f.client.motions[0];
    assert!(
        (x - 92.0).abs() < 3.0 && (y - 116.0).abs() < 3.0,
        "coordinates must be surface-local, got ({x},{y})"
    );
    pad.run("down", &mut f);
    assert_eq!(
        f.state.focused_window,
        f.state.windows.keys().next().copied(),
        "pen contact focuses the drawing app"
    );
    pad.run("stroke", &mut f);
    assert_eq!(f.client.order, ["in", "down"]);
    assert!(
        f.client.motions.iter().any(|(x, _)| *x > 700.0),
        "implicit drawing grab survives leaving window bounds"
    );
    let lo = *f.client.pressures.iter().filter(|p| **p > 0).min().unwrap();
    let hi = *f.client.pressures.iter().max().unwrap();
    assert!(
        hi > lo + 20000 && hi <= 65535,
        "real pressure variation must reach brush handlers: {lo}..{hi}"
    );
    assert!(f.client.tilts.iter().any(|(x, y)| *x < -10.0 && *y > 5.0));
    assert!(f.client.tilts.iter().any(|(x, y)| *x > 10.0 && *y < 0.0));
    assert_eq!(
        f.client.buttons,
        [
            (0x14b, tool::ButtonState::Pressed),
            (0x14b, tool::ButtonState::Released)
        ]
    );
    pad.run("up", &mut f);
    pad.run("out", &mut f);
    assert_eq!(f.client.order, ["in", "down", "up", "out"]);
    for locked in [true, false] {
        pad.run("hover", &mut f);
        pad.run("down", &mut f);
        let n = f.client.order.len();
        if locked {
            f.state.session_lock_state = crate::state::SessionLockState::Locked;
        } else {
            f.state
                .consent
                .ask_quit_confirm(*f.state.windows.keys().next().unwrap(), "Drawing client");
        }
        f.until(|f| f.client.order.len() == n + 2);
        assert_eq!(
            &f.client.order[n..],
            ["up", "out"],
            "gate ends an existing stroke"
        );
        let counts = (
            f.client.pressures.len(),
            f.client.motions.len(),
            f.client.buttons.len(),
        );
        pad.run("stroke", &mut f);
        assert_eq!(
            counts,
            (
                f.client.pressures.len(),
                f.client.motions.len(),
                f.client.buttons.len()
            ),
            "blocked tablet input must not reach an app"
        );
        assert!(f.state.pending_tablet_events.is_empty());
        f.state.session_lock_state = crate::state::SessionLockState::Unlocked;
        f.state.consent = Default::default();
        pad.run("up", &mut f);
        pad.run("out", &mut f);
    }
    pad.run("eraser", &mut f);
    assert!(f.client.types.contains(&tool::Type::Eraser));
    assert_eq!(f.client.tools.len(), 2, "eraser is a distinct tool");
    // A client closing its canvas during a stroke must release the grab too.
    pad.run("down", &mut f);
    let end = f.client.order.len();
    let (surface, xs, top, _, _) = f.objects.as_ref().unwrap();
    top.destroy();
    xs.destroy();
    surface.destroy();
    f.until(|f| f.client.order.len() == end + 2);
    assert_eq!(
        &f.client.order[end..],
        ["up", "out"],
        "closing the canvas terminates its stroke"
    );
    pad.run("unplug", &mut f);
    f.until(|f| f.client.order.contains(&"tablet-removed"));
    assert_eq!(
        f.client
            .order
            .iter()
            .filter(|e| **e == "tool-removed")
            .count(),
        2
    );
    assert!(f.client.frames.windows(2).all(|t| t[0] <= t[1]));
    println!("BL553 real uinput -> libinput -> tablet-v2: pressure {lo}..{hi}, tilt, local motion, tip/button lifecycle, implicit grab, eraser, lock/consent and unplug passed");
}

#[test]
#[serial_test::serial(bl553)]
fn bl553_late_tablet_binding_enters_before_delivering_motion() {
    if unsafe { libc::geteuid() } != 0 {
        // BL4274: a host without passwordless sudo cannot run the real uinput child: the test is skipped there, not red
        if !std::process::Command::new("sudo").args(["-n", "true"]).output().map(|o| o.status.success()).unwrap_or(false) {
            eprintln!("skipped: this test re-runs itself with `sudo -n` for uinput and the host has no passwordless sudo");
            return;
        }
        let output = std::process::Command::new("sudo")
            .arg("-n")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "input::bl553_tests::bl553_late_tablet_binding_enters_before_delivering_motion",
                "--nocapture",
            ])
            .output()
            .expect("real uinput test requires noninteractive sudo");
        assert!(
            output.status.success(),
            "late-binding child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        eprintln!("{}", String::from_utf8_lossy(&output.stdout));
        return;
    }
    let (mut pad, path) = Pad::new();
    let mut li = input::Libinput::new_from_path(LibinputInterface);
    let device = li
        .path_add_device(&path)
        .expect("libinput must accept real tablet");
    assert!(device.has_capability(input::DeviceCapability::TabletTool));
    let mut f = Fixture::new_with_bind(false);
    f.seat.libinput = Some(li);
    f.seat.test_mode = false;
    pad.run("prime", &mut f);
    pad.run("hover", &mut f);
    assert!(
        f.client.tools.is_empty(),
        "canvas deliberately has not bound its tablet seat yet"
    );
    let tablets = f.client.manager.as_ref().unwrap().get_tablet_seat(
        f.client.seat.as_ref().unwrap(),
        &f.q.handle(),
        (),
    );
    f.objects.as_mut().unwrap().3 = Some(tablets);
    f.until(|f| f.client.tools.len() == 1);
    assert!(f.client.order.is_empty());
    pad.run("motion", &mut f);
    f.until(|f| f.client.order.contains(&"in"));
    assert_eq!(
        f.client.order,
        ["in"],
        "late tablet binding needs proximity before axes"
    );
    assert!(f
        .client
        .motions
        .iter()
        .all(|(x, y)| *x >= 0.0 && *x < 320.0 && *y >= 0.0 && *y < 240.0));
    pad.run("down", &mut f);
    pad.run("up", &mut f);
    pad.run("out", &mut f);
    assert_eq!(f.client.order, ["in", "down", "up", "out"]);
    pad.run("unplug", &mut f);
    f.until(|f| f.client.order.contains(&"tablet-removed"));
    assert_eq!(
        f.client
            .order
            .iter()
            .filter(|e| **e == "tool-removed")
            .count(),
        1
    );
    println!("BL553 late binding: real hovering pen enters newly bound client before axes and completes stroke/unplug");
}

#[test]
fn bl553_tool_identity_keeps_all_serial_and_hardware_id_bits() {
    use crate::state::{PendingTabletEvent, TabletDeviceInfo, TabletToolInfo};
    let mut f = Fixture::new();
    let serial = 0x1234_5678_9abc_def0;
    let hardware_id = 0xfedc_ba98_7654_3210;
    f.state
        .pending_tablet_events
        .push(PendingTabletEvent::Identity {
            device: TabletDeviceInfo {
                sysname: "bl553-protocol".into(),
                name: "Protocol identity".into(),
                vendor: 0x1234,
                product: 0x5678,
                syspath: None,
            },
            tool: TabletToolInfo {
                kind: Some(input::event::tablet_tool::TabletToolType::Pen),
                serial,
                hardware_id,
                pressure: true,
                tilt: true,
                distance: false,
                rotation: false,
                slider: false,
                wheel: false,
            },
        });
    f.until(|f| f.client.serials.len() == 1 && f.client.hardware_ids.len() == 1);
    assert_eq!(
        f.client.serials,
        [serial],
        "tool serial must round-trip through tablet-v2 without losing bits"
    );
    assert_eq!(
        f.client.hardware_ids,
        [hardware_id],
        "hardware ID must round-trip through tablet-v2 without losing bits"
    );
}
