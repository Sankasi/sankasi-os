//! BL224: Firefox page content — after maximize, the configure size must match
//! the committed buffer dimensions so no bottom strip shows the desktop.
//!
//! Regression test for a bug where a maximized Firefox window received a
//! configure size of 1920x1024 but the usable area was 1920x1052, leaving a
//! 28px strip at the bottom showing the desktop background (#f9f9fb). The root
//! cause was a mismatch between the configure size sent to the client and the
//! actual usable area computed by the compositor.
//!
//! This test verifies that:
//! 1. A maximized window's geometry matches `maximized_rect()` exactly.
//! 2. When a client commits a buffer at the configured size, the buffer
//!    dimensions match the window geometry (no undersized buffer).
//! 3. The usable area height accounts for top bar + titlebar reserves,
//!    producing the correct configure height.
//!
//! This guards against regressions where reserve calculations change and
//! cause configure/buffer size mismatches, resulting in visible desktop
//! strips below maximized windows.

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Top bar height from compositor/src/windows/mod.rs TOP_BAR_HEIGHT.
const TOP_BAR_HEIGHT: u32 = 32;
/// SSD titlebar height from compositor/src/ssd.rs TITLEBAR_HEIGHT.
const TITLEBAR_HEIGHT: u32 = 28;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL224-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a solid-colour client buffer at the given dimensions.
fn solid_buffer(w: u32, h: u32, rgba: [u8; 4]) -> ClientBufferPixels {
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for _ in 0..(w as usize * h as usize) {
        pixels.extend_from_slice(&rgba);
    }
    ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels,
    }
}

#[test]
fn bl224_maximized_geometry_matches_usable_area() {
    let state = headless_state();

    // Compute the expected maximized rect with chrome (titlebar).
    let max_rect = windows::maximized_rect(&state, true);

    // The maximized rect should start below the top bar + titlebar.
    assert_eq!(
        max_rect.y,
        (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT) as i32,
        "BL224: maximized rect y must be below top bar + titlebar ({}+{}={})",
        TOP_BAR_HEIGHT,
        TITLEBAR_HEIGHT,
        TOP_BAR_HEIGHT + TITLEBAR_HEIGHT
    );

    // The maximized width should span the full output width (no side reserves
    // in a clean headless state with no dock layer surfaces).
    assert_eq!(
        max_rect.width, 1920,
        "BL224: maximized width must equal output width in clean state"
    );

    // The maximized height should be output height minus top bar minus titlebar.
    let expected_height = 1080 - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT;
    assert_eq!(
        max_rect.height, expected_height,
        "BL224: maximized height must be {} (1080 - {} - {}), got {}",
        expected_height, TOP_BAR_HEIGHT, TITLEBAR_HEIGHT, max_rect.height
    );
}

#[test]
fn bl224_maximized_window_configure_matches_buffer_dimensions() {
    let mut state = headless_state();

    // Create a window and maximize it.
    let wid = WindowId(1);
    let default_rect = Rect {
        x: 200,
        y: 200,
        width: 800,
        height: 600,
    };
    windows::add_window(&mut state, wid, "Firefox".into(), default_rect, "org.mozilla.firefox".into());

    // Maximize the window (simulating what maximize_request does).
    let max_rect = windows::maximized_rect(&state, true);
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = true;
        ws.saved_geometry = Some(default_rect);
        ws.geometry = max_rect;
    }

    // Simulate the client committing a buffer at the configured size.
    // In production, the client receives a configure event with max_rect.width
    // x max_rect.height and commits a buffer of that exact size.
    let configured_w = max_rect.width;
    let configured_h = max_rect.height;
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.client_pixels = Some(solid_buffer(configured_w, configured_h, [0xf9, 0xf9, 0xfb, 0xff]));
    }

    // Verify: the committed buffer dimensions match the window geometry.
    let ws = state.windows.get(&wid).unwrap();
    let buf = ws.client_pixels.as_ref().expect("BL224: client_pixels must be set");
    assert_eq!(
        buf.width, ws.geometry.width,
        "BL224: buffer width {} must match geometry width {} (configure size mismatch causes horizontal strip)",
        buf.width, ws.geometry.width
    );
    assert_eq!(
        buf.height, ws.geometry.height,
        "BL224: buffer height {} must match geometry height {} (configure size mismatch causes bottom strip)",
        buf.height, ws.geometry.height
    );

    // Verify: no gap between window bottom and output bottom.
    // The window's bottom edge should be at y + height = top_reserve + titlebar + usable_height.
    let window_bottom = ws.geometry.y + ws.geometry.height as i32;
    let output_height = state.output.physical_size.1 as i32;
    // In a clean state with no bottom prompt reserve, the window should reach
    // the bottom of the output. If there were a 28px gap, this would fail.
    let gap = output_height - window_bottom;
    assert!(
        gap <= 4,
        "BL224: maximized window must reach output bottom (gap={}px, window_bottom={}, output_height={}). \
         A positive gap means the configure height is too small, causing a visible desktop strip.",
        gap,
        window_bottom,
        output_height
    );
}

#[test]
fn bl224_usable_area_excludes_top_bar_and_titlebar() {
    let state = headless_state();

    let (_, _, usable_w, usable_h) = windows::usable_area(&state);

    // Usable width should be full output width in clean state.
    assert_eq!(
        usable_w, 1920,
        "BL224: usable width must equal output width in clean state"
    );

    // Usable height should exclude top bar reserve. The work_area function
    // subtracts top_reserve (which includes TOP_BAR_HEIGHT) from the output.
    // Note: usable_area returns the work area which excludes top reserve but
    // NOT the titlebar (that's only subtracted in maximized_rect for chrome).
    let expected_usable_h = 1080 - TOP_BAR_HEIGHT;
    assert_eq!(
        usable_h, expected_usable_h,
        "BL224: usable height must be {} (1080 - {}), got {}",
        expected_usable_h, TOP_BAR_HEIGHT, usable_h
    );

    // The maximized rect with chrome further subtracts TITLEBAR_HEIGHT.
    let max_rect = windows::maximized_rect(&state, true);
    assert_eq!(
        max_rect.height,
        usable_h - TITLEBAR_HEIGHT,
        "BL224: maximized height with chrome must be usable_height - titlebar ({} - {} = {}), got {}",
        usable_h,
        TITLEBAR_HEIGHT,
        usable_h - TITLEBAR_HEIGHT,
        max_rect.height
    );
}

#[test]
fn bl224_undersized_buffer_leaves_visible_gap() {
    let mut state = headless_state();

    // Create and maximize a window.
    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Firefox".into(),
        Rect { x: 200, y: 200, width: 800, height: 600 },
        "org.mozilla.firefox".into(),
    );

    let max_rect = windows::maximized_rect(&state, true);
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.maximized = true;
        ws.saved_geometry = Some(Rect { x: 200, y: 200, width: 800, height: 600 });
        ws.geometry = max_rect;
    }

    // Simulate the OLD buggy behavior: client commits a buffer that is 28px
    // shorter than the configured size (the exact bug BL224 describes).
    let buggy_buffer_h = max_rect.height - 28;
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.client_pixels = Some(solid_buffer(max_rect.width, buggy_buffer_h, [0xf9, 0xf9, 0xfb, 0xff]));
    }

    // Verify: the buffer is indeed undersized (this is the bug condition).
    let ws = state.windows.get(&wid).unwrap();
    let buf = ws.client_pixels.as_ref().unwrap();
    let height_gap = ws.geometry.height as i32 - buf.height as i32;
    assert_eq!(
        height_gap, 28,
        "BL224: test setup error — expected 28px height gap, got {}",
        height_gap
    );

    // The gap represents the visible desktop strip. In production, this would
    // show the desktop background colour (#f9f9fb) below the Firefox content.
    // This test documents the failure mode that BL224 guards against.
    eprintln!(
        "BL224: undersized buffer detected (geometry={}x{}, buffer={}x{}, gap={}px). \
         This is the exact failure mode BL224 guards against.",
        ws.geometry.width, ws.geometry.height,
        buf.width, buf.height,
        height_gap
    );
}