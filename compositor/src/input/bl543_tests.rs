//! BL543: live Wayland pinch/scroll delivery, plus an isolated real uinput pad.
use super::*;
use crate::state::{OutputConfig, PendingPinchEvent};
use crate::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1 as pinch, zwp_pointer_gestures_v1 as manager,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Clone, Copy)]
enum P {
    Begin {
        time: u32,
        fingers: u32,
    },
    Update {
        time: u32,
        dx: f64,
        dy: f64,
        scale: f64,
        rotation: f64,
    },
    End {
        time: u32,
        cancelled: bool,
    },
}
impl From<P> for PendingPinchEvent {
    fn from(p: P) -> Self {
        let mut e = Self {
            phase: SwipePhase::Begin,
            time_msec: 0,
            fingers: 2,
            delta: (0.0, 0.0),
            scale: 1.0,
            rotation: 0.0,
            cancelled: false,
            position: (0.0, 0.0),
            target: None,
        };
        match p {
            P::Begin { time, fingers } => {
                e.time_msec = time;
                e.fingers = fingers;
            }
            P::Update {
                time,
                dx,
                dy,
                scale,
                rotation,
            } => {
                e.phase = SwipePhase::Update;
                e.time_msec = time;
                e.delta = (dx, dy);
                e.scale = scale;
                e.rotation = rotation;
            }
            P::End { time, cancelled } => {
                e.phase = SwipePhase::End;
                e.time_msec = time;
                e.cancelled = cancelled;
            }
        }
        e
    }
}
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    manager: Option<manager::ZwpPointerGesturesV1>,
    configured: bool,
    times: Vec<u32>,
    begins: Vec<u32>,
    scales: Vec<f64>,
    ends: Vec<bool>,
    sources: Vec<wl_pointer::AxisSource>,
    scrolls: Vec<f64>,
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
                "zwp_pointer_gestures_v1" => s.manager = Some(r.bind(name, 1, q, ())),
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
impl Dispatch<pinch::ZwpPointerGesturePinchV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &pinch::ZwpPointerGesturePinchV1,
        e: pinch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            pinch::Event::Begin { fingers, time, .. } => {
                s.times.push(time);
                s.begins.push(fingers);
            }
            pinch::Event::Update { scale, time, .. } => {
                s.times.push(time);
                s.scales.push(scale);
            }
            pinch::Event::End {
                cancelled, time, ..
            } => {
                s.times.push(time);
                s.ends.push(cancelled != 0);
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_pointer::Event::Axis { value, .. } => s.scrolls.push(value),
            wl_pointer::Event::AxisSource {
                axis_source: wayland_client::WEnum::Value(source),
            } => s.sources.push(source),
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
delegate_noop!(Client: ignore manager::ZwpPointerGesturesV1);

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
        wl_pointer::WlPointer,
        pinch::ZwpPointerGesturePinchV1,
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
        let pointer = f.client.seat.as_ref().unwrap().get_pointer(&qh, ());
        let gesture = f
            .client
            .manager
            .as_ref()
            .unwrap()
            .get_pinch_gesture(&pointer, &qh, ());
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
        top.set_app_id("bl543-zoom-client".into());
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
        f.objects = Some((surface, xs, top, pointer, gesture, buffer));
        f
    }
    fn event(&mut self, e: P) {
        self.seat
            .device_events(vec![pinch_event(e)], &mut self.state);
        self.tick();
    }
}

#[test]
#[serial_test::serial(bl543)]
fn bl543_live_wayland_client_receives_pinch_zoom_scroll_and_cancellation() {
    let mut f = Fixture::new();
    f.event(P::Begin {
        time: 1_000_010,
        fingers: 2,
    });
    f.event(P::Update {
        time: 1_000_020,
        dx: 0.0,
        dy: 0.0,
        scale: 1.5,
        rotation: 0.0,
    });
    f.event(P::End {
        time: 1_000_030,
        cancelled: false,
    });
    f.until(|f| !f.client.ends.is_empty());
    assert_eq!(f.client.begins, vec![2]);
    assert_eq!(f.client.scales, vec![1.5]);
    assert_eq!(f.client.ends, vec![false]);
    // A new pinch scales relative to its own begin, including inward zoom.
    f.event(P::Begin {
        time: 1_000_040,
        fingers: 2,
    });
    f.event(P::Update {
        time: 1_000_050,
        dx: 0.0,
        dy: 0.0,
        scale: 0.75,
        rotation: 0.0,
    });
    // Pointer focus leaving the surface must cancel the active pinch.
    f.seat.device_events(
        vec![CollectedEvent::PointerMotionAbsolute { x: 700.0, y: 500.0 }],
        &mut f.state,
    );
    f.until(|f| f.client.ends.len() == 2);
    assert_eq!(f.client.scales, vec![1.5, 0.75]);
    assert_eq!(f.client.ends, vec![false, true]);
    assert_eq!(f.client.times.len(), 6);
    assert!(
        f.client.times.windows(2).all(|t| t[0] <= t[1]),
        "pinch updates and focus-leave cancellation share the pointer clock: {:?}",
        f.client.times
    );
    f.seat.cursor.x = 200.0;
    f.seat.cursor.y = 180.0;
    f.seat.device_events(
        vec![CollectedEvent::Scroll(crate::state::ScrollEvent {
            source: crate::state::ScrollSource::Finger,
            v: Some(15.0),
            h: None,
            v120: None,
            h120: None,
        })],
        &mut f.state,
    );
    f.until(|f| !f.client.scrolls.is_empty());
    assert!(f.client.sources.contains(&wl_pointer::AxisSource::Finger));
    assert_eq!(f.client.scrolls, vec![15.0]);
    // Preserve callers of the existing public queue without input-order markers.
    let target = f.state.windows.keys().next().copied();
    for event in [
        P::Begin {
            time: 10,
            fingers: 2,
        },
        P::Update {
            time: 20,
            dx: 0.0,
            dy: 0.0,
            scale: 2.0,
            rotation: 0.0,
        },
        P::End {
            time: 30,
            cancelled: false,
        },
    ] {
        let mut event: PendingPinchEvent = event.into();
        event.position = (200.0, 180.0);
        event.target = target;
        f.state.pending_pinch_events.push(event);
    }
    f.until(|f| f.client.ends.len() == 3);
    assert_eq!(f.client.scales, vec![1.5, 0.75, 2.0]);
    assert_eq!(f.client.ends, vec![false, true, false]);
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
            "/run/udev/rules.d/99-sankasi-bl543-{}.rules",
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
            .args(["-u", "-c", include_str!("bl543_uinput.py")])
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
#[serial_test::serial(bl543)]
fn bl543_uinput_touchpad_drives_workspace_pinch_and_scroll() {
    // Cargo compiles/runs on the build host via the builder wrapper. Only this exact test
    // executable re-enters as root, for uinput and its isolated event node.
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
                "input::bl543_tests::bl543_uinput_touchpad_drives_workspace_pinch_and_scroll",
                "--nocapture",
            ])
            .output()
            .expect("headless uinput test requires noninteractive sudo");
        assert!(
            output.status.success(),
            "real uinput child failed:\n{}\n{}",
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
        .expect("libinput must classify the real virtual touchpad");
    assert!(
        device.has_capability(input::DeviceCapability::Gesture),
        "virtual device must support libinput gestures"
    );
    let mut f = Fixture::new();
    f.seat.libinput = Some(li);
    f.seat.test_mode = false;
    while f.state.pane.workspaces().len() < 2 {
        f.state.pane.add_workspace().unwrap();
    }
    assert_eq!(f.state.pane.active_workspace(), 0);
    pad.run("swipe-left", &mut f);
    assert_eq!(
        f.state.pane.active_workspace(),
        1,
        "real three-finger libinput swipe switches workspace"
    );
    pad.run("swipe-right", &mut f);
    assert_eq!(
        f.state.pane.active_workspace(),
        0,
        "reverse swipe returns to the client workspace"
    );
    f.seat.cursor.x = 200.0;
    f.seat.cursor.y = 180.0;
    pad.run("pinch-out", &mut f);
    assert!(
        f.client.begins.contains(&2),
        "real pinch began on the Wayland client"
    );
    assert!(
        f.client.scales.iter().any(|s| *s > 1.2),
        "real outward pinch supplies zoom-in scale: {:?}",
        f.client.scales
    );
    assert_eq!(f.client.ends, vec![false]);
    f.client.scales.clear();
    f.seat.cursor.x = 200.0;
    f.seat.cursor.y = 180.0;
    pad.run("pinch-in", &mut f);
    assert!(
        f.client.scales.iter().any(|s| *s < 0.8),
        "real inward pinch supplies zoom-out scale: {:?}",
        f.client.scales
    );
    assert_eq!(f.client.ends, vec![false, false]);
    f.seat.cursor.x = 200.0;
    f.seat.cursor.y = 180.0;
    pad.run("scroll", &mut f);
    assert!(f.client.sources.contains(&wl_pointer::AxisSource::Finger));
    assert!(
        f.client.scrolls.iter().any(|s| s.abs() > 0.1),
        "real two-finger motion scrolls the client"
    );
    assert_eq!(
        f.state.pane.active_workspace(),
        0,
        "pinch and two-finger scroll do not switch workspaces"
    );
    println!("BL543 uinput: two workspace directions, pinch out/in and finger-scroll delivered through libinput to a real Wayland client");
}

#[test]
fn bl543_locked_and_consent_input_gates_drop_pinches() {
    for locked in [true, false] {
        let mut state = CompositorState::new(OutputConfig::default());
        let mut seat = InputSeat::new_test(1920, 1080);
        if locked {
            state.session_lock_state = crate::state::SessionLockState::Locked;
        } else {
            state
                .consent
                .ask_quit_confirm(WindowId(1), "Gesture client");
            assert!(state.consent.holds(state.session_lock_state));
        }
        let events = || {
            vec![
                pinch_event(P::Begin {
                    time: 10,
                    fingers: 2,
                }),
                pinch_event(P::Update {
                    time: 20,
                    dx: 0.0,
                    dy: 0.0,
                    scale: 1.5,
                    rotation: 0.0,
                }),
                pinch_event(P::End {
                    time: 30,
                    cancelled: false,
                }),
            ]
        };
        seat.device_events(events(), &mut state);
        seat.handle_events(events(), &mut state);
        assert!(
            state.pending_pointer_events.is_empty() && state.pending_pinch_events.is_empty(),
            "locked={locked}: neither device nor injected pinches reach the application"
        );
    }
}

fn pinch_event(event: P) -> CollectedEvent {
    CollectedEvent::Pinch(event.into())
}

#[test]
#[serial_test::serial(bl543)]
fn bl543_batched_pointer_leave_cancels_pinch_in_input_order() {
    let mut f = Fixture::new();
    f.seat.device_events(
        vec![
            pinch_event(P::Begin {
                time: 1_000_010,
                fingers: 2,
            }),
            pinch_event(P::Update {
                time: 1_000_020,
                dx: 0.0,
                dy: 0.0,
                scale: 1.5,
                rotation: 0.0,
            }),
            CollectedEvent::PointerMotionAbsolute { x: 700.0, y: 500.0 },
            pinch_event(P::End {
                time: 1_000_030,
                cancelled: false,
            }),
        ],
        &mut f.state,
    );
    f.until(|f| !f.client.ends.is_empty());
    assert_eq!(f.client.begins, vec![2]);
    assert_eq!(f.client.scales, vec![1.5]);
    assert_eq!(
        f.client.ends,
        vec![true],
        "pointer leave cancels the ongoing pinch even when input arrives in one dispatch batch"
    );
}
