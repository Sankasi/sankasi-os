//! BL864: drag and drop between two real toolkit apps through the real compositor, end to end.
//!
//! Both apps are `sankasi_toolkit::window::Window`s (what Files, Terminal and the rest are built on), each running its own event
//! loop on a thread and speaking Wayland to the compositor on its socket. The source starts a drag on a button press, exactly as
//! Files does (`start_drag(&["text/uri-list"], serial, payload)`); the test moves the pointer over the target and lets go. What
//! the target saw is read back: that the drag entered (and what it offered), that it moved, and the decoded paths it received on
//! the drop. Before BL864 the toolkit never accepted an offer and never delivered a drop, so nothing ever arrived.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static ENV: Mutex<()> = Mutex::new(());

#[derive(Default, Debug, Clone)]
struct Log {
    entered: Vec<(f64, f64, bool)>,
    moved: u32,
    left: u32,
    dropped: Vec<Vec<String>>,
    /// non-file drops: the type and the bytes
    dropped_bytes: Vec<(String, Vec<u8>)>,
    button_serials: u32,
}

struct App {
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A toolkit window on its own thread. With `drag` set, a left press starts a drag offering `mimes` with `payload`.
fn spawn_app(app_id: &'static str, drag: Option<(Vec<&'static str>, Vec<u8>)>) -> App {
    spawn_app_taking(app_id, drag, None)
}

/// `accept`: the data types the window takes in a drop (default: files).
fn spawn_app_taking(app_id: &'static str, drag: Option<(Vec<&'static str>, Vec<u8>)>, accept: Option<Vec<&'static str>>) -> App {
    let log = Arc::new(Mutex::new(Log::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let (l, s) = (log.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        let mut w = Window::new(WindowConfig { title: app_id.into(), width: 300, height: 200, app_id: app_id.into() }).expect("a window");
        let present = |w: &mut Window| {
            let (pw, ph) = w.physical_size();
            let px = vec![0x00203040u32; (pw * ph) as usize];
            w.present(&px);
        };
        if let Some(a) = &accept {
            w.set_drop_mimes(a);
        }
        present(&mut w);
        while !s.load(Ordering::SeqCst) && !w.is_closed() {
            for ev in w.wait_events_or_fds(&[], 20) {
                match ev {
                    WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => present(&mut w),
                    WindowEvent::PointerButton { button: 0x110, pressed: true } => {
                        l.lock().unwrap().button_serials += 1;
                        if let Some((mimes, payload)) = &drag {
                            let serial = w.last_button_serial();
                            w.start_drag(mimes, serial, payload);
                        }
                    }
                    WindowEvent::DragEnter { x, y, files } => l.lock().unwrap().entered.push((x, y, files)),
                    WindowEvent::DragMotion { .. } => l.lock().unwrap().moved += 1,
                    WindowEvent::DragLeave => l.lock().unwrap().left += 1,
                    WindowEvent::FileDrop { .. } => match w.dropped_mime().as_deref() {
                        Some("text/uri-list") => {
                            if let Some(p) = w.read_drop_paths() {
                                l.lock().unwrap().dropped.push(p);
                            }
                        }
                        Some(m) => {
                            let m = m.to_string();
                            if let Some(b) = w.read_drop_bytes(&m) {
                                l.lock().unwrap().dropped_bytes.push((m, b));
                            }
                        }
                        None => {}
                    },
                    _ => {}
                }
            }
        }
    });
    App { log, stop, thread: Some(thread) }
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("bl864-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
            ..Default::default()
        };
        let state = CompositorState::new(out.clone());
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        std::env::set_var("WAYLAND_DISPLAY", sock.socket_path().file_name().unwrap());
        Desk { sock, state, dir }
    }

    fn pump(&mut self, ms: u64, mut done: impl FnMut(&mut Desk) -> bool) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        false
    }

    fn window(&self, app_id: &str) -> Option<WindowId> {
        self.state.windows.values().find(|x| x.app_id == app_id).map(|x| x.id)
    }

    fn centre(&self, app_id: &str) -> (f64, f64) {
        let g = &self.state.windows[&self.window(app_id).unwrap()].geometry;
        (g.x as f64 + g.width as f64 / 2.0, g.y as f64 + g.height as f64 / 2.0)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Press on the source, then move over the target in steps and let go there.
fn drag_source_to_target(d: &mut Desk, from: &str, to: &str) {
    let (sx, sy) = d.centre(from);
    let sid = d.window(from);
    d.sock.send_pointer_button(0x110, true, sx, sy, sid, &mut d.state);
    // the source reacts to the press by starting the drag
    d.pump(600, |_| false);
    let (tx, ty) = d.centre(to);
    let tid = d.window(to);
    for k in 1..=6 {
        d.sock.send_pointer_motion(tx - 12.0 + 4.0 * k as f64, ty, tid, &d.state);
        d.pump(120, |_| false);
    }
    d.sock.send_pointer_button(0x110, false, tx, ty, tid, &mut d.state);
    d.pump(1200, |_| false);
}

fn open_both(d: &mut Desk, source: &App, target: &App) {
    let _ = (source, target);
    assert!(d.pump(15000, |d| d.window("t.source").is_some() && d.window("t.target").is_some()), "both apps opened");
    // let them present a first frame
    d.pump(800, |_| false);
}

#[test]
fn a_file_dragged_from_one_toolkit_app_is_received_decoded_by_another() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("files");
    let payload = b"file:///tmp/bl864%20drop/a%20b.txt\r\nfile:///tmp/bl864%20drop/c.txt\r\n".to_vec();
    let source = spawn_app("t.source", Some((vec!["text/uri-list"], payload)));
    let target = spawn_app("t.target", None);
    open_both(&mut d, &source, &target);
    drag_source_to_target(&mut d, "t.source", "t.target");
    let log = target.log.lock().unwrap().clone();
    assert!(source.log.lock().unwrap().button_serials >= 1, "the press reached the source: {log:?}");
    assert!(log.entered.iter().any(|e| e.2), "the drag entered the target and offered a file list: {log:?}");
    assert!(log.moved >= 1, "the target saw the drag move: {log:?}");
    assert_eq!(
        log.dropped,
        vec![vec!["/tmp/bl864 drop/a b.txt".to_string(), "/tmp/bl864 drop/c.txt".to_string()]],
        "the paths arrive decoded and in order, once: {log:?}"
    );
}

#[test]
fn a_drag_without_a_file_list_enters_but_is_not_a_file_drop() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("text");
    let source = spawn_app("t.source", Some((vec!["text/plain"], b"hello".to_vec())));
    let target = spawn_app("t.target", None);
    open_both(&mut d, &source, &target);
    drag_source_to_target(&mut d, "t.source", "t.target");
    let log = target.log.lock().unwrap().clone();
    assert!(log.entered.iter().all(|e| !e.2), "no file list was offered: {log:?}");
    assert!(log.dropped.is_empty(), "nothing is taken as files: {log:?}");
}

#[test]
fn a_drag_that_ends_over_the_source_itself_or_nowhere_delivers_no_drop() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("nowhere");
    let source = spawn_app("t.source", Some((vec!["text/uri-list"], b"file:///tmp/x\r\n".to_vec())));
    let target = spawn_app("t.target", None);
    open_both(&mut d, &source, &target);
    // press on the source, let go again over the source
    let (sx, sy) = d.centre("t.source");
    let sid = d.window("t.source");
    d.sock.send_pointer_button(0x110, true, sx, sy, sid, &mut d.state);
    d.pump(500, |_| false);
    d.sock.send_pointer_motion(sx + 10.0, sy, sid, &d.state);
    d.pump(100, |_| false);
    d.sock.send_pointer_button(0x110, false, sx + 10.0, sy, sid, &mut d.state);
    d.pump(600, |_| false);
    assert!(target.log.lock().unwrap().dropped.is_empty());
}


// ---------------------------------------------------------------------------------------------------------------------
// BL865: a drag the compositor itself starts (the screenshot thumbnail pulled off the screen)
// ---------------------------------------------------------------------------------------------------------------------

fn server_drag_over(d: &mut Desk, to: &str, out: sankasi_compositor::capture::DragOut) {
    let (tx, ty) = d.centre(to);
    let tid = d.window(to);
    // the pointer is over the target when the drag starts, as it is when the person pulls the thumbnail off the screen
    d.sock.send_pointer_motion(tx - 30.0, ty, tid, &d.state);
    d.pump(200, |_| false);
    d.sock.start_server_drag(out, (tx - 30.0, ty));
    for k in 1..=6 {
        d.sock.send_pointer_motion(tx - 30.0 + 8.0 * k as f64, ty, tid, &d.state);
        d.pump(120, |_| false);
    }
    d.sock.send_pointer_button(0x110, false, tx, ty, tid, &mut d.state);
    d.pump(1200, |_| false);
}

fn drag_out(png: Option<Vec<u8>>) -> sankasi_compositor::capture::DragOut {
    let path = std::path::PathBuf::from("/tmp/bl865 shots/Screenshot 1.png");
    sankasi_compositor::capture::DragOut {
        name: "Screenshot 1.png".into(),
        uri: sankasi_compositor::capture::file_uri(&path),
        path,
        png: png.map(Arc::new),
        preview: Arc::new(vec![200u8; 8 * 8 * 4]),
        pw: 8,
        ph: 8,
    }
}

#[test]
fn a_drag_the_compositor_starts_delivers_the_screenshot_as_a_file_to_an_app() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("server-file");
    let target = spawn_app("t.target", None);
    assert!(d.pump(15000, |d| d.window("t.target").is_some()), "the target opened");
    d.pump(800, |_| false);
    server_drag_over(&mut d, "t.target", drag_out(Some(vec![137, 80, 78, 71, 1, 2, 3])));
    let log = target.log.lock().unwrap().clone();
    assert!(log.entered.iter().any(|e| e.2), "the target saw a file drag enter: {log:?}");
    assert_eq!(log.dropped, vec![vec!["/tmp/bl865 shots/Screenshot 1.png".to_string()]], "the path arrives decoded: {log:?}");
    assert_eq!(d.sock.take_drag_result(), Some(true), "the drag ended as taken");
}

#[test]
fn an_app_that_takes_pictures_gets_the_png_bytes_of_the_dragged_screenshot() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("server-png");
    let target = spawn_app_taking("t.target", None, Some(vec!["image/png", "text/uri-list"]));
    assert!(d.pump(15000, |d| d.window("t.target").is_some()));
    d.pump(800, |_| false);
    let png = vec![137, 80, 78, 71, 13, 10, 26, 10, 9, 9, 9];
    server_drag_over(&mut d, "t.target", drag_out(Some(png.clone())));
    let log = target.log.lock().unwrap().clone();
    assert_eq!(log.dropped_bytes, vec![("image/png".to_string(), png)], "{log:?}");
    assert!(log.dropped.is_empty(), "taken as a picture, not as a file");
}

#[test]
fn a_recording_is_offered_as_a_file_only() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("server-video");
    let target = spawn_app_taking("t.target", None, Some(vec!["image/png"]));
    assert!(d.pump(15000, |d| d.window("t.target").is_some()));
    d.pump(800, |_| false);
    server_drag_over(&mut d, "t.target", drag_out(None));
    let log = target.log.lock().unwrap().clone();
    assert!(log.dropped_bytes.is_empty() && log.dropped.is_empty(), "no picture to take: {log:?}");
    assert_eq!(d.sock.take_drag_result(), Some(false), "nobody took it: the thumbnail stays");
}

#[test]
fn the_drag_image_follows_the_drag_and_says_copy_only_where_it_would_copy() {
    use sankasi_compositor::capture::DragAction;
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("view");
    let target = spawn_app("t.target", None);
    let source = spawn_app("t.source", Some((vec!["text/uri-list"], b"file:///tmp/a%20b.txt\r\nfile:///tmp/c.txt\r\n".to_vec())));
    assert!(d.pump(15000, |d| d.window("t.target").is_some() && d.window("t.source").is_some()));
    d.pump(800, |_| false);
    assert!(d.sock.drag_view().is_none(), "no drag, no image");
    // an app's drag: pressed on the source
    let (sx, sy) = d.centre("t.source");
    let sid = d.window("t.source");
    d.sock.send_pointer_button(0x110, true, sx, sy, sid, &mut d.state);
    d.pump(800, |_| false);
    let v = d.sock.drag_view().expect("the drag has an image");
    assert!(!v.server && v.count == 2 && v.label == "2 items", "named from what the source offers: {v:?}");
    assert_eq!(v.action, DragAction::None, "nothing takes it yet");
    // over the target, which takes files as a copy
    let (tx, ty) = d.centre("t.target");
    let tid = d.window("t.target");
    for k in 1..=4 {
        d.sock.send_pointer_motion(tx - 12.0 + 4.0 * k as f64, ty, tid, &d.state);
        d.pump(150, |_| false);
    }
    let v = d.sock.drag_view().expect("still dragging");
    assert_eq!(v.action, DragAction::Copy, "over a target that takes files: {v:?}");
    d.sock.send_pointer_button(0x110, false, tx, ty, tid, &mut d.state);
    d.pump(800, |_| false);
    assert!(d.sock.drag_view().is_none(), "dropped: the image is gone");
    let _ = target;
    let _ = source;
}
