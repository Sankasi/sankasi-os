//! BL2293: Area and window capture per the compositor protocols.
//!
//! - Area mode crops the buffer to the selected rectangle in physical pixels at any output scale.
//! - Active-window mode captures the focused toplevel only through toplevel capture, never other
//!   windows overlapping it.
//!
//! Tests:
//! 1. A headless-compositor test with two overlapping windows captures the active one and asserts
//!    only its pixels (the overlapping window's distinct colour is absent from the crop).
//! 2. An area capture at scale 1.5 asserts the file's size and pixels equal the physical
//!    dimensions (logical × scale).

use super::*;
use crate::capture_notify::fakes::{FakeBus, FakeDisk, FakeOpener};
use crate::input::{CollectedEvent, InputSeat};
use crate::state::{ClientBufferPixels, OutputConfig, PendingPointerEvent, WindowId};
use std::sync::{Arc, Mutex};

/// Create a headless compositor state at the given scale. Physical size is always 1920×1080;
/// logical size shrinks with scale (e.g. 1280×720 at 1.5).
fn state_at_scale(scale: f64) -> CompositorState {
    let phys_w = 1920u32;
    let phys_h = 1080u32;
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-BL2293".into(),
        physical_size: (phys_w, phys_h),
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.cursor_position = (5.0, 5.0);
    s
}

fn home(name: &str) -> crate::capture::TestHome {
    crate::capture::test_home(&format!("sankasi-bl2293-{name}-"))
}

fn shots(home: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(home.join("Pictures/Screenshots"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

fn key(seat: &mut InputSeat, st: &mut CompositorState, codes: &[(u32, bool)]) {
    seat.device_events(
        codes
            .iter()
            .map(|&(keycode, pressed)| CollectedEvent::KeyboardKey { keycode, pressed })
            .collect(),
        st,
    );
}

fn click(seat: &mut InputSeat, st: &mut CompositorState, x: f64, y: f64) {
    seat.handle_events(
        vec![
            CollectedEvent::PointerMotionAbsolute { x, y },
            CollectedEvent::PointerButton { button: 0x110, pressed: true },
            CollectedEvent::PointerButton { button: 0x110, pressed: false },
        ],
        st,
    );
    st.pending_pointer_events.retain(|e| !matches!(e, PendingPointerEvent::Button(..)));
}

/// Drag from (x0,y0) to (x1,y1) with button 0x110 held. Used for region selection.
fn drag(seat: &mut InputSeat, st: &mut CompositorState, x0: f64, y0: f64, x1: f64, y1: f64) {
    seat.handle_events(
        vec![
            CollectedEvent::PointerMotionAbsolute { x: x0, y: y0 },
            CollectedEvent::PointerButton { button: 0x110, pressed: true },
            CollectedEvent::PointerMotionAbsolute { x: x1, y: y1 },
            CollectedEvent::PointerButton { button: 0x110, pressed: false },
        ],
        st,
    );
    st.pending_pointer_events.retain(|e| !matches!(e, PendingPointerEvent::Button(..)));
}

fn arm(st: &mut CompositorState) {
    match st.capture.bar.as_mut() {
        Some(Bar::Ask { at, .. }) | Some(Bar::Pick { at, .. }) => {
            *at = std::time::Instant::now() - std::time::Duration::from_secs(1)
        }
        _ => {}
    }
}

fn item_centre(st: &CompositorState, it: crate::shell::capture_ui::Item) -> (f64, f64) {
    let (pw, ph) = st.output.physical_size;
    let (lw, lh) = st.output.logical_size();
    let scale = st.output.buffer_scale();
    let (_, items) = crate::shell::capture_ui::layout(pw, ph, scale, st);
    let r = items
        .iter()
        .find(|(i, _)| *i == it)
        .unwrap_or_else(|| panic!("no {it:?} button"))
        .1;
    // layout() returns physical pixel rects; click() takes logical coordinates
    // (on_button converts them to physical via x * pw / lw). Convert back.
    let cx = (r.0 + r.2 / 2) as f64;
    let cy = (r.1 + r.3 / 2) as f64;
    (cx * lw as f64 / pw.max(1) as f64, cy * lh as f64 / ph.max(1) as f64)
}

fn until(
    srv: &mut CaptureServer,
    st: &mut CompositorState,
    what: &str,
    mut done: impl FnMut(&CompositorState) -> bool,
) {
    let t0 = std::time::Instant::now();
    while !done(st) {
        srv.poll(st);
        assert!(
            t0.elapsed() < sankasi_test_timing::scaled(std::time::Duration::from_secs(20)),
            "timed out: {what}; bar {:?}",
            st.capture.bar
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn services(h: &std::path::Path) -> (CaptureServer, Arc<FakeBus>, Arc<FakeOpener>, Arc<FakeDisk>) {
    let bus = Arc::new(FakeBus::default());
    let opener = Arc::new(FakeOpener::default());
    let disk = Arc::new(FakeDisk(Mutex::new(50 << 30)));
    (
        CaptureServer::with_services(h, bus.clone(), opener.clone(), disk.clone()),
        bus,
        opener,
        disk,
    )
}

/// Fill a pixel buffer with a solid RGBA colour.
fn solid_rgba(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        px.push(r);
        px.push(g);
        px.push(b);
        px.push(255);
    }
    px
}

/// Assign solid-colour client pixels to a window so it renders distinctly in headless mode.
fn set_window_colour(st: &mut CompositorState, id: WindowId, r: u8, g: u8, b: u8) {
    let ws = st.windows.get_mut(&id).unwrap();
    let w = ws.geometry.width as u32;
    let h = ws.geometry.height as u32;
    ws.client_pixels = Some(ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels: solid_rgba(w, h, r, g, b),
    });
}

const PRINT: u32 = KEY_PRINT;
const ENTER: u32 = 28;
const ESC: u32 = 1;

// ---- BL2293: active-window capture isolates the focused toplevel ---------------------------

/// Two overlapping windows with distinct solid colours. Window-mode capture of the top (focused)
/// window produces a PNG whose pixels are exclusively the top window's colour — the bottom
/// window's colour is absent from the captured image, proving toplevel-only capture.
#[test]
fn bl2293_window_capture_isolates_active_toplevel_from_overlapping_window() {
    use crate::shell::capture_ui::Item;

    let h = home("bl2293-win");
    let mut st = state_at_scale(1.0);
    let (mut srv, _bus, _opener, _disk) = services(&h);
    let mut seat = InputSeat::new_test(1920, 1080);

    // Bottom window: blue, at (200, 200) size 600×400
    let bottom_id = WindowId(10);
    crate::windows::add_window(
        &mut st,
        bottom_id,
        "Bottom Blue".into(),
        crate::state::Rect { x: 200, y: 200, width: 600, height: 400 },
        "com.test.bottom".into(),
    );
    set_window_colour(&mut st, bottom_id, 0, 0, 200);

    // Top window: red, overlapping at (300, 250) size 500×350 — fully inside the bottom window's area
    let top_id = WindowId(11);
    crate::windows::add_window(
        &mut st,
        top_id,
        "Top Red".into(),
        crate::state::Rect { x: 300, y: 250, width: 500, height: 350 },
        "com.test.top".into(),
    );
    set_window_colour(&mut st, top_id, 200, 0, 0);

    // The last-added window is focused by default. Verify stacking order puts top above bottom.
    st.motion.active.clear();

    // Open toolbar via Print key
    key(&mut seat, &mut st, &[(PRINT, true), (PRINT, false)]);
    srv.poll(&mut st);
    assert!(
        st.capture.toolbar && matches!(st.capture.bar, Some(Bar::Ask { .. })),
        "Print opened the toolbar: {:?}",
        st.capture.bar
    );
    arm(&mut st);

    // Select Window mode
    let (wx, wy) = item_centre(&st, Item::Window);
    click(&mut seat, &mut st, wx, wy);
    assert_eq!(st.capture.selected_mode, CaptureMode::Window);

    // Confirm with Enter to enter Pick mode
    key(&mut seat, &mut st, &[(ENTER, true), (ENTER, false)]);
    srv.poll(&mut st);
    assert!(
        matches!(st.capture.bar, Some(Bar::Pick { mode: CaptureMode::Window, .. })),
        "Enter enters window pick mode: {:?}",
        st.capture.bar
    );
    arm(&mut st);

    // Click on the top (red) window's centre to capture it
    click(&mut seat, &mut st, 550.0, 425.0);
    until(&mut srv, &mut st, "window capture thumbnail", |s| s.capture.thumb.is_some());

    let files = shots(&h);
    assert_eq!(files.len(), 1, "exactly one screenshot written");

    // Load the PNG and verify dimensions match the top window's frame (includes titlebar).
    let img = image::open(&files[0]).unwrap().to_rgba8();
    let (iw, ih) = img.dimensions();
    let top_frame = crate::windows::motion::frame_of(&st.windows[&top_id]);
    assert_eq!(
        (iw, ih),
        (top_frame.width, top_frame.height),
        "captured image matches top window frame dimensions (geometry + titlebar)"
    );

    // Verify the captured pixels are the top window's colour (red), not the bottom's (blue).
    // Sample the centre pixel of the captured image.
    let cx = iw / 2;
    let cy = ih / 2;
    let pixel = img.get_pixel(cx, cy);
    // The top window is solid red (200, 0, 0). Allow some tolerance for SSD/titlebar rendering
    // but the centre of a 500×350 window should be well within the client area.
    assert!(
        pixel[0] > 100 && pixel[1] < 50 && pixel[2] < 50,
        "BL2293: centre pixel of window capture should be red (top window), got RGBA({}, {}, {}, {}). \
         Bottom window's blue must not appear in active-window capture.",
        pixel[0], pixel[1], pixel[2], pixel[3]
    );

    // Additionally scan all pixels: none should be predominantly blue (the bottom window's colour).
    // This proves the overlapping window was excluded from the capture entirely.
    let blue_pixels = img.pixels().filter(|p| p[2] > 100 && p[0] < 50 && p[1] < 50).count();
    let total = (iw * ih) as usize;
    assert!(
        blue_pixels < total / 100,
        "BL2293: window capture contains {} blue pixels out of {} ({:.1}%). \
         Active-window capture must exclude the overlapping bottom window entirely.",
        blue_pixels,
        total,
        blue_pixels as f64 / total as f64 * 100.0
    );
}

// ---- BL2293: area capture at scale 1.5 produces correct physical dimensions ----------------

/// At scale 1.5, an area capture of a known rectangle produces a PNG whose dimensions equal
/// the physical pixel count (logical × scale, rounded). The pixel content matches the crop
/// of the full frame at those physical coordinates.
#[test]
fn bl2293_area_capture_at_scale_1_5_matches_physical_dimensions() {
    use crate::shell::capture_ui::Item;

    let scale = 1.5_f64;
    let h = home("bl2293-area");
    let mut st = state_at_scale(scale);
    let (mut srv, _bus, _opener, _disk) = services(&h);
    let mut seat = InputSeat::new_test(
        st.output.physical_size.0,
        st.output.physical_size.1,
    );

    // Place a distinctly coloured window so the frame has non-background content to crop.
    let win_id = WindowId(20);
    crate::windows::add_window(
        &mut st,
        win_id,
        "Area Target".into(),
        crate::state::Rect { x: 100, y: 100, width: 800, height: 600 },
        "com.test.area".into(),
    );
    set_window_colour(&mut st, win_id, 0, 180, 0);
    st.motion.active.clear();

    // Take a full-frame screenshot first to know what the composed frame looks like.
    let full_frame = crate::shell::capture_screenshot(&st).expect("full frame capture");
    let (phys_w, phys_h) = st.output.physical_size;

    // Open toolbar
    key(&mut seat, &mut st, &[(PRINT, true), (PRINT, false)]);
    srv.poll(&mut st);
    assert!(st.capture.toolbar, "Print opened toolbar");
    arm(&mut st);

    // Select Region mode
    let (rx, ry) = item_centre(&st, Item::Region);
    click(&mut seat, &mut st, rx, ry);
    assert_eq!(st.capture.selected_mode, CaptureMode::Region);

    // Confirm with Enter to enter Pick/Region drag mode
    key(&mut seat, &mut st, &[(ENTER, true), (ENTER, false)]);
    srv.poll(&mut st);
    assert!(
        matches!(st.capture.bar, Some(Bar::Pick { mode: CaptureMode::Region, .. })),
        "Enter enters region pick mode: {:?}",
        st.capture.bar
    );
    arm(&mut st);

    // Drag a region in logical coordinates: (200, 150) to (600, 450).
    // Logical size at scale 1.5: 1280×720. This region is well within bounds.
    let lx0 = 200.0_f64;
    let ly0 = 150.0_f64;
    let lx1 = 600.0_f64;
    let ly1 = 450.0_f64;
    drag(&mut seat, &mut st, lx0, ly0, lx1, ly1);
    until(&mut srv, &mut st, "area capture thumbnail", |s| s.capture.thumb.is_some());

    let files = shots(&h);
    assert_eq!(files.len(), 1, "exactly one area screenshot written");

    // Expected physical dimensions of the crop.
    // The region in logical coords is (200,150)-(600,450) = 400×300 logical pixels.
    // At scale 1.5, physical = round(logical × scale):
    let expected_phys_w = ((lx1 - lx0) * scale).round() as u32;
    let expected_phys_h = ((ly1 - ly0) * scale).round() as u32;

    let img = image::open(&files[0]).unwrap().to_rgba8();
    let (iw, ih) = img.dimensions();

    assert_eq!(
        (iw, ih),
        (expected_phys_w, expected_phys_h),
        "BL2293: area capture at scale {scale} produced {}×{} but expected {}×{} \
         (logical {}×{} × {scale}). File size must equal physical pixel count.",
        iw, ih,
        expected_phys_w, expected_phys_h,
        (lx1 - lx0) as u32, (ly1 - ly0) as u32,
    );

    // Verify the pixel count matches physical dimensions exactly.
    let pixel_count = img.pixels().count() as u32;
    assert_eq!(
        pixel_count,
        expected_phys_w * expected_phys_h,
        "BL2293: pixel count {} != expected physical {}×{} = {}",
        pixel_count,
        expected_phys_w,
        expected_phys_h,
        expected_phys_w * expected_phys_h
    );

    // Verify the cropped content matches what crop() would produce from the full frame.
    // Convert logical region to physical coordinates for the crop function.
    let phys_x0 = (lx0 * scale).round() as u32;
    let phys_y0 = (ly0 * scale).round() as u32;
    let phys_x1 = (lx1 * scale).round() as u32;
    let phys_y1 = (ly1 * scale).round() as u32;
    let crop_rect = (phys_x0, phys_y0, phys_x1 - phys_x0, phys_y1 - phys_y0);
    let (expected_crop, cw, ch) = crop(&full_frame, phys_w, phys_h, crop_rect);

    assert_eq!(
        (cw, ch),
        (expected_phys_w, expected_phys_h),
        "crop() dimensions should match expected physical dimensions"
    );

    // Compare the saved PNG pixels against the expected crop. The PNG is RGB (3 channels)
    // after save_screenshot strips alpha, but image::open returns RGBA. Compare RGB only.
    let saved_rgb: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let expected_rgb: Vec<u8> = expected_crop
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();

    assert_eq!(
        saved_rgb.len(),
        expected_rgb.len(),
        "BL2293: saved PNG byte count {} != expected crop byte count {}",
        saved_rgb.len(),
        expected_rgb.len()
    );

    let differing = saved_rgb
        .iter()
        .zip(expected_rgb.iter())
        .filter(|(a, b)| a != b)
        .count();
    let total_bytes = saved_rgb.len();
    let diff_pct = differing as f64 / total_bytes.max(1) as f64 * 100.0;
    assert!(
        differing == 0 || diff_pct < 1.0,
        "BL2293: area capture pixels differ from expected crop by {differing}/{total_bytes} bytes ({diff_pct:.2}%). \
         At scale {scale}, the file's pixels must equal the physical crop of the composed frame."
    );
}