//! BL280: Third-party app window chrome — Pod titlebar must be drawn for
//! windows that do not negotiate xdg-decoration (simulating Firefox ESR on
//! Wayland which may skip the decoration protocol entirely).
//!
//! Regression test for evidence/pc3/2026-11-24-firefox-d8495988.png where
//! Firefox showed its own GTK CSD titlebar instead of the compositor's Pod
//! chrome. The compositor defaults chrome=true for unknown apps, but this
//! test verifies the SSD paint path actually produces Pod bar pixels at the
//! expected titlebar region above the client buffer.
//!
//! The test creates a headless window with chrome=true (the default for
//! third-party apps without a manifest "chrome": false entry), draws the
//! SSD frame, and asserts that pixels in the titlebar band match the Pod
//! bar gradient rather than the desktop background or client CSD colours.

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const TOP_BAR_HEIGHT: u32 = 32;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL280-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Sample a single pixel from an RGBA buffer at (x, y).
fn sample_pixel(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let idx = ((y * w + x) * 4) as usize;
    if idx + 2 < pixels.len() {
        [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
    } else {
        [0, 0, 0]
    }
}

/// Check if two RGB colours are within tolerance (per-channel).
fn colour_close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (a[0] as i32 - b[0] as i32).abs() <= tol
        && (a[1] as i32 - b[1] as i32).abs() <= tol
        && (a[2] as i32 - b[2] as i32).abs() <= tol
}

/// BL280 F1: A window with chrome=true (third-party default) must have Pod
/// titlebar pixels drawn above the client content area. The titlebar band
/// must NOT be desktop background colour or uniform dark CSD colour.
#[test]
fn bl280_third_party_window_gets_pod_titlebar() {
    let mut state = headless_state();

    // Simulate a third-party app like Firefox: no manifest, chrome defaults to true.
    let wid = WindowId(280);
    windows::add_window(
        &mut state,
        wid,
        "Mozilla Firefox".into(),
        Rect {
            x: 0,
            y: TOP_BAR_HEIGHT as i32 + ssd::TITLEBAR_HEIGHT as i32,
            width: 1920,
            height: 1080 - TOP_BAR_HEIGHT - ssd::TITLEBAR_HEIGHT,
        },
        "org.mozilla.firefox".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    let ws = state.windows.get(&wid).unwrap();
    assert!(
        ws.chrome,
        "BL280: third-party window must have chrome=true by default"
    );
    assert!(ws.focused, "BL280: test window must be focused");

    // Get the SSD look and titlebar rect.
    let look = SsdLook::for_state(&state);
    let tb = ssd::titlebar_rect(ws);

    // The titlebar rect must be non-zero for a chrome window.
    assert!(
        tb.width > 0 && tb.height > 0,
        "BL280: titlebar rect must be non-zero for chrome window (got {:?})",
        tb
    );
    assert_eq!(
        tb.height,
        ssd::TITLEBAR_HEIGHT,
        "BL280: titlebar height must match TITLEBAR_HEIGHT constant"
    );

    // Draw the SSD into a buffer that covers the titlebar region.
    let margin = 10u32;
    let frame_w = tb.width + 2 * margin;
    let frame_h = tb.height + 2 * margin;
    let origin_x = tb.x - margin as i32;
    let origin_y = tb.y - margin as i32;
    let mut pixels = vec![0u8; (frame_w as usize) * (frame_h as usize) * 4];

    shell::draw_ssd_at(
        &mut pixels,
        frame_w,
        frame_h,
        ws,
        1, // scale
        (origin_x, origin_y),
        &look,
    );

    // Sample pixels across the titlebar band and verify they are NOT all
    // the same colour (which would indicate no chrome was drawn).
    let centre_x = frame_w / 2;
    let mut distinct_colours = std::collections::HashSet::new();
    for dy in 0..tb.height {
        let py = margin + dy;
        let px = sample_pixel(&pixels, frame_w, centre_x, py);
        distinct_colours.insert(px);
    }

    // The Pod titlebar has a gradient (bar_top → bar_bottom), so we expect
    // at least 2 distinct colours across the vertical span.
    assert!(
        distinct_colours.len() >= 2,
        "BL280: titlebar must have gradient (got {} distinct colours: {:?})",
        distinct_colours.len(),
        distinct_colours.iter().take(5).collect::<Vec<_>>()
    );

    // Verify the titlebar pixels are NOT the desktop background (#090B0F = RGB(9,11,15)).
    let desktop_bg: [u8; 3] = [9, 11, 15];
    let all_desktop = distinct_colours
        .iter()
        .all(|c| colour_close(*c, desktop_bg, 4));
    assert!(
        !all_desktop,
        "BL280: titlebar pixels must not all be desktop background colour"
    );

    // Verify the titlebar contains the expected bar_top colour from the theme.
    // For dark theme, bar_top should be a warm dark tone, not pure black or
    // the Firefox CSD dark blue-grey (~RGB 11-15, 13-18, 16-21).
    let top_pixel = sample_pixel(&pixels, frame_w, centre_x, margin);
    let firefox_csd: [u8; 3] = [13, 16, 20];
    assert!(
        !colour_close(top_pixel, firefox_csd, 6),
        "BL280: titlebar top pixel {:?} must not match Firefox CSD colour {:?}",
        top_pixel,
        firefox_csd
    );
}

/// BL280 F2: A maximized third-party window must still get Pod titlebar
/// (maximized windows lose border/shadow but keep the title bar).
#[test]
fn bl280_maximized_third_party_keeps_titlebar() {
    let mut state = headless_state();

    let wid = WindowId(281);
    windows::add_window(
        &mut state,
        wid,
        "Mozilla Firefox".into(),
        Rect {
            x: 0,
            y: TOP_BAR_HEIGHT as i32 + ssd::TITLEBAR_HEIGHT as i32,
            width: 1920,
            height: 1080 - TOP_BAR_HEIGHT - ssd::TITLEBAR_HEIGHT,
        },
        "org.mozilla.firefox".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    // Maximize the window.
    if let Some(ws) = state.windows.get_mut(&wid) {
        ws.maximized = true;
    }

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.chrome, "BL280: maximized window must retain chrome=true");
    assert!(ws.maximized, "BL280: window must be maximized");

    let look = SsdLook::for_state(&state);
    let tb = ssd::titlebar_rect(ws);

    // Maximized windows still have a titlebar (only border/shadow are removed).
    assert!(
        tb.height > 0,
        "BL280: maximized window must still have titlebar height > 0"
    );

    // Draw and verify titlebar pixels exist.
    let margin = 4u32;
    let frame_w = tb.width + 2 * margin;
    let frame_h = tb.height + 2 * margin;
    let origin_x = tb.x - margin as i32;
    let origin_y = tb.y - margin as i32;
    let mut pixels = vec![0u8; (frame_w as usize) * (frame_h as usize) * 4];

    shell::draw_ssd_at(
        &mut pixels,
        frame_w,
        frame_h,
        ws,
        1,
        (origin_x, origin_y),
        &look,
    );

    // Sample the titlebar centre and verify it's not transparent/black.
    let centre_x = frame_w / 2;
    let centre_y = margin + tb.height / 2;
    let mid_pixel = sample_pixel(&pixels, frame_w, centre_x, centre_y);

    // Must not be all-zero (transparent/uninitialized).
    assert!(
        mid_pixel != [0, 0, 0],
        "BL280: maximized titlebar centre pixel must not be black/transparent (got {:?})",
        mid_pixel
    );
}

/// BL280: frames_itself must return false for chrome=true windows,
/// ensuring SSD paint is invoked for third-party apps.
#[test]
fn bl280_frames_itself_false_for_chrome_window() {
    let mut state = headless_state();

    let wid = WindowId(282);
    windows::add_window(
        &mut state,
        wid,
        "Firefox".into(),
        Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "org.mozilla.firefox".into(),
    );

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.chrome, "BL280: default chrome must be true");
    assert!(
        !sankasi_compositor::ssd::frames_itself(ws),
        "BL280: frames_itself must be false when chrome=true (SSD paint must run)"
    );
}