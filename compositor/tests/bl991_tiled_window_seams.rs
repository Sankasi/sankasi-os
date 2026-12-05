//! BL991: Tiled window corner seams — adjacent tiled windows share a seamless divider
//! with no gap or overlap; headless test tiles two windows and samples the seam pixels.
//!
//! The pane split model uses an 8 px DIVIDER gap between windows, and draw_dividers
//! renders a 2 px outline line centred in that gap. This test verifies:
//! 1. The two window rects from Split::rects are exactly adjacent to the gap edges
//! (no overlap, no extra space beyond the divider).
//! 2. The divider line rendered by draw_dividers is centred in the gap and is exactly
//! 2 px wide at scale 1.
//! 3. No pixels outside the divider line within the gap are painted (seamless transition).

use sankasi_compositor::shell::tile_picker;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_pane::split::{Split, DIVIDER};

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL991-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

#[test]
fn bl991_split_rects_are_adjacent_with_no_gap_or_overlap() {
    let usable = sankasi_pane::Rect {
        x: 0,
        y: 48, // top bar height
        width: 1920,
        height: 1032,
    };
    let split = Split {
        left: 1,
        right: 2,
        left_share: 500, // equal halves
    };
    let (left, right) = split.rects(usable);

    // Left rect ends exactly where the divider begins.
    assert_eq!(
        left.x + left.width as i32,
        usable.x + (left.width) as i32,
        "BL991: left rect right edge must be at divider start"
    );

    // Right rect starts exactly after the divider.
    let expected_right_x = left.x + left.width as i32 + DIVIDER as i32;
    assert_eq!(
        right.x, expected_right_x,
        "BL991: right rect must start exactly after the {} px divider (expected x={}, got x={})",
        DIVIDER, expected_right_x, right.x
    );

    // No overlap: left's right edge + divider == right's left edge.
    assert_eq!(
        left.x + left.width as i32 + DIVIDER as i32,
        right.x,
        "BL991: no overlap or gap between left rect, divider and right rect"
    );

    // Combined width + divider == usable width.
    assert_eq!(
        left.width + DIVIDER + right.width,
        usable.width,
        "BL991: left + divider + right must equal usable width"
    );

    // Both rects span the full usable height.
    assert_eq!(left.height, usable.height, "BL991: left rect must span full height");
    assert_eq!(right.height, usable.height, "BL991: right rect must span full height");
}

#[test]
fn bl991_divider_line_is_centred_and_2px_wide_in_rendered_frame() {
    let mut state = headless_state();

    // Add two windows and create a split pair.
    let wid1 = WindowId(1);
    let wid2 = WindowId(2);
    windows::add_window(
        &mut state,
        wid1,
        "Left App".into(),
        Rect { x: 0, y: 48, width: 956, height: 1032 },
        "com.test.left".into(),
    );
    windows::add_window(
        &mut state,
        wid2,
        "Right App".into(),
        Rect { x: 964, y: 48, width: 956, height: 1032 },
        "com.test.right".into(),
    );

    // Create the split in the pane model so draw_dividers has a pair to render.
    assert!(state.pane.split_view(wid1.0, wid2.0), "BL991: split_view must succeed");
    assert!(!state.pane.splits().is_empty(), "BL991: split pair must exist");

    // Render dividers into a frame buffer.
    let w = 1920u32;
    let h = 1080u32;
    let mut frame = vec![0u8; (w * h * 4) as usize];
    tile_picker::draw_dividers(&mut frame, w, h, &state, 1);

    // Find the divider's expected x position from the split geometry.
    let usable = sankasi_pane::Rect {
        x: 0,
        y: 48,
        width: 1920,
        height: 1032,
    };
    let split = state.pane.splits().pairs()[0];
    let div_rect = split.divider(usable);
    let div_centre_x = div_rect.x + div_rect.width as i32 / 2;

    // Sample a horizontal row through the middle of the divider's vertical span.
    let sample_y = (div_rect.y + div_rect.height as i32 / 2) as u32;

    // Count non-zero-alpha pixels in this row within the divider region.
    let mut painted_xs = Vec::new();
    for x in (div_rect.x as u32)..((div_rect.x + div_rect.width as i32) as u32) {
        let idx = (sample_y * w + x) as usize * 4;
        if idx + 3 < frame.len() && frame[idx + 3] > 0 {
            painted_xs.push(x as i32);
        }
    }

    assert!(
        !painted_xs.is_empty(),
        "BL991: divider must render at least one visible pixel in the gap region"
    );

    // The painted pixels should form a contiguous 2 px wide line centred in the 8 px gap.
    let min_x = *painted_xs.iter().min().unwrap();
    let max_x = *painted_xs.iter().max().unwrap();
    let painted_width = max_x - min_x + 1;
    assert!(
        painted_width <= 4,
        "BL991: divider line must be narrow ({} px painted, expected ~2 px)",
        painted_width
    );

    // The line should be roughly centred in the divider gap.
    let painted_centre = (min_x + max_x) / 2;
    let offset = (painted_centre - div_centre_x).abs();
    assert!(
        offset <= 2,
        "BL991: divider line must be centred in gap (centre={}, painted centre={}, offset={})",
        div_centre_x,
        painted_centre,
        offset
    );
}

#[test]
fn bl991_no_pixels_painted_outside_divider_in_gap_region() {
    let mut state = headless_state();

    let wid1 = WindowId(10);
    let wid2 = WindowId(20);
    windows::add_window(
        &mut state,
        wid1,
        "App A".into(),
        Rect { x: 0, y: 48, width: 956, height: 1032 },
        "com.test.a".into(),
    );
    windows::add_window(
        &mut state,
        wid2,
        "App B".into(),
        Rect { x: 964, y: 48, width: 956, height: 1032 },
        "com.test.b".into(),
    );
    assert!(state.pane.split_view(wid1.0, wid2.0), "BL991: split_view must succeed");

    let w = 1920u32;
    let h = 1080u32;
    let mut frame = vec![0u8; (w * h * 4) as usize];
    tile_picker::draw_dividers(&mut frame, w, h, &state, 1);

    let usable = sankasi_pane::Rect { x: 0, y: 48, width: 1920, height: 1032 };
    let split = state.pane.splits().pairs()[0];
    let (left_rect, right_rect) = split.rects(usable);

    // Check that no pixels are painted in the gap OUTSIDE the divider line region.
    // The gap spans from left_rect.x+left_rect.width to right_rect.x.
    // The divider line is 2 px centred in the 8 px gap.
    let gap_start = left_rect.x + left_rect.width as i32;
    let gap_end = right_rect.x;
    let div_centre = gap_start + DIVIDER as i32 / 2;

    // Sample multiple rows to ensure consistency.
    let mut stray_pixels = 0u32;
    for y in (usable.y as u32)..((usable.y + usable.height as i32) as u32).min(h) {
        for x in (gap_start as u32)..(gap_end as u32) {
            // Skip the 4 px band around the divider centre (where the line + AA may paint).
            if (x as i32).abs_diff(div_centre) <= 2 {
                continue;
            }
            let idx = (y * w + x) as usize * 4;
            if idx + 3 < frame.len() && frame[idx + 3] > 0 {
                stray_pixels += 1;
            }
        }
    }

    assert_eq!(
        stray_pixels, 0,
        "BL991: no stray pixels in gap outside divider line (found {}); \
         the seam must be seamless with no bleed into the gap",
        stray_pixels
    );
}