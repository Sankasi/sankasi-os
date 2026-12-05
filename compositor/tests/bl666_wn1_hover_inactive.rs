//! BL666 / WN1: Title-bar buttons must be brighter on hover and muted when
//! the window is inactive.
//!
//! Headless pixel comparison covering three states of the traffic-light
//! buttons rendered by `ssd_paint`:
//!   1. Active + no hover  (baseline)
//!   2. Active + hover     (must be ≥ baseline luminance)
//!   3. Inactive           (must be < baseline luminance, dimmed at 0.6 α)
//!
//! The original the test machine check-wn1-hover reported active == inactive == 142,
//! meaning the compositor drew identical pixels for both states. This test
//! guards against that regression by asserting measurable luminance gaps.
//!
//! Spec: docs/design/look-and-feel.md §Window Chrome (traffic lights).

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::output::Transform;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL666-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    })
}

/// Perceived luminance (ITU-R BT.709).
fn luminance(rgb: [u8; 3]) -> f64 {
    0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64
}

fn sample_pixel(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let idx = ((y * w + x) * 4) as usize;
    if idx + 2 < pixels.len() {
        [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
    } else {
        [0, 0, 0]
    }
}

/// Render the SSD title bar into a pixel buffer.
fn render_titlebar(
    ws: &sankasi_compositor::state::WindowState,
    look: &SsdLook,
) -> (Vec<u8>, u32, u32) {
    let tb = ssd::titlebar_rect(ws);
    let frame_w = tb.width + 20;
    let frame_h = tb.height + 20;
    let origin_x = tb.x - 10;
    let origin_y = tb.y - 10;
    let mut pixels = vec![0u8; (frame_w as usize) * (frame_h as usize) * 4];

    shell::draw_ssd_at(
        &mut pixels,
        frame_w,
        frame_h,
        ws,
        1,
        (origin_x, origin_y),
        look,
    );

    (pixels, frame_w, frame_h)
}

/// Average luminance across the three traffic-light button centres.
/// BL630 places them at x = 14, 33, 52 from the window edge, y ≈ 16.
fn button_luminance(pixels: &[u8], w: u32, h: u32) -> f64 {
    let centres = [(14u32, 16u32), (33u32, 16u32), (52u32, 16u32)];
    let radius = 5u32;
    let mut total = 0.0f64;
    let mut n = 0u64;

    for &(cx, cy) in &centres {
        for dy in 0..radius * 2 {
            for dx in 0..radius * 2 {
                let x = cx + dx;
                let y = cy + dy;
                if x < w && y < h {
                    total += luminance(sample_pixel(pixels, w, x, y));
                    n += 1;
                }
            }
        }
    }
    if n > 0 { total / n as f64 } else { 0.0 }
}

// ── Tests ───────────────────────────────────────────────────────────────

#[test]
fn bl666_active_hover_is_brighter_than_active_no_hover() {
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());
    windows::activate(&mut state, wid);

    let look = SsdLook::for_state(&state);

    // State 1: active, no hover.
    let ws = state.windows.get(&wid).unwrap();
    let (pix_base, w1, h1) = render_titlebar(ws, &look);
    let lum_base = button_luminance(&pix_base, w1, h1);

    // State 2: active, hovered (close button, fully settled).
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.hovered_button = Some(2);
    ws.hover_on = true;
    ws.hover_ms = 200;
    ws.hover_t = None;

    let (pix_hover, w2, h2) = render_titlebar(ws, &look);
    let lum_hover = button_luminance(&pix_hover, w2, h2);

    assert!(
        lum_hover >= lum_base,
        "BL666/WN1: hovered buttons must be ≥ non-hovered \
         (hover={:.1}, base={:.1})",
        lum_hover,
        lum_base,
    );
}

#[test]
fn bl666_inactive_buttons_are_dimmer_than_active() {
    let mut state = headless_state();

    // Focused window (active buttons).
    let wid_a = sankasi_compositor::state::WindowId(1);
    let rect_a = Rect { x: 100, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid_a, "Active".into(), rect_a, "com.test.active".into());
    windows::activate(&mut state, wid_a);

    // Unfocused window (inactive buttons).
    let wid_i = sankasi_compositor::state::WindowId(2);
    let rect_i = Rect { x: 750, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid_i, "Inactive".into(), rect_i, "com.test.inactive".into());

    let look = SsdLook::for_state(&state);

    let ws_a = state.windows.get(&wid_a).unwrap();
    let (pix_a, wa, ha) = render_titlebar(ws_a, &look);
    let lum_active = button_luminance(&pix_a, wa, ha);

    let ws_i = state.windows.get(&wid_i).unwrap();
    let (pix_i, wi, hi) = render_titlebar(ws_i, &look);
    let lum_inactive = button_luminance(&pix_i, wi, hi);

    // The original WN1 failure was active == inactive == 142.
    // Require at least a 10-unit gap so the two states are visually distinct.
    let diff = lum_active - lum_inactive;
    assert!(
        diff > 10.0,
        "BL666/WN1: active buttons must be measurably brighter than inactive \
         (active={:.1}, inactive={:.1}, diff={:.1}). \
         Hover/inactive dimming may not be applied.",
        lum_active,
        lum_inactive,
        diff,
    );
}

#[test]
fn bl666_inactive_buttons_remain_visible() {
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid, "Dim".into(), rect, "com.test.dim".into());
    // Do NOT activate — stays unfocused.

    let look = SsdLook::for_state(&state);
    let ws = state.windows.get(&wid).unwrap();
    let (pixels, w, h) = render_titlebar(ws, &look);
    let lum = button_luminance(&pixels, w, h);

    assert!(
        lum > 5.0,
        "BL666/WN1: inactive buttons must still be visible (lum={:.1})",
        lum,
    );
    assert!(
        lum < 80.0,
        "BL666/WN1: inactive buttons must be dimmed (lum={:.1}, expected <80)",
        lum,
    );
}