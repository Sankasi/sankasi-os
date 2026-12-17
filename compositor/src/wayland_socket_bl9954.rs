//! BL9954: YouTube in Chrome (an X11 app under Xwayland on PC5) asked for full screen and stayed a normal window under the
//! top bar. Run against the real Xwayland: an xterm that sends a real `_NET_WM_STATE` CLIENT_MESSAGE, the way a video player does.
use super::server::WaylandDisplay;
use crate::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows, xwayland,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const NAME: &str = "an_x11_client_full_screen_message_fills_the_output_and_puts_it_back";

struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs `name` alone in a process of its own (PATH, DISPLAY and the runtime directory belong to the process); true in that process.
fn in_probe(name: &str) -> bool {
    if std::env::var_os("BL9954_PROBE").is_some() {
        return true;
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("wayland_socket::bl9954::{name}"), "--nocapture"])
        .env("BL9954_PROBE", "1")
        .output()
        .unwrap();
    let (o, e) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && o.contains("1 passed"), "isolated Xwayland probe failed:\n{o}\n{e}");
    false
}

struct Rig {
    display: WaylandDisplay,
    state: CompositorState,
    clients: Vec<Client>,
    began: Instant,
    _root: tempfile::TempDir,
}

impl Rig {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_STATE_HOME", root.path().join("state"));
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", root.path().display()));
        let output = OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() };
        let mut display = WaylandDisplay::new(&output).unwrap();
        let mut state = CompositorState::new(output);
        state.display_modes.reduced_motion = true;
        state.cursor_position = (-100.0, -100.0);
        display.start_xwayland().unwrap();
        let mut rig = Rig { display, state, clients: Vec::new(), began: Instant::now(), _root: root };
        rig.until("Xwayland is ready", |r| r.display.state.xwm.is_some());
        rig
    }

    /// One pass of the main loop, in its order.
    fn turn(&mut self) {
        self.display.dispatch_clients().unwrap();
        self.display.drain_pending_buffers(&mut self.state);
        self.display.sync_x11_windows(&mut self.state);
        self.display.send_configures(&mut self.state);
        let output = self.display._outputs[0].clone();
        for surface in self.display.state.window_surfaces.values() {
            smithay::desktop::utils::send_frames_surface_tree(
                surface,
                &output,
                self.began.elapsed(),
                None,
                |_, _| Some(output.clone()),
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    fn until(&mut self, what: &str, done: impl Fn(&Rig) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out: {what}");
            self.turn();
        }
    }

    /// Some more turns of the loop: whatever a late pass does to the window has happened.
    fn settle(&mut self) {
        for _ in 0..40 {
            self.turn();
        }
    }

    fn xterm(&mut self, title: &str) -> WindowId {
        let number = self.display.state.xwayland_display.unwrap();
        self.clients.push(Client(
            Command::new("/usr/bin/xterm")
                .env("DISPLAY", format!(":{number}"))
                .args(["-title", title, "-geometry", "48x12+80+100", "-e", "/bin/sleep", "120"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        ));
        let find = |r: &Rig| {
            r.state.windows.iter().find_map(|(id, w)| {
                (xwayland::is_x11_window(*id) && w.title == title && w.client_pixels.is_some()).then_some(*id)
            })
        };
        self.until("the xterm shows its first picture", |r| find(r).is_some());
        find(self).unwrap()
    }

    /// The X11 window of a compositor window (what a client message is sent to).
    fn x_window(&self, id: WindowId) -> u32 {
        self.display
            .state
            .x11_surfaces
            .get(&id)
            .map(|s| s.window_id().into())
            .unwrap_or_else(|| panic!("no X11 window for {id:?}"))
    }

    /// An X11 app asks the window manager for (or out of) full screen: a `_NET_WM_STATE` CLIENT_MESSAGE of the kind Chrome
    /// and a video player send, from its own window.
    fn full_screen_message(&self, id: WindowId, action: u32) {
        let number = self.display.state.xwayland_display.unwrap();
        let (conn, _screen) = x11rb::connect(Some(&format!(":{number}"))).expect("connect to Xwayland");
        let root = conn.setup().roots[0].root;
        let atom = |name: &str| {
            x11rb::protocol::xproto::intern_atom(&conn, false, name.as_bytes())
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let (state, fullscreen) = (atom("_NET_WM_STATE"), atom("_NET_WM_STATE_FULLSCREEN"));
        use x11rb::protocol::xproto::{ClientMessageData, ClientMessageEvent, EventMask};
        let event = ClientMessageEvent {
            response_type: x11rb::protocol::xproto::CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: self.x_window(id),
            type_: state,
            data: ClientMessageData::from([action, state, fullscreen, 0, 0]),
        };
        x11rb::protocol::xproto::send_event(&conn, false, root, EventMask::SUBSTRUCTURE_REDIRECT, event)
            .unwrap()
            .check()
        .unwrap();
        use x11rb::connection::Connection as _;
        conn.flush().unwrap();
    }
}

/// BL9954: an X11 client asks for full screen: the window takes the whole output over the top bar and the bar hides; asking
/// to leave puts it back exactly where it was.
#[test]
fn an_x11_client_full_screen_message_fills_the_output_and_puts_it_back() {
    if !in_probe(NAME) {
        return;
    }
    let mut rig = Rig::new();
    let id = rig.xterm("BL9954 one");
    let before = rig.state.windows[&id].geometry;
    let (ow, oh) = rig.state.primary_output().logical_size();

    rig.full_screen_message(id, 1 /* _NET_WM_STATE_ADD */);
    rig.until("the X11 window is full screen", |r| r.state.windows[&id].fullscreen);
    rig.settle();
    let w = &rig.state.windows[&id];
    assert!(w.fullscreen, "full screen");
    assert_eq!(w.geometry, Rect { x: 0, y: 0, width: ow, height: oh }, "the whole output, over the top bar");
    assert!(rig.state.auto_hide_bars, "the top bar hides");
    let p = w.client_pixels.as_ref().unwrap();
    assert_eq!((p.width, p.height), (ow, oh), "and the client draws all of it");

    rig.full_screen_message(id, 0 /* _NET_WM_STATE_REMOVE */);
    rig.until("the X11 window left full screen", |r| !r.state.windows[&id].fullscreen);
    rig.settle();
    let w = &rig.state.windows[&id];
    assert!(!w.fullscreen, "left full screen");
    assert_eq!(w.geometry, before, "back at its place and size, title bar and all");
    assert!(!rig.state.auto_hide_bars, "the top bar is back");
}

/// BL9954: a window that is not full screen and never asks stays a normal window: no bar hidden, nothing changed.
#[test]
fn an_x11_window_that_does_not_ask_is_left_alone() {
    if !in_probe("an_x11_window_that_does_not_ask_is_left_alone") {
        return;
    }
    let mut rig = Rig::new();
    let id = rig.xterm("BL9954 two");
    let before = rig.state.windows[&id].geometry;
    rig.settle();
    let w = &rig.state.windows[&id];
    assert!(!w.fullscreen && !rig.state.auto_hide_bars, "untouched");
    assert_eq!(w.geometry, before, "untouched");
}

impl Rig {
    /// The X server's input focus (a toplevel, or a child of it).
    fn x_focus(&self) -> u32 {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let (conn, _) = x11rb::connect(Some(&format!(":{}", self.display.state.xwayland_display.unwrap()))).unwrap();
        let focus = conn.get_input_focus().unwrap().reply().unwrap().focus;
        focus
    }
}

/// BL9954: a window that opened by itself and is in front has the X server's input focus; the keys went to the X11 window clicked last.
#[test]
fn the_window_in_front_has_the_x_servers_input_focus() {
    if !in_probe("the_window_in_front_has_the_x_servers_input_focus") {
        return;
    }
    let mut rig = Rig::new();
    let one = rig.xterm("BL9954 first");
    windows::set_focus(&mut rig.state, Some(one));
    rig.settle();
    assert_eq!(rig.x_focus(), rig.x_window(one));
    let two = rig.xterm("BL9954 second");
    windows::set_focus(&mut rig.state, Some(two));
    rig.settle();
    assert_eq!(rig.x_focus(), rig.x_window(two), "nothing was clicked");
}

/// BL9954: the compositor took the window out of full screen (F11): the client can ask again, and while it has asked itself Escape is its own.
#[test]
fn a_client_can_ask_again_after_the_compositor_left_full_screen() {
    if !in_probe("a_client_can_ask_again_after_the_compositor_left_full_screen") {
        return;
    }
    let mut rig = Rig::new();
    let id = rig.xterm("BL9954 again");
    rig.full_screen_message(id, 1);
    rig.until("full screen", |r| r.state.windows[&id].fullscreen);
    assert!(rig.state.client_fullscreen.contains(&id));
    windows::set_fullscreen(&mut rig.state, id, false).unwrap();
    assert!(!rig.state.client_fullscreen.contains(&id));
    rig.settle();
    rig.full_screen_message(id, 1);
    rig.until("full screen again", |r| r.state.windows[&id].fullscreen);
}

/// By hand: BL9954_CMD runs against this desk for BL9954_SECS, each line of $XDG_RUNTIME_DIR/do is done once: `focus`, `leave`, `enter`.
/// What the windows are is written to $XDG_RUNTIME_DIR/is.
#[test]
#[ignore]
fn by_hand() {
    if !in_probe("by_hand") {
        return;
    }
    let mut rig = Rig::new();
    let dir = std::path::PathBuf::from(std::env::var_os("BL9954_DIR").unwrap());
    let wayland = wayland_server::ListeningSocket::bind("wayland-bl9954").unwrap();
    let cmd = Command::new("bash").args(["-c", &std::env::var("BL9954_CMD").unwrap()])
        .env("DISPLAY", format!(":{}", rig.display.state.xwayland_display.unwrap())).spawn().unwrap();
    rig.clients.push(Client(cmd));
    let end = Instant::now() + Duration::from_secs(std::env::var("BL9954_SECS").unwrap().parse().unwrap());
    while Instant::now() < end {
        rig.turn();
        crate::fullscreen_bar::step(&mut rig.state, Instant::now());
        while let Ok(Some(stream)) = wayland.accept() {
            let _ = rig.display.insert_client(stream);
        }
        // the app's main window, not its bubbles and menus
        let Some(id) = rig.state.windows.values().max_by_key(|w| (w.client_pixels.is_some(), w.geometry.width * w.geometry.height)).map(|w| w.id) else { continue };
        let w = &rig.state.windows[&id];
        std::fs::write(dir.join("is"), format!("{:?} fullscreen {} client {} bar hidden {:?}", w.geometry, w.fullscreen, rig.state.client_fullscreen.contains(&id), rig.state.fullscreen_bar.hidden)).unwrap();
        if let Ok(what) = std::fs::read_to_string(dir.join("do")) {
            let _ = std::fs::remove_file(dir.join("do"));
            match what.trim() {
                "focus" => {
                    windows::set_focus(&mut rig.state, Some(id));
                    let to = rig.display.state.window_surfaces.get(&id).cloned();
                    let keyboard = rig.display.state.seat.as_ref().and_then(|s| s.get_keyboard()).unwrap();
                    keyboard.set_focus(&mut rig.display.state, to, smithay::utils::SERIAL_COUNTER.next_serial());
                }
                "leave" => { let _ = windows::set_fullscreen(&mut rig.state, id, false); },
                "enter" => { let _ = windows::set_fullscreen(&mut rig.state, id, true); },
                _ => {}
            }
        }
    }
}
