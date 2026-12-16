//! BL9870: a window that went full screen while it was maximized (F11) was moved back below the top bar with its title bar hidden: an
//! empty band, no traffic lights. Run against the real Xwayland with real xterms.
use super::server::WaylandDisplay;
use crate::{
    shell, ssd,
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows, xwayland,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs `name` alone in a process of its own (PATH, DISPLAY and the runtime directory belong to the process); true in that process.
fn in_probe(name: &str) -> bool {
    if std::env::var_os("BL9870_PROBE").is_some() {
        return true;
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("wayland_socket::bl9870::{name}"), "--nocapture"])
        .env("BL9870_PROBE", "1")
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

    fn turn(&mut self) {
        self.display.dispatch_clients().unwrap();
        self.display.drain_pending_buffers(&mut self.state);
        self.display.sync_x11_windows(&mut self.state);
        self.display.send_configures(&mut self.state);
        // Xwayland commits its next picture after the frame callback of the last
        let output = self.display._outputs[0].clone();
        for surface in self.display.state.window_surfaces.values() {
            smithay::desktop::utils::send_frames_surface_tree(surface, &output, self.began.elapsed(), None, |_, _| Some(output.clone()));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    fn until(&mut self, what: &str, done: impl Fn(&Rig) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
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
        self.state.motion.active.clear();
        self.state.retained.entering.clear();
    }

    fn xterm(&mut self, title: &str) -> WindowId {
        let number = self.display.state.xwayland_display.unwrap();
        self.clients.push(Client(
            Command::new("/usr/bin/xterm")
                .env("DISPLAY", format!(":{number}"))
                .args(["-title", title, "-geometry", "48x12+80+100", "-e", "/bin/sleep", "60"])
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

    fn maximize(&mut self, id: WindowId) {
        if !self.state.windows[&id].maximized {
            self.display.toggle_maximize(&mut self.state, id);
        }
        self.settle();
        assert_eq!(self.state.windows[&id].geometry, windows::maximized_rect(&self.state, true));
    }

    /// The three traffic lights of `id` are on the screen, at the places a click finds them.
    fn assert_lights(&mut self, id: WindowId, when: &str) {
        windows::set_focus(&mut self.state, Some(id));
        self.settle();
        let w = &self.state.windows[&id];
        let look = shell::SsdLook::for_state(&self.state);
        let frame = shell::capture_screenshot(&self.state).unwrap();
        let bar = ssd::titlebar_rect(w);
        assert_eq!(bar.height, ssd::TITLEBAR_HEIGHT, "{when}: a title bar");
        for (i, b) in ssd::button_rects(w).iter().enumerate() {
            // beside the glyph in the middle of the disc
            let (x, y) = (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2 - 5);
            let o = (y as usize * 1280 + x as usize) * 4;
            let got = &frame[o..o + 3];
            assert!(got.iter().zip(look.ctl[i]).all(|(a, b)| a.abs_diff(b) <= 24), "{when}: traffic light {i} is missing: {got:?}");
            assert_eq!(ssd::hit_test_button(w, x, y), Some(i), "{when}: a click on light {i}");
        }
    }
}

#[test]
fn a_maximized_x11_window_fills_the_screen_in_full_screen_and_has_its_lights_back_after() {
    if !in_probe("a_maximized_x11_window_fills_the_screen_in_full_screen_and_has_its_lights_back_after") {
        return;
    }
    let mut rig = Rig::new();
    let id = rig.xterm("BL9870 one");
    rig.maximize(id);
    rig.assert_lights(id, "maximized");
    let desktops = (rig.state.pane.workspaces().len(), rig.state.pane.active_workspace());
    // the F11 key
    let mut seat = crate::input::InputSeat::new_test(1280, 800);
    let mut f11 = |rig: &mut Rig| {
        let key = |pressed| crate::input::CollectedEvent::KeyboardKey { keycode: 87, pressed };
        seat.handle_events(vec![key(true), key(false)], &mut rig.state);
        rig.settle();
    };
    f11(&mut rig);
    let w = &rig.state.windows[&id];
    assert!(w.fullscreen && w.maximized);
    assert_eq!(
        w.geometry,
        Rect { x: 0, y: 0, width: 1280, height: 800 },
        "a full screen window covers the output: no empty band where its title bar was"
    );
    let p = w.client_pixels.as_ref().unwrap();
    assert_eq!((p.width, p.height), (1280, 800), "and the client draws all of it");
    // F11 again
    f11(&mut rig);
    assert!(!rig.state.windows[&id].fullscreen);
    assert_eq!((rig.state.pane.workspaces().len(), rig.state.pane.active_workspace()), desktops, "back on the desktop it came from");
    assert_eq!(rig.state.windows[&id].geometry, windows::maximized_rect(&rig.state, true));
    rig.assert_lights(id, "after full screen");
}

#[test]
fn the_last_x11_window_of_a_tab_group_keeps_its_lights() {
    if !in_probe("the_last_x11_window_of_a_tab_group_keeps_its_lights") {
        return;
    }
    let mut rig = Rig::new();
    let ids: Vec<_> = (0..3).map(|i| rig.xterm(&format!("BL9870 tab {i}"))).collect();
    rig.maximize(ids[0]);
    windows::tab_windows(&mut rig.state, ids[0], ids[1]);
    windows::tab_windows(&mut rig.state, ids[0], ids[2]);
    rig.settle();
    assert_eq!(rig.state.windows[&ids[0]].tabs.len(), 3);
    rig.assert_lights(ids[2], "three tabs");
    // the clients of two tabs quit, the shown one last
    for i in [1, 2] {
        let _ = rig.clients[i].0.kill();
        let gone = ids[i];
        rig.until("the tab's window is gone", move |r| !r.state.windows.contains_key(&gone));
        rig.settle();
    }
    let w = &rig.state.windows[&ids[0]];
    assert!(w.tabs.is_empty() && !w.minimized && w.chrome, "the window that is left stands on its own");
    rig.assert_lights(ids[0], "one window left of three tabs");
}

/// A Wayland client that draws itself at the size it is told, as an app does.
mod native {
    use std::{io::Write, os::fd::AsFd, sync::mpsc};
    use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
    use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    /// What the client was told: its size, full screen, maximized.
    pub type Told = (i32, i32, bool, bool);
    pub enum Ask {
        FullScreen(bool),
        Quit,
    }

    #[derive(Default)]
    struct App {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm: Option<xdg_wm_base::XdgWmBase>,
        next: Told,
        configures: Vec<Told>,
    }
    impl Dispatch<wl_registry::WlRegistry, ()> for App {
        fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
            if let wl_registry::Event::Global { name, interface, version } = e {
                match interface.as_str() {
                    "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                    "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                    "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
        fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_wm_base::Event::Ping { serial } = e {
                wm.pong(serial);
            }
        }
    }
    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for App {
        fn event(s: &mut Self, _: &xdg_toplevel::XdgToplevel, e: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_toplevel::Event::Configure { width, height, states } = e {
                let has = |v: xdg_toplevel::State| states.chunks_exact(4).any(|c| u32::from_ne_bytes(c.try_into().unwrap()) == v as u32);
                s.next = (width, height, has(xdg_toplevel::State::Fullscreen), has(xdg_toplevel::State::Maximized));
            }
        }
    }
    impl Dispatch<xdg_surface::XdgSurface, ()> for App {
        fn event(s: &mut Self, x: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_surface::Event::Configure { serial } = e {
                x.ack_configure(serial);
                let told = s.next;
                s.configures.push(told);
            }
        }
    }
    delegate_noop!(App: ignore wl_compositor::WlCompositor);
    delegate_noop!(App: ignore wl_shm::WlShm);
    delegate_noop!(App: ignore wl_shm_pool::WlShmPool);
    delegate_noop!(App: ignore wl_surface::WlSurface);
    delegate_noop!(App: ignore wl_buffer::WlBuffer);

    pub fn run(socket: std::os::unix::net::UnixStream, told: mpsc::Sender<Told>, asks: mpsc::Receiver<Ask>) {
        let conn = Connection::from_socket(socket).unwrap();
        let mut queue = conn.new_event_queue::<App>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = App::default();
        queue.roundtrip(&mut s).unwrap();
        let surface = s.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xdg = s.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_app_id("org.example.bl9870".into());
        surface.commit();
        let mut size = (640, 480);
        loop {
            match asks.try_recv() {
                Ok(Ask::FullScreen(true)) => top.set_fullscreen(None),
                Ok(Ask::FullScreen(false)) => top.unset_fullscreen(),
                Ok(Ask::Quit) | Err(mpsc::TryRecvError::Disconnected) => return,
                Err(mpsc::TryRecvError::Empty) => {}
            }
            if queue.roundtrip(&mut s).is_err() {
                return;
            }
            for c in std::mem::take(&mut s.configures) {
                if c.0 > 0 && c.1 > 0 {
                    size = (c.0, c.1);
                }
                let mut file = tempfile::tempfile().unwrap();
                let pixels = [40u8, 80, 200, 255].repeat((size.0 * size.1) as usize);
                file.write_all(&pixels).unwrap();
                let pool = s.shm.as_ref().unwrap().create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
                let buffer = pool.create_buffer(0, size.0, size.1, size.0 * 4, wl_shm::Format::Argb8888, &qh, ());
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, size.0, size.1);
                surface.commit();
                let _ = told.send(c);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// F11 on a maximized Wayland window, then the same asked by the client itself.
#[test]
fn a_maximized_wayland_client_is_told_about_full_screen_and_back() {
    use native::Ask;
    let output = OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() };
    let mut display = WaylandDisplay::new(&output).unwrap();
    let mut state = CompositorState::new(output);
    state.display_modes.reduced_motion = true;
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    display.insert_client_with(ours, false, false).unwrap();
    let (told_tx, told) = std::sync::mpsc::channel();
    let (ask, asks) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || native::run(theirs, told_tx, asks));
    // (what the client was told last, how often) once things are quiet
    let mut settle = |display: &mut WaylandDisplay, state: &mut CompositorState| {
        let (mut last, mut n) = (None, 0);
        for _ in 0..120 {
            display.dispatch_clients().unwrap();
            display.drain_pending_buffers(state);
            let toggles = std::mem::take(&mut state.pending_maximize_toggle);
            for id in toggles {
                display.toggle_maximize(state, id);
            }
            display.send_configures(state);
            while let Ok(c) = told.try_recv() {
                last = Some(c);
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        (last, n)
    };
    settle(&mut display, &mut state);
    let id = state.windows.values().find(|w| w.app_id == "org.example.bl9870").expect("the client is mapped").id;
    if !state.windows[&id].maximized {
        display.toggle_maximize(&mut state, id);
        settle(&mut display, &mut state);
    }
    let max = windows::maximized_rect(&state, state.windows[&id].chrome);
    let drawn = |state: &CompositorState| {
        let p = state.windows[&id].client_pixels.as_ref().unwrap();
        (p.width, p.height)
    };
    assert_eq!((state.windows[&id].geometry, drawn(&state)), (max, (max.width, max.height)), "maximized");
    let screen = Rect { x: 0, y: 0, width: 1280, height: 800 };

    for by_client in [false, true] {
        let who = if by_client { "the client asked" } else { "F11" };
        if by_client {
            ask.send(Ask::FullScreen(true)).unwrap();
        } else {
            windows::set_fullscreen(&mut state, id, true).unwrap();
        }
        let (last, n) = settle(&mut display, &mut state);
        assert!(state.windows[&id].fullscreen);
        assert_eq!((state.windows[&id].geometry, drawn(&state)), (screen, (1280, 800)), "{who}: full screen");
        assert!(matches!(last, Some((1280, 800, true, _))), "{who}: the client knows: {last:?}");
        assert!(n <= 2, "{who}: told once, not every frame: {n}");
        if by_client {
            ask.send(Ask::FullScreen(false)).unwrap();
        } else {
            windows::set_fullscreen(&mut state, id, false).unwrap();
        }
        let (last, n) = settle(&mut display, &mut state);
        assert!(!state.windows[&id].fullscreen);
        assert_eq!((state.windows[&id].geometry, drawn(&state)), (max, (max.width, max.height)), "{who}: back in the work area");
        assert_eq!(last, Some((max.width as i32, max.height as i32, false, true)), "{who}: the client knows it is back");
        assert!(n <= 3, "{who}: {n}");
    }
    ask.send(Ask::Quit).unwrap();
    drop(display); // a client waiting for an answer sees the connection close
    client.join().unwrap();
}
