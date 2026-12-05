//! BL480: XWayland apps sharp at scale 2 — per-output scale handling for X11
//! windows (rootless, xwayland -hidpi or client-side scaling), no blurry xterm
//! at 200%; headless test.
//!
//! At scale 2 on a 4K output Xwayland sees the output at scale 1 and its
//! physical size (so its X screen is 3840x2160 and a window draws in physical
//! pixels), the compositor shows an X11 buffer 1:1 (logical size = buffer / 2),
//! and every OTHER Wayland client sees exactly the wl_output it always did.

#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::{xwayland_display_file, WaylandSocket};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::*;

static ENV: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct Seen {
    outputs_advertised: usize,
    scale: Option<i32>,
    mode: Option<(i32, i32, bool)>,
    name: Option<String>,
    done: bool,
    out: Option<wl_output::WlOutput>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Seen {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            if interface == "wl_output" {
                s.outputs_advertised += 1;
                if s.out.is_none() {
                    s.out = Some(r.bind(name, 4, qh, ()));
                }
            }
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Seen {
    fn event(s: &mut Self, _: &wl_output::WlOutput, e: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_output::Event::Scale { factor } => s.scale = Some(factor),
            wl_output::Event::Mode { flags, width, height, .. } => {
                let cur = matches!(flags, wayland_client::WEnum::Value(f) if f.contains(wl_output::Mode::Current));
                if cur || s.mode.is_none() {
                    s.mode = Some((width, height, cur));
                }
            }
            wl_output::Event::Name { name } => s.name = Some(name),
            wl_output::Event::Done => s.done = true,
            _ => {}
        }
    }
}

fn run(scale: f64, physical: (u32, u32)) {
    if !std::path::Path::new("/usr/bin/Xwayland").exists() {
        eprintln!("Xwayland not installed; skipping");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-bl480-{}-{}", scale as u32, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _g = ENV.lock().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: physical,
        scale,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let logical = ((physical.0 as f64 / scale) as i32, (physical.1 as f64 / scale) as i32);
    let s = scale as u32;

    // A regular Wayland client: the same wl_output as ever (one global, the integer scale, the physical mode).
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(ours, false, false).unwrap();
    let conn = Connection::from_socket(theirs).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut seen = Seen::default();
    let t0 = Instant::now();
    while !seen.done {
        conn.flush().unwrap();
        sock.poll_clients(&mut state).unwrap();
        if let Some(gd) = q.prepare_read() {
            let _ = gd.read();
        }
        q.dispatch_pending(&mut seen).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(10), "no wl_output events");
    }
    assert_eq!(seen.outputs_advertised, 1, "a regular client sees exactly one wl_output global");
    assert_eq!(seen.scale, Some(s as i32), "and its integer scale");
    assert_eq!(seen.mode, Some((physical.0 as i32, physical.1 as i32, true)), "and its physical mode");
    assert_eq!(seen.name.as_deref(), Some("sankasi-output-0").or(seen.name.as_deref()), "named");

    // Xwayland: its display, then an X11 client of our own.
    let file = xwayland_display_file(&dir);
    let t0 = Instant::now();
    let display = loop {
        sock.poll_clients(&mut state).unwrap();
        if let Some(l) = std::fs::read_to_string(&file).ok().and_then(|s| s.lines().next().map(String::from)).filter(|l| !l.is_empty()) {
            break l;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "no Xwayland display file");
        std::thread::sleep(Duration::from_millis(20));
    };
    // The X11 window manager comes up in the compositor's loop; an X client's connect is answered only after it.
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(3) {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let disp = display.clone();
    let connector = std::thread::spawn(move || x11rb::rust_connection::RustConnection::connect(Some(&disp)).map(|(c, n)| (c, n)));
    let t0 = Instant::now();
    while !connector.is_finished() && t0.elapsed() < Duration::from_secs(20) {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (xconn, sn) = connector.join().unwrap().expect("X11 connect");
    let screen = xconn.setup().roots[sn].clone();
    assert_eq!(
        (screen.width_in_pixels as u32, screen.height_in_pixels as u32),
        physical,
        "the X screen is the physical output size (X11 draws in physical pixels)"
    );
    let win = xconn.generate_id().unwrap();
    xconn
        .create_window(screen.root_depth, win, screen.root, 50, 60, 400, 300, 0, WindowClass::INPUT_OUTPUT, screen.root_visual, &CreateWindowAux::new().background_pixel(screen.white_pixel))
        .unwrap();
    xconn.map_window(win).unwrap();
    xconn.flush().unwrap();
    let is_x11 = |id: &sankasi_compositor::state::WindowId| sankasi_compositor::xwayland::is_x11_window(*id);
    let t0 = Instant::now();
    let id = loop {
        sock.poll_clients(&mut state).unwrap();
        if let Some(id) = state.windows.iter().find(|(id, w)| is_x11(id) && w.client_pixels.is_some()).map(|(id, _)| *id) {
            break id;
        }
        assert!(t0.elapsed() < Duration::from_secs(25), "the X11 window did not map");
        std::thread::sleep(Duration::from_millis(15));
    };
    let w = &state.windows[&id];
    let cb = w.client_pixels.as_ref().unwrap();
    assert_eq!((cb.width, cb.height), (400, 300), "the X client drew its 400x300 X pixels");
    assert_eq!(cb.scale, s, "the compositor treats the X buffer at the output scale");
    assert_eq!(
        (w.geometry.width, w.geometry.height),
        (400 / s, 300 / s),
        "1:1: the window is its buffer divided by the scale in logical pixels ({logical:?} desktop)"
    );
    // A real xterm (it reads Xft.dpi, which the compositor sets to 96 per scale step): at scale 2 its window is about as
    // large in LOGICAL pixels as at scale 1 (text at the right size, drawn in twice the pixels), not half as large.
    if std::path::Path::new("/usr/bin/xterm").exists() {
        let mut xterm = std::process::Command::new("/usr/bin/xterm")
            .env("DISPLAY", &display)
            .args(["-e", "sleep", "60"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let t0 = Instant::now();
        let xid = loop {
            sock.poll_clients(&mut state).unwrap();
            if let Some(i) = state.windows.iter().find(|(i, w)| is_x11(i) && **i != id && w.client_pixels.is_some()).map(|(i, _)| *i) {
                break Some(i);
            }
            if t0.elapsed() > Duration::from_secs(25) {
                break None;
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        let _ = xterm.kill();
        let _ = xterm.wait();
        let xid = xid.expect("xterm mapped");
        let xw = &state.windows[&xid];
        let cb = xw.client_pixels.as_ref().unwrap();
        assert_eq!(cb.scale, s);
        assert_eq!((xw.geometry.width, xw.geometry.height), (cb.width / s, cb.height / s), "xterm shows 1:1");
        assert!(xw.geometry.width >= 380 && xw.geometry.width <= 700, "xterm's logical width {} is a normal terminal's", xw.geometry.width);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL480 primary assertion: XWayland apps are sharp at scale 2 on 4K, and
/// other Wayland clients see the same wl_output unchanged.
#[test]
fn bl480_xwayland_sharp_at_scale_2_on_4k() {
    run(2.0, (3840, 2160));
}

/// Regression guard: scale 1 behaviour must remain unchanged.
#[test]
fn bl480_xwayland_at_scale_1_unchanged() {
    run(1.0, (1920, 1080));
}