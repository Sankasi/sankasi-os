//! BL253: WN1 title bar button colours — close, minimise, maximise must render
//! as distinct coral/amber/teal circles, not as the bar background colour.
//!
//! Regression test for a bug where all three window control buttons rendered
//! as dark grey (matching the bar background) instead of their theme-defined
//! colours. On the test machine screenshot store-3a026af1.png, the close button showed
//! RGB(175,177,179) instead of coral #d86473, and minimise/maximise were
//! completely invisible against the bar.
//!
//! This test creates a focused window with chrome enabled, captures its SSD
//! title bar via draw_ssd, and verifies that pixels at each button's centre
//! position match the expected theme token colours within tolerance.

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

const TOP_BAR_HEIGHT: u32 = 32;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL253-TEST".into(),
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

#[test]
fn bl253_focused_window_buttons_have_distinct_colours() {
    let mut state = headless_state();

    // Create a focused window with chrome (title bar + buttons).
    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Test App".into(),
        Rect {
            x: 100,
            y: 100 + TOP_BAR_HEIGHT as i32,
            width: 800,
            height: 600,
        },
        "com.test.app".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.chrome, "BL253: test window must have chrome enabled");
    assert!(ws.focused, "BL253: test window must be focused");

    // Get the expected button colours from the theme.
    let look = SsdLook::for_state(&state);
    let btn_rects = ssd::button_rects(ws);

    // Verify button rects are non-zero (chrome is enabled).
    for (i, name) in ["minimise", "maximise", "close"].iter().enumerate() {
        assert!(
            btn_rects[i].width > 0 && btn_rects[i].height > 0,
            "BL253: {} button rect must be non-zero (got {:?})",
            name,
            btn_rects[i]
        );
    }

    // Draw the SSD into a buffer sized to the title bar.
    let tb = ssd::titlebar_rect(ws);
    let frame_w = tb.width + 20; // extra margin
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
        &look,
    );

    // Sample each button's centre pixel and verify it matches the theme colour.
    // Button circles are MACOS_BTN_DIAMETER (12px) centred in MACOS_BTN_HIT (20px)
    // hit areas. The centre offset from the rect top-left is (20-12)/2 + 12/2 = 10.
    let centre_offset = 10u32;

    for (i, (name, expected)) in [
        ("minimise", look.ctl[0]),
        ("maximise", look.ctl[1]),
        ("close", look.ctl[2]),
    ]
    .iter()
    .enumerate()
    {
        let bx = btn_rects[i].x as u32 - origin_x as u32 + centre_offset;
        let by = btn_rects[i].y as u32 - origin_y as u32 + centre_offset;
        let actual = sample_pixel(&pixels, frame_w, bx, by);

        // The button colour must NOT match the bar background.
        let bar_bg = look.bar_top;
        assert!(
            !colour_close(actual, bar_bg, 15),
            "BL253: {} button at ({},{}) has bar background colour {:?} \
             instead of distinct button colour. Expected {:?}.",
            name,
            bx,
            by,
            actual,
            expected
        );

        // The button colour must be reasonably close to the theme token.
        // Allow generous tolerance (40 per channel) for anti-aliasing blending
        // with the bar gradient at circle edges.
        assert!(
            colour_close(actual, *expected, 40),
            "BL253: {} button at ({},{}) colour {:?} does not match \
             expected theme colour {:?} (tolerance 40 per channel).",
            name,
            bx,
            by,
            actual,
            expected
        );

        eprintln!(
            "BL253: {} button OK — actual={:?} expected={:?} bar_bg={:?}",
            name, actual, expected, bar_bg
        );
    }
}

#[test]
fn bl253_inactive_window_buttons_use_muted_colours() {
    let mut state = headless_state();

    // Create an UNFOCUSED window with chrome.
    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Test App".into(),
        Rect {
            x: 100,
            y: 100 + TOP_BAR_HEIGHT as i32,
            width: 800,
            height: 600,
        },
        "com.test.app".into(),
    );
    // Don't set focus — window stays inactive.

    let ws = state.windows.get(&wid).unwrap();
    assert!(!ws.focused, "BL253: test window must be inactive");

    let look = SsdLook::for_state(&state);
    let btn_rects = ssd::button_rects(ws);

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
        &look,
    );

    let centre_offset = 10u32;

    // Inactive buttons should use ctl_inactive colours, not ctl colours.
    for (i, (name, expected_inactive)) in [
        ("minimise", look.ctl_inactive[0]),
        ("maximise", look.ctl_inactive[1]),
        ("close", look.ctl_inactive[2]),
    ]
    .iter()
    .enumerate()
    {
        let bx = btn_rects[i].x as u32 - origin_x as u32 + centre_offset;
        let by = btn_rects[i].y as u32 - origin_y as u32 + centre_offset;
        let actual = sample_pixel(&pixels, frame_w, bx, by);

        // Must not match bar background.
        let bar_bg = look.bar_inactive_top;
        assert!(
            !colour_close(actual, bar_bg, 15),
            "BL253: inactive {} button at ({},{}) has bar background colour {:?}.",
            name,
            bx,
            by,
            actual
        );

        // Should be close to the inactive theme colour as drawn: ctl_inactive at 60 % opacity over the bar (docs/design/gap-list.md
        // item 21: an inactive traffic light is desaturated and drawn at opacity 0.6; BL624 put the 0.6 in the paint code, so the
        // pixel is the token blended 60/40 with the title bar, not the bare token).
        let blended: [u8; 3] = [0, 1, 2].map(|c| {
            (expected_inactive[c] as f32 * 0.6 + bar_bg[c] as f32 * 0.4).round() as u8
        });
        assert!(
            colour_close(actual, blended, 25),
            "BL253: inactive {} button colour {:?} does not match \
             expected inactive colour {:?}.",
            name,
            actual,
            blended
        );

        eprintln!(
            "BL253: inactive {} OK — actual={:?} expected={:?}",
            name, actual, blended
        );
    }
}

#[test]
fn bl253_title_bar_spans_full_window_width() {
    let mut state = headless_state();

    // Create a wide window to verify the title bar background spans the full width.
    let wid = WindowId(1);
    let win_w = 1600u32;
    windows::add_window(
        &mut state,
        wid,
        "Wide App".into(),
        Rect {
            x: 100,
            y: 100 + TOP_BAR_HEIGHT as i32,
            width: win_w,
            height: 600,
        },
        "com.test.wide".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    let ws = state.windows.get(&wid).unwrap();
    let tb = ssd::titlebar_rect(ws);

    // Title bar width must equal window geometry width.
    assert_eq!(
        tb.width, win_w,
        "BL253: title bar width {} must equal window width {}",
        tb.width, win_w
    );

    // Draw SSD and verify bar colour at left edge, centre, and right edge.
    let look = SsdLook::for_state(&state);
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
        &look,
    );

    // Sample at three horizontal positions within the title bar.
    let mid_y = (tb.height / 2) as u32;
    let positions = [
        ("left", 20u32),
        ("centre", win_w / 2),
        ("right", win_w - 20),
    ];

    let bar_colour = look.bar_top;
    for (label, x) in &positions {
        let px = sample_pixel(&pixels, frame_w, *x, mid_y);
        assert!(
            colour_close(px, bar_colour, 30),
            "BL253: title bar {} edge at x={} has colour {:?}, \
             expected bar colour {:?}. Title bar may not span full width.",
            label,
            x,
            px,
            bar_colour
        );
        eprintln!("BL253: title bar {} edge OK — {:?}", label, px);
    }
}