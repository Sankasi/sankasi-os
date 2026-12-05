//! BL4127 (third reopening): the Overview takes the pointer off a Files window through the REAL event and commit path. The real sankasi-files binary
//! runs against the compositor's Wayland socket; the pointer hovers one of its rows (the row's checkbox and magnifier are painted and committed);
//! the Overview is opened (`shell::overview::open`, as Super+Tab does) and the compositor's own loop steps (pointer delivery, frame callbacks, client
//! commits) run; the buffer Files commits next must have no hover marks, and the Overview's frame must show the same window as it is without hover.
//! 900 x 508 at scale 2. Needs the sankasi-files binary built through the Cargo wrapper first.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, WindowId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use sankasi_compositor::shell;
use std::{path::PathBuf, process::{Child, Command, Stdio}, time::{Duration, Instant}};

struct App(Child);
impl Drop for App {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

fn pump(socket: &mut WaylandSocket, state: &mut CompositorState, ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        socket.poll_clients(state).unwrap();
        socket.answer_inspections(state);
        socket.deliver_pointer_events(state);
        // the main loop's own list of windows that get no frame callback (occluded, or declared static)
        let occluded = sankasi_compositor::occlusion::compute_callback_occluded(state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &occluded);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn window_pixels(state: &CompositorState, id: WindowId) -> Vec<u8> {
    state.windows[&id].client_pixels.as_ref().map(|c| c.pixels.clone()).unwrap_or_default()
}

fn diff(a: &[u8], b: &[u8]) -> usize {
    if a.len() != b.len() { return usize::MAX; }
    a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p[..3] != q[..3]).count()
}

struct Fixture { socket: WaylandSocket, state: CompositorState, id: WindowId, _app: App, _dir: tempfile::TempDir }

fn start() -> Fixture {
    start_at((1800, 1016), 2.0)
}

fn start_at(physical: (u32, u32), scale: f64) -> Fixture {
    let runtime = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    for n in ["alpha.txt", "bravo.txt", "charlie.png", "delta.pdf", "echo.md", "foxtrot.txt", "golf.txt", "hotel.rs"] {
        std::fs::write(home.path().join(n), n).unwrap();
    }
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig { physical_size: physical, scale, ..Default::default() };
    let mut state = CompositorState::new(output.clone());
    state.cursor_position = (850.0, 480.0);
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target"));
    let binary = target.join("debug/sankasi-files");
    let app = App(Command::new(&binary).arg(home.path())
        .env("WAYLAND_DISPLAY", socket.socket_path()).env("XDG_RUNTIME_DIR", runtime.path())
        .env("HOME", home.path()).env("XDG_CONFIG_HOME", home.path().join("config")).env("XDG_CACHE_HOME", home.path().join("cache"))
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("build sankasi-files through the required Cargo wrapper first"));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut id = None;
    while Instant::now() < deadline && id.is_none() {
        pump(&mut socket, &mut state, 50);
        id = state.windows.iter().find(|(_, w)| w.client_pixels.is_some()).map(|(i, _)| *i);
    }
    let id = id.expect("Files committed a window");
    pump(&mut socket, &mut state, 1500);
    Fixture { socket, state, id, _app: app, _dir: runtime }
}

/// Hover rows until Files commits a changed buffer (the row hover: checkbox, magnifier and highlight); returns the pointer position and the buffers.
fn hover_a_row(f: &mut Fixture, base: &[u8]) -> (f64, f64, Vec<u8>) {
    let g = f.state.windows[&f.id].geometry;
    for ly in (60..460).step_by(12) {
        let (x, y) = (g.x as f64 + 300.0, g.y as f64 + ly as f64);
        f.state.cursor_position = (x, y);
        f.socket.send_pointer_motion(x, y, Some(f.id), &f.state);
        pump(&mut f.socket, &mut f.state, 300);
        let now = window_pixels(&f.state, f.id);
        if diff(base, &now) > 150 { return (x, y, now); }
    }
    panic!("no row of the real Files window showed a hover");
}

#[test]
#[serial_test::serial]
fn bl4127_the_committed_files_buffer_after_the_overview_opens_has_no_row_hover() {
    let mut f = start();
    let base = window_pixels(&f.state, f.id);
    let (_x, _y, hovered) = hover_a_row(&mut f, &base);
    assert!(diff(&base, &hovered) > 150, "the hover is committed");
    shell::overview::open(&mut f.state);
    pump(&mut f.socket, &mut f.state, 1200);
    let after = window_pixels(&f.state, f.id);
    let marks = diff(&base, &after);
    eprintln!("BL4127 occluded after open: {:?}; server_composed {:?}", sankasi_compositor::occlusion::compute_callback_occluded(&f.state), f.state.server_composed);
    eprintln!("BL4127 pixels differing from the no-hover buffer: hovered {} after the Overview opened {}", diff(&base, &hovered), marks);
    assert!(marks < 40, "Files' next committed buffer still has the row hover: {marks} pixels differ from its no-hover frame");
}

/// The control: without the Overview the hover stays in the committed buffer (so the test above is measuring the leave, not a window that never held a hover).
#[test]
#[serial_test::serial]
fn bl4127_control_without_the_overview_the_row_hover_stays() {
    let mut f = start();
    let base = window_pixels(&f.state, f.id);
    let (_x, _y, _hovered) = hover_a_row(&mut f, &base);
    pump(&mut f.socket, &mut f.state, 1200);
    assert!(diff(&base, &window_pixels(&f.state, f.id)) > 150, "the hover persists while the pointer rests on the row");
}

/// The Overview's own frame (CPU composition and the GPU frame's overview snapshots): the Files thumbnail of a window the pointer rested on is the
/// same picture as the thumbnail of one it never touched, within 0.5 % of its pixels.
fn thumbnail(hover: bool, gpu: bool) -> (Vec<u8>, sankasi_compositor::state::Rect, u32) {
    let mut f = start();
    if hover {
        let base = window_pixels(&f.state, f.id);
        hover_a_row(&mut f, &base);
    } else {
        f.state.cursor_position = (850.0, 480.0);
    }
    shell::overview::open(&mut f.state);
    pump(&mut f.socket, &mut f.state, 1500);
    let layout = shell::overview::layout_now(&f.state).expect("the Overview is open");
    let rect = layout.thumbs.iter().find(|t| t.id == f.id).expect("the Files thumbnail").rect;
    let (w, _) = f.state.output.physical_size;
    let frame = if gpu {
        use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
        let gl = GlContext::new(None).expect("surfaceless Mesa EGL");
        let (pw, ph) = f.state.output.physical_size;
        let target = OffscreenTarget::new(&gl.gl, pw, ph).unwrap();
        let mut compositor = GpuCompositor::new(gl, Target::Offscreen(target), (pw, ph), true).unwrap();
        compositor.frame(&f.state, true, 0).unwrap();
        compositor.read_offscreen().unwrap()
    } else {
        shell::capture_screenshot(&f.state).unwrap()
    };
    (frame, rect, w)
}

fn thumb_diff(a: &[u8], b: &[u8], rect: sankasi_compositor::state::Rect, w: u32, s: u32) -> (usize, usize) {
    let (mut n, mut total) = (0, 0);
    for y in (rect.y * s as i32)..((rect.y + rect.height as i32) * s as i32) {
        for x in (rect.x * s as i32)..((rect.x + rect.width as i32) * s as i32) {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            total += 1;
            if a[i..i + 3].iter().zip(&b[i..i + 3]).any(|(p, q)| p.abs_diff(*q) > 6) { n += 1; }
        }
    }
    (n, total)
}

#[test]
#[serial_test::serial]
fn bl4127_the_cpu_overview_thumbnail_of_a_hovered_files_window_matches_an_untouched_one() {
    let (a, rect, w) = thumbnail(true, false);
    let (b, _, _) = thumbnail(false, false);
    let (n, total) = thumb_diff(&a, &b, rect, w, 2);
    eprintln!("BL4127 CPU thumbnail differing pixels {n} of {total}");
    assert!(n * 200 < total, "the hovered window's thumbnail differs from the untouched one in {n} of {total} pixels");
}

#[test]
#[serial_test::serial]
fn bl4127_the_gpu_overview_thumbnail_of_a_hovered_files_window_matches_an_untouched_one() {
    let (a, rect, w) = thumbnail(true, true);
    let (b, _, _) = thumbnail(false, true);
    let (n, total) = thumb_diff(&a, &b, rect, w, 2);
    eprintln!("BL4127 GPU thumbnail differing pixels {n} of {total}");
    assert!(n * 200 < total, "the hovered window's thumbnail differs from the untouched one in {n} of {total} pixels");
}

/// The explicit release alone is enough: with the queued focus-less motion dropped (as a routing that turns it into something else would), the seat
/// pointer still leaves the Files surface on the next delivery, and the committed buffer has no hover.
#[test]
#[serial_test::serial]
fn bl4127_the_explicit_release_alone_clears_the_hover_when_the_queued_motion_is_lost() {
    let mut f = start();
    let base = window_pixels(&f.state, f.id);
    hover_a_row(&mut f, &base);
    shell::overview::open(&mut f.state);
    assert!(f.state.overview_release_pointer, "opening the Overview asks for the pointer to be released");
    f.state.pending_pointer_events.clear();
    pump(&mut f.socket, &mut f.state, 1200);
    assert!(!f.state.overview_release_pointer, "the delivery took the request");
    let marks = diff(&base, &window_pixels(&f.state, f.id));
    assert!(marks < 40, "Files' committed buffer still has the row hover: {marks} pixels differ");
}

/// The the test machine tour's own output, 1920 x 1080 at scale 1: the same path, the same result.
#[test]
#[serial_test::serial]
fn bl4127_at_the_tours_1920_by_1080_scale_1_the_committed_buffer_has_no_row_hover_after_the_overview_opens() {
    let mut f = start_at((1920, 1080), 1.0);
    let base = window_pixels(&f.state, f.id);
    hover_a_row(&mut f, &base);
    shell::overview::open(&mut f.state);
    pump(&mut f.socket, &mut f.state, 1200);
    let marks = diff(&base, &window_pixels(&f.state, f.id));
    assert!(marks < 40, "Files' committed buffer still has the row hover: {marks} pixels differ");
}

/// The real GPU path's life of a window: the GPU composes every frame, the window idles, its CPU copy is released (the texture holds it; `state::window_pixels`
/// reads it back), THEN the pointer leaves and Files commits the cleaned frame while the Overview shows only snapshots. The Overview frame must show the
/// cleaned window, as an untouched window's does (within 0.5 % of the thumbnail's pixels).
fn gpu_released_thumbnail(hover: bool) -> (Vec<u8>, sankasi_compositor::state::Rect, u32, usize) {
    use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let mut f = start();
    let (pw, ph) = f.state.output.physical_size;
    let gl = GlContext::new(None).expect("surfaceless Mesa EGL");
    let target = OffscreenTarget::new(&gl.gl, pw, ph).unwrap();
    let mut gpu = GpuCompositor::new(gl, Target::Offscreen(target), (pw, ph), true).unwrap();
    let mut step = |f: &mut Fixture, gpu: &mut GpuCompositor, ms: u64| {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            pump(&mut f.socket, &mut f.state, 25);
            gpu.frame(&f.state, true, 0).unwrap();
        }
    };
    step(&mut f, &mut gpu, 400);
    if hover {
        let base = window_pixels(&f.state, f.id);
        hover_a_row(&mut f, &base);
    } else {
        f.state.cursor_position = (850.0, 480.0);
    }
    step(&mut f, &mut gpu, 400);
    let t0 = Instant::now();
    gpu.release_idle(&mut f.state, t0);
    let freed = gpu.release_idle(&mut f.state, t0 + Duration::from_secs(30));
    let released = f.state.windows[&f.id].client_released;
    eprintln!("BL4127 GPU release freed {freed} copies; the Files window released: {released}");
    shell::overview::open(&mut f.state);
    step(&mut f, &mut gpu, 1500);
    let layout = shell::overview::layout_now(&f.state).expect("the Overview is open");
    let rect = layout.thumbs.iter().find(|t| t.id == f.id).expect("the Files thumbnail").rect;
    gpu.frame(&f.state, true, 0).unwrap();
    (gpu.read_offscreen().unwrap(), rect, pw, freed)
}

#[test]
#[serial_test::serial]
fn bl4127_the_gpu_overview_thumbnail_after_the_cpu_copies_were_released_shows_the_cleaned_window() {
    let (a, rect, w, freed) = gpu_released_thumbnail(true);
    let (b, _, _, _) = gpu_released_thumbnail(false);
    assert!(freed > 0, "the GPU released the idle windows' CPU copies (the real path)");
    let (n, total) = thumb_diff(&a, &b, rect, w, 2);
    eprintln!("BL4127 released-GPU thumbnail differing pixels {n} of {total}");
    assert!(n * 200 < total, "the hovered window's thumbnail differs from the untouched one in {n} of {total} pixels");
}

/// BL4127 (the test machine evidence, 15:00 tour): about 0.9 s after the Overview opened, Files got the pointer back (wl_pointer.enter and motion at the cursor) and committed the row hover again, while
/// the Overview was still up. Several input paths queue a motion for "the window under the pointer" computed from the window list, not from the Overview (a device added mid-session, touch, the
/// absolute pointer). The seat must keep the pointer off client windows for as long as the Overview is open: Files' committed buffer has no hover 2 s after it opened, whatever such a motion arrives.
#[test]
#[serial_test::serial]
fn bl4127_files_stays_unhovered_for_2_s_after_the_overview_opens_even_when_a_motion_for_the_window_arrives() {
    let mut f = start();
    let base = window_pixels(&f.state, f.id);
    let (x, y, _) = hover_a_row(&mut f, &base);
    shell::overview::open(&mut f.state);
    pump(&mut f.socket, &mut f.state, 900);
    assert!(diff(&base, &window_pixels(&f.state, f.id)) < 40, "clean at 0.9 s");
    // what a mid-session device add (input BL339), a touch or an absolute pointer queues: a motion with the window under the cursor as its target
    f.state.pending_pointer_events.push(sankasi_compositor::state::PendingPointerEvent::Motion(x, y, Some(f.id)));
    pump(&mut f.socket, &mut f.state, 1100);
    let marks = diff(&base, &window_pixels(&f.state, f.id));
    assert!(marks < 40, "Files has the row hover back 2 s after the Overview opened: {marks} pixels differ from its no-hover frame");
}
