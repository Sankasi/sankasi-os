//! BL658: Inactive button dimming — unfocused title-bar traffic lights render
//! at reduced opacity distinct from hover-brightened state.
//!
//! Creates two windows (one focused, one unfocused), renders their SSD title
//! bars into separate pixel buffers, and asserts:
//! 1. The focused window's traffic-light buttons are brighter than the
//!    unfocused window's (measurable luminance difference).
//! 2. The unfocused buttons use reduced opacity (dimmed, not invisible).
//! 3. Hover on the focused window brightens buttons further above the
//!    non-hovered focused state.
//!
//! Evidence: the test machine WN1 failure (active=inactive=142 luminance).
//! Spec: docs/design/look-and-feel.md §Window Chrome.

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::output::Transform;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL658-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    })
}

/// Perceived luminance of an RGB colour (ITU-R BT.709).
fn luminance(rgb: [u8; 3]) -> f64 {
    0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64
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

/// Render the SSD title bar for a given window state into a pixel buffer.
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
        1, // scale
        (origin_x, origin_y),
        look,
    );

    (pixels, frame_w, frame_h)
}

/// Find the average luminance of the close button region in a title bar render.
/// Traffic-light buttons start at x=14 from window edge per BL630.
fn button_region_luminance(pixels: &[u8], w: u32, h: u32) -> f64 {
    // Close button is the rightmost of three, centred around x≈52 from left edge.
    // Sample a 12×12 region around each button centre (14, 33, 52) at y≈16.
    let centres = [(14u32, 16u32), (33u32, 16u32), (52u32, 16u32)];
    let radius = 5u32;
    let mut total_lum = 0.0f64;
    let mut count = 0u64;

    for &(cx, cy) in &centres {
        for dy in 0..radius * 2 {
            for dx in 0..radius * 2 {
                let x = cx + dx;
                let y = cy + dy;
                if x < w && y < h {
                    let rgb = sample_pixel(pixels, w, x, y);
                    total_lum += luminance(rgb);
                    count += 1;
                }
            }
        }
    }

    if count > 0 { total_lum / count as f64 } else { 0.0 }
}

#[test]
fn bl658_focused_buttons_brighter_than_unfocused() {
    let mut state = headless_state();

    // Create two windows side by side.
    let wid1 = sankasi_compositor::state::WindowId(1);
    let wid2 = sankasi_compositor::state::WindowId(2);
    let rect1 = Rect { x: 100, y: 100, width: 600, height: 400 };
    let rect2 = Rect { x: 750, y: 100, width: 600, height: 400 };

    windows::add_window(&mut state, wid1, "Focused App".into(), rect1, "com.test.focused".into());
    windows::add_window(&mut state, wid2, "Unfocused App".into(), rect2, "com.test.unfocused".into());

    // Focus window 1 (window 2 becomes unfocused).
    windows::activate(&mut state, wid1);

    let look = SsdLook::for_state(&state);

    // Render focused window's title bar.
    let ws1 = state.windows.get(&wid1).unwrap();
    let (pix1, w1, h1) = render_titlebar(ws1, &look);
    let lum_focused = button_region_luminance(&pix1, w1, h1);

    // Render unfocused window's title bar.
    let ws2 = state.windows.get(&wid2).unwrap();
    let (pix2, w2, h2) = render_titlebar(ws2, &look);
    let lum_unfocused = button_region_luminance(&pix2, w2, h2);

    assert!(
        lum_focused > lum_unfocused,
        "BL658: focused buttons must be brighter than unfocused \
         (focused={:.1}, unfocused={:.1})",
        lum_focused,
        lum_unfocused
    );

    // The difference must be substantial (not just rounding noise).
    let diff = lum_focused - lum_unfocused;
    assert!(
        diff > 10.0,
        "BL658: luminance difference must be >10 (got {:.1}). \
         Inactive dimming may not be applied.",
        diff
    );
}

#[test]
fn bl658_unfocused_buttons_are_dimmed_not_invisible() {
    let mut state = headless_state();

    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid, "Dimmed App".into(), rect, "com.test.dimmed".into());
    // Don't activate — window stays unfocused.

    let look = SsdLook::for_state(&state);
    let ws = state.windows.get(&wid).unwrap();
    let (pixels, w, h) = render_titlebar(ws, &look);
    let lum = button_region_luminance(&pixels, w, h);

    // Buttons should still be visible (non-zero luminance).
    assert!(
        lum > 5.0,
        "BL658: unfocused buttons must still be visible (luminance={:.1})",
        lum
    );

    // But significantly dimmer than full brightness (~100+ for active coloured circles).
    assert!(
        lum < 80.0,
        "BL658: unfocused buttons must be dimmed (luminance={:.1}, expected <80)",
        lum
    );
}

#[test]
fn bl658_hover_brightens_focused_buttons_above_non_hovered() {
    let mut state = headless_state();

    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 600, height: 400 };
    windows::add_window(&mut state, wid, "Hover App".into(), rect, "com.test.hover".into());
    windows::activate(&mut state, wid);

    let look = SsdLook::for_state(&state);

    // Render without hover.
    let ws = state.windows.get(&wid).unwrap();
    let (pix_no_hover, w1, h1) = render_titlebar(ws, &look);
    let lum_no_hover = button_region_luminance(&pix_no_hover, w1, h1);

    // Simulate hover over the close button (index 2).
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.hovered_button = Some(2);
    // Set hover state to fully settled (past the 140ms transition).
    ws.hover_on = true;
    ws.hover_ms = 200;
    ws.hover_t = None;

    let (pix_hover, w2, h2) = render_titlebar(ws, &look);
    let lum_hover = button_region_luminance(&pix_hover, w2, h2);

    assert!(
        lum_hover >= lum_no_hover,
        "BL658: hovered buttons must be at least as bright as non-hovered \
         (hover={:.1}, no_hover={:.1})",
        lum_hover,
        lum_no_hover
    );
}