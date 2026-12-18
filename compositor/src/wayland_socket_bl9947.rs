//! BL9947: a finger on an X11 window (the Claude desktop app, Slack) did nothing: Xwayland takes wl_touch for every X11 app, so the windows
//! counted as touch-aware and got no pointer click. A tap is a click for every X11 app; a drag scrolls one that does not read touches (one
//! that does gets the touch: BL10033). Run against the real Xwayland: an xterm with mouse reporting on writes down every button press, release and wheel step it gets.
use super::{server::WaylandDisplay, WaylandSocket};
use crate::{
    input::{CollectedEvent, InputSeat},
    state::{CompositorState, OutputConfig, WindowId},
    windows, xwayland,
};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const NAME: &str = "wayland_socket::bl9947::a_finger_taps_and_scrolls_an_x11_window";

pub(super) struct Client(pub(super) Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) struct Rig {
    pub(super) socket: WaylandSocket,
    pub(super) state: CompositorState,
    pub(super) seat: InputSeat,
    pub(super) began: Instant,
    pub(super) heard: PathBuf,
}

impl Rig {
    pub(super) fn display(&mut self) -> &mut WaylandDisplay {
        self.socket.wayland_display.as_mut().unwrap()
    }

    /// One pass of the main loop, in its order.
    pub(super) fn turn(&mut self) {
        self.socket.deliver_pointer_events(&mut self.state);
        self.socket.send_touch_events(&mut self.state);
        let display = self.socket.wayland_display.as_mut().unwrap();
        display.dispatch_clients().unwrap();
        display.drain_pending_buffers(&mut self.state);
        display.sync_x11_windows(&mut self.state);
        display.send_configures(&mut self.state);
        let output = display._outputs[0].clone();
        for surface in display.state.window_surfaces.values() {
            smithay::desktop::utils::send_frames_surface_tree(surface, &output, self.began.elapsed(), None, |_, _| Some(output.clone()));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    pub(super) fn until(&mut self, what: &str, done: impl Fn(&mut Rig) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out: {what}; the app heard {:?}", self.reports());
            self.turn();
        }
    }

    /// The button of each mouse report the app got: 0 left press, 3 release, 64 and 65 the wheel.
    fn reports(&self) -> Vec<u8> {
        let bytes = std::fs::read(&self.heard).unwrap_or_default();
        bytes.windows(6).filter(|w| w.starts_with(b"\x1b[M")).map(|w| w[3] - 32).collect()
    }

    fn touch(&mut self, events: Vec<CollectedEvent>) {
        for event in events {
            self.seat.handle_events(vec![event, CollectedEvent::TouchFrame], &mut self.state);
            for _ in 0..4 {
                self.turn();
            }
        }
        for _ in 0..40 {
            self.turn();
        }
    }
}

#[test]
fn a_finger_taps_and_scrolls_an_x11_window() {
    if std::env::var_os("BL9947_PROBE").is_none() {
        // PATH, DISPLAY and the runtime directory belong to the process
        let out = Command::new(std::env::current_exe().unwrap()).args(["--exact", NAME, "--nocapture"]).env("BL9947_PROBE", "1").output().unwrap();
        let (o, e) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && o.contains("1 passed"), "isolated Xwayland probe failed:\n{o}\n{e}");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("XDG_STATE_HOME", root.path().join("state"));
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", root.path().display()));
    let output = OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() };
    let display = WaylandDisplay::new(&output).unwrap();
    let mut rig = Rig {
        socket: WaylandSocket::from_display_for_tests(display),
        state: CompositorState::new(output),
        seat: InputSeat::new_test(1280, 800),
        began: Instant::now(),
        heard: root.path().join("heard"),
    };
    rig.state.display_modes.reduced_motion = true;
    rig.display().start_xwayland().unwrap();
    rig.until("Xwayland is ready", |r| r.display().state.xwm.is_some());
    let number = rig.display().state.xwayland_display.unwrap();
    let script = format!("stty raw -echo; printf '\\033[?1000h'; exec cat > '{}'", rig.heard.display());
    let _xterm = Client(
        Command::new("/usr/bin/xterm")
            .env("DISPLAY", format!(":{number}"))
            .args(["-title", "BL9947", "-geometry", "60x20+80+100", "-e", "/bin/sh", "-c", &script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let find = |r: &Rig| -> Option<WindowId> {
        r.state.windows.iter().find_map(|(id, w)| (xwayland::is_x11_window(*id) && w.title == "BL9947" && w.client_pixels.is_some()).then_some(*id))
    };
    rig.until("the xterm shows its first picture", |r| find(r).is_some());
    rig.until("the app listens", |r| r.heard.exists());
    let id = find(&rig).unwrap();
    windows::set_focus(&mut rig.state, None);
    rig.touch(vec![]);
    let g = rig.state.windows[&id].geometry;
    let (x, y) = (g.x as f64 + g.width as f64 / 2.0, g.y as f64 + g.height as f64 / 2.0);

    // a tap is one click, not none and not two (Xwayland would make one of the touch as well)
    rig.touch(vec![CollectedEvent::TouchDown { slot: 0, x, y, time: 1000 }, CollectedEvent::TouchUp { slot: 0, time: 1060 }]);
    assert_eq!(rig.reports(), [0, 3], "a tap is a left click: a press and a release");
    assert_eq!(rig.state.focused_window, Some(id), "and focuses the window");

    // a finger dragged up scrolls, with no button held: the wheel goes down
    let mut drag = vec![CollectedEvent::TouchDown { slot: 0, x, y, time: 3000 }];
    drag.extend((1..=12).map(|i| CollectedEvent::TouchMotion { slot: 0, x, y: y - 16.0 * i as f64, time: 3000 + 16 * i }));
    drag.push(CollectedEvent::TouchUp { slot: 0, time: 3300 });
    rig.touch(drag);
    let scrolled = rig.reports()[2..].to_vec();
    assert!(!scrolled.is_empty() && scrolled.iter().all(|b| *b == 65), "a finger dragged up scrolls down: {scrolled:?}");
}
