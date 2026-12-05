//! SC5/SC6: X11 apps are sharp at every output scale. At scale 2 on a 4K output Xwayland sees the output at scale 1 and its
//! physical size (so its X screen is 3840x2160 and a window draws in physical pixels), the compositor shows an X11 buffer
//! 1:1 (logical size = buffer / 2), and every OTHER Wayland client sees exactly the wl_output it always did.
//! BL480: on mixed-density outputs the shared X11 scale follows the densest output, including live secondary changes
//! and unplug. Real xterm buffers keep their logical size; one-pixel X11 stripes reach one physical pixel on HiDPI.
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

fn run(scale: f64, physical: (u32, u32), initial_scale: Option<f64>) {
    run_with_secondary(scale, physical, initial_scale, false);
}

fn run_with_secondary(scale: f64, physical: (u32, u32), initial_scale: Option<f64>, hidpi_secondary: bool) {
    if !std::path::Path::new("/usr/bin/Xwayland").exists() {
        eprintln!("Xwayland not installed; skipping");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-sc6hidpi-{}-{}", scale as u32, std::process::id()));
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
    let initial = OutputConfig { scale: initial_scale.unwrap_or(scale), ..out.clone() };
    let mut state = CompositorState::new(initial.clone());
    let mut sock = WaylandSocket::bind_with_output(&initial).unwrap();
    let logical = ((physical.0 as f64 / scale) as i32, (physical.1 as f64 / scale) as i32);
    // Xwayland has one coordinate scale for its whole X screen. Render at the
    // densest connected output so moving an X window there never upscales text.
    let s = if hidpi_secondary { 2 } else { scale as u32 };
    if hidpi_secondary {
        let secondary = OutputConfig {
            name: "HEADLESS-2".into(), physical_size: (3840, 2160), scale: 2.0,
            ..out.clone()
        };
        sock.add_output(&secondary, (logical.0, 0));
    }

    // a regular Wayland client: the same wl_output as ever (one global, the integer scale, the physical mode)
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
    assert_eq!(seen.outputs_advertised, if hidpi_secondary { 2 } else { 1 }, "a regular client sees one global per connected output");
    assert_eq!(seen.scale, Some(initial.scale as i32), "and its integer scale");
    assert_eq!(seen.mode, Some((physical.0 as i32, physical.1 as i32, true)), "and its physical mode");
    assert_eq!(seen.name.as_deref(), Some("sankasi-output-0").or(seen.name.as_deref()), "named");

    // Xwayland: its display, then an X11 client of our own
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
    // the X11 window manager comes up in the compositor's loop; an X client's connect is answered only after it
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(3) {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    if initial_scale.is_some() {
        // Exercise the same live Settings path as the running compositor, after
        // Xwayland has already bound wl_output with the original client scale.
        state.output = out.clone();
        sock.set_output(&out);
        seen.done = false;
        let t0 = Instant::now();
        while !seen.done {
            sock.poll_clients(&mut state).unwrap();
            if let Some(gd) = q.prepare_read() {
                let _ = gd.read();
            }
            q.dispatch_pending(&mut seen).unwrap();
            assert!(t0.elapsed() < Duration::from_secs(10), "no live wl_output update");
        }
        assert_eq!(seen.scale, Some(s as i32), "ordinary Wayland clients receive the new output scale");
        // Let the real X server consume its output events before connecting the
        // X11 client below; its root must still cover the full physical output.
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            sock.poll_clients(&mut state).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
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
        if hidpi_secondary {
            (logical.0 as u32 * s + 3840, (logical.1 as u32 * s).max(2160))
        } else { physical },
        "the X screen uses the shared Xwayland scale across the output layout"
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
    if !hidpi_secondary {
    // BL480: real X11 drawing with single physical-pixel stripes. Geometry alone
    // cannot detect an intermediate downscale/upscale that blurs terminal text.
    let gc = xconn.generate_id().unwrap();
    xconn.create_gc(gc, win, &CreateGCAux::new().foreground(screen.black_pixel)).unwrap();
    xconn.poly_fill_rectangle(win, gc, &[Rectangle { x: 0, y: 0, width: 400, height: 300 }]).unwrap();
    xconn.change_gc(gc, &ChangeGCAux::new().foreground(screen.white_pixel)).unwrap();
    let stripes: Vec<_> = (0..200).map(|x| Rectangle { x: x * 2 + 1, y: 0, width: 1, height: 300 }).collect();
    xconn.poly_fill_rectangle(win, gc, &stripes).unwrap();
    xconn.flush().unwrap();
    // Wait for the drawn buffer, not just the first map's blank buffer.
    let started = Instant::now();
    loop {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        let cb = state.windows[&id].client_pixels.as_ref().unwrap();
        let matches = (40..104).all(|x| {
            let offset = (100 * cb.width as usize + x) * 4;
            cb.pixels[offset..offset + 3] == [if x % 2 == 0 { 0 } else { 255 }; 3]
        });
        if matches { break; }
        assert!(started.elapsed() < Duration::from_secs(10), "X11 stripes never reached the compositor: first pixels {:?}", &cb.pixels[(100 * cb.width as usize + 40) * 4..(100 * cb.width as usize + 44) * 4]);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Let the actual map animation finish before measuring the output pixels.
    std::thread::sleep(Duration::from_millis(350));
    sock.poll_clients(&mut state).unwrap();
    sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    let frame = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
    let content = sankasi_compositor::ssd::client_rect(&state.windows[&id]);
    for x in 40..104usize {
        let px = content.x as usize * s as usize + x;
        let py = content.y as usize * s as usize + 100;
        let offset = (py * physical.0 as usize + px) * 4;
        assert_eq!(&frame[offset..offset + 3], &[if x % 2 == 0 { 0 } else { 255 }; 3],
            "X11 physical pixel {x} must survive composition at scale {scale} without blur");
    }
    xconn.free_gc(gc).unwrap();
    }
    // Paint alternating single X-pixel columns through the real X server. A
    // geometry-only check misses filtering that blurs a correctly sized buffer.
    if !hidpi_secondary {
        let gc = xconn.generate_id().unwrap();
        xconn.create_gc(gc, win, &CreateGCAux::new().foreground(screen.black_pixel)).unwrap();
        let stripes: Vec<Rectangle> = (0..64).map(|i| Rectangle {
            x: 40 + i * 2, y: 40, width: 1, height: 32,
        }).collect();
        xconn.poly_fill_rectangle(win, gc, &stripes).unwrap();
        xconn.flush().unwrap();
        let t0 = Instant::now();
        loop {
            // Xwayland throttles later damage on the previous frame callback.
            sock.send_frame_callbacks(None, &[]);
            sock.poll_clients(&mut state).unwrap();
            let cb = state.windows[&id].client_pixels.as_ref().unwrap();
            let black = ((40 * cb.width + 40) * 4) as usize;
            if cb.pixels[black..black + 3] == [0, 0, 0] { break; }
            assert!(t0.elapsed() < Duration::from_secs(10), "X11 stripes were not committed");
            std::thread::sleep(Duration::from_millis(10));
        }
        state.motion.active.clear();
        let frame = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
        let g = state.windows[&id].geometry;
        let x = g.x as u32 * s + 40;
        let y = g.y as u32 * s + 48;
        for column in 0..128 {
            let at = ((y * physical.0 + x + column) * 4) as usize;
            let expected = if column % 2 == 0 { 0 } else { 255 };
            assert_eq!(&frame[at..at + 3], &[expected; 3],
                "scale {scale}: X11 column {column} must reach exactly one physical pixel");
        }
    }
    // a real xterm (it reads Xft.dpi, which the compositor sets to 96 per scale step): at scale 2 its window is about as
    // large in LOGICAL pixels as at scale 1 (text at the right size, drawn in twice the pixels), not half as large
    assert_real_xterm(&mut sock, &mut state, &display, s, "BL480-initial");
    if hidpi_secondary {
        let mut secondary = OutputConfig {
            name: "HEADLESS-2".into(), physical_size: (3840, 2160), scale: 1.0,
            ..out.clone()
        };
        assert!(sock.set_secondary_output(&secondary));
        assert_existing_x11_native(&mut sock, &mut state, id, secondary.scale as u32);
        assert_x11_screen(&mut sock, &mut state, &display, (5760, 2160));
        assert_real_xterm(&mut sock, &mut state, &display, 1, "BL480-secondary-scale-1");
        secondary.scale = 2.0;
        assert!(sock.set_secondary_output(&secondary));
        assert_existing_x11_native(&mut sock, &mut state, id, secondary.scale as u32);
        assert_x11_screen(&mut sock, &mut state, &display, (7680, 2160));
        assert_real_xterm(&mut sock, &mut state, &display, 2, "BL480-secondary-scale-2");
        assert_eq!(sock.remove_output("HEADLESS-2"), Some(1));
        assert_existing_x11_native(&mut sock, &mut state, id, 1);
        assert_x11_screen(&mut sock, &mut state, &display, (1920, 1080));
        assert_real_xterm(&mut sock, &mut state, &display, 1, "BL480-secondary-removed");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn assert_x11_screen(sock: &mut WaylandSocket, state: &mut CompositorState, display: &str, expected: (u16, u16)) {
    let display = display.to_string();
    let ready = std::thread::spawn(move || {
        let (c, sn) = x11rb::rust_connection::RustConnection::connect(Some(&display)).unwrap();
        let started = Instant::now();
        loop {
            let geometry = c.get_geometry(c.setup().roots[sn].root).unwrap().reply().unwrap();
            let actual = (geometry.width, geometry.height);
            if actual == expected { return; }
            assert!(started.elapsed() < Duration::from_secs(10), "live X11 screen {actual:?}, expected {expected:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let started = Instant::now();
    while !ready.is_finished() {
        sock.send_frame_callbacks(None, &[]);
        sock.poll_clients(state).unwrap();
        assert!(started.elapsed() < Duration::from_secs(15), "live X11 screen update timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
    ready.join().unwrap();
}

fn assert_existing_x11_native(sock: &mut WaylandSocket, state: &mut CompositorState,
    id: sankasi_compositor::state::WindowId, scale: u32) {
    let t0 = Instant::now();
    loop {
        sock.send_frame_callbacks(None, &[]);
        sock.poll_clients(state).unwrap();
        let w = &state.windows[&id];
        let cb = w.client_pixels.as_ref().unwrap();
        if cb.scale == scale && (cb.width, cb.height) == (w.geometry.width * scale, w.geometry.height * scale) {
            return;
        }
        assert!(t0.elapsed() < Duration::from_secs(10),
            "existing X11 window must redraw 1:1 after live scale {scale}: buffer {}x{} @{}, geometry {:?}",
            cb.width, cb.height, cb.scale, w.geometry);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn assert_real_xterm(sock: &mut WaylandSocket, state: &mut CompositorState, display: &str, s: u32, title: &str) {
    assert!(std::path::Path::new("/usr/bin/xterm").exists(), "BL480 requires the real xterm binary");
    // Xft resources are written from a separate connection to avoid blocking
    // the compositor. Wait for that real X property before starting the client.
    let display_owned = display.to_string();
    let ready = std::thread::spawn(move || {
        let (c, sn) = x11rb::rust_connection::RustConnection::connect(Some(&display_owned)).unwrap();
        let atom = c.intern_atom(false, b"RESOURCE_MANAGER").unwrap().reply().unwrap().atom;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let value = c.get_property(false, c.setup().roots[sn].root, atom, AtomEnum::STRING, 0, 4096)
                .unwrap().reply().unwrap().value;
            if String::from_utf8_lossy(&value).contains(&format!("Xft.dpi:\t{}\n", 96 * s)) { return; }
            // Scale 1 intentionally keeps the server's untouched defaults.
            if s == 1 && value.is_empty() { return; }
            assert!(Instant::now() < deadline, "Xft.dpi did not reach scale {s}");
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let started = Instant::now();
    while !ready.is_finished() {
        sock.send_frame_callbacks(None, &[]);
        sock.poll_clients(state).unwrap();
        assert!(started.elapsed() < Duration::from_secs(15), "Xft resources were not published");
        std::thread::sleep(Duration::from_millis(5));
    }
    ready.join().unwrap();
    let mut xterm = std::process::Command::new("/usr/bin/xterm")
        .env("DISPLAY", display)
        .args(["-T", title, "-bg", "white", "-fg", "black", "-e", "sh", "-c",
            "printf 'BL480 native pixels: Hamburgefonts 0123456789\\nSecond line: MW il @#%%\\n'; sleep 60"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let t0 = Instant::now();
    let xid = loop {
        sock.send_frame_callbacks(None, &[]);
        sock.poll_clients(state).unwrap();
        if let Some(i) = state.windows.iter().find(|(i, w)| sankasi_compositor::xwayland::is_x11_window(**i) && w.title == title && w.client_pixels.as_ref().is_some_and(|cb| {
            cb.scale == s && (w.geometry.width, w.geometry.height) == (cb.width / s, cb.height / s)
        })).map(|(i, _)| *i) {
            break Some(i);
        }
        if t0.elapsed() > Duration::from_secs(25) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let text_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(id) = xid {
            // Inspect real glyphs while the client is alive. Geometry and a blank
            // terminal cannot detect filtering in the final composition path.
            if (state.output.scale - s as f64).abs() < f64::EPSILON {
                assert_xterm_text_pixels(sock, state, id, s, title);
            }
        }
    }));
    let _ = xterm.kill();
    let _ = xterm.wait();
    if let Err(failure) = text_result { std::panic::resume_unwind(failure); }
    let xid = xid.expect("xterm mapped");
    let xw = &state.windows[&xid];
    let cb = xw.client_pixels.as_ref().unwrap();
    assert_eq!(cb.scale, s, "{title}: native X11 buffer density");
    assert_eq!((xw.geometry.width, xw.geometry.height), (cb.width / s, cb.height / s), "xterm shows 1:1");
    eprintln!("BL480 real xterm {title}: scale {}, buffer {}x{}, logical {}x{}", cb.scale, cb.width, cb.height, xw.geometry.width, xw.geometry.height);
    assert!(xw.geometry.width >= 380 && xw.geometry.width <= 700, "xterm's logical width {} is a normal terminal's", xw.geometry.width);
}

/// Compare a real terminal's text-bearing interior, including antialiased glyph
/// edges, against the captured output at native density. Keep every RGB value:
/// an intermediate downscale/upscale must fail even when its geometry is right.
fn assert_xterm_text_pixels(sock: &mut WaylandSocket, state: &mut CompositorState,
    id: sankasi_compositor::state::WindowId, scale: u32, title: &str) {
    let started = Instant::now();
    loop {
        sock.send_frame_callbacks(None, &[]);
        sock.poll_clients(state).unwrap();
        let cb = state.windows[&id].client_pixels.as_ref().unwrap();
        let dark = (8 * scale..64 * scale).flat_map(|y| (8 * scale..240 * scale).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let at = ((y * cb.width + x) * 4) as usize;
                cb.pixels[at..at + 3].iter().all(|c| *c < 64)
            }).count();
        if dark > 100 * scale as usize { break; }
        assert!(started.elapsed() < Duration::from_secs(10), "{title}: text never reached the real xterm buffer ({dark} dark pixels)");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Sample settled chrome, with the real client foreground and its open
    // animation finished, just as the existing X11 stripe measurement does.
    std::thread::sleep(Duration::from_millis(350));
    sock.poll_clients(state).unwrap();
    let frame = sankasi_compositor::shell::capture_screenshot(state).unwrap();
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("bl480-xterm-text-{title}-scale-{scale}.png"));
    image::save_buffer(path, &frame, state.output.physical_size.0,
        state.output.physical_size.1, image::ColorType::Rgba8).unwrap();
    let window = &state.windows[&id];
    let cb = window.client_pixels.as_ref().unwrap();
    let client = sankasi_compositor::ssd::client_rect(window);
    let mut compared = 0;
    let mut white = 0;
    for y in 8 * scale..64 * scale {
        for x in 8 * scale..240 * scale {
            let src = ((y * cb.width + x) * 4) as usize;
            let px = client.x as u32 * scale + x;
            let py = client.y as u32 * scale + y;
            assert!(px < state.output.physical_size.0 && py < state.output.physical_size.1,
                "{title}: terminal text region must be visible");
            let dst = ((py * state.output.physical_size.0 + px) * 4) as usize;
            assert_eq!(&frame[dst..dst + 3], &cb.pixels[src..src + 3],
                "{title}: real glyph pixel {x},{y} changed during scale-{scale} composition");
            white += usize::from(cb.pixels[src..src + 3] == [255; 3]);
            compared += 1;
        }
    }
    assert!(white > 1000 * scale as usize, "{title}: visible white text background");
    eprintln!("BL480 {title}: {compared} real text-region RGB pixels preserved at scale {scale}");
}

#[test]
fn xwayland_is_sharp_at_scale_2_on_4k_and_other_clients_see_the_same_output() {
    run(2.0, (3840, 2160), None);
}

#[test]
fn xwayland_at_scale_1_is_unchanged() {
    run(1.0, (1920, 1080), None);
}

#[test]
fn bl480_live_scale_1_to_2_keeps_x11_in_physical_pixels() {
    require_bl480_clients();
    run(2.0, (3840, 2160), Some(1.0));
}

#[test]
fn bl480_live_scale_2_to_1_keeps_x11_in_physical_pixels() {
    require_bl480_clients();
    run(1.0, (1920, 1080), Some(2.0));
}

fn require_bl480_clients() {
    for binary in ["/usr/bin/Xwayland", "/usr/bin/xterm"] {
        assert!(std::path::Path::new(binary).exists(), "BL480 requires {binary}; install it before running the real-client regression");
    }
}

#[test]
fn bl480_a_hidpi_secondary_keeps_x11_buffers_at_native_density() {
    require_bl480_clients();
    run_with_secondary(1.0, (1920, 1080), None, true);
}
