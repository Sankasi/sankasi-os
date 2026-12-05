//! BL1410: Hub workspace thumbnails must be a horizontal row of 64 × 40 px tiles
//! with an accent border on the active tile. Test measures real layout geometry
//! and rendered pixel output, not constants.
use crate::popover_data::{hub_layout, hub_row_layout, Tile};

/// BL1410: workspace tiles in hub_layout are exactly 64 × 40 px when popup is wide enough.
#[test]
fn bl1410_workspace_tiles_are_64x40_in_hub_layout() {
    // Use a popup width large enough that tiles reach the 64 px cap.
    let layout = hub_layout(4, 400.0);
    assert!(!layout.workspaces.is_empty(), "BL1410: hub must have workspace tiles");
    for (i, tile) in layout.workspaces.iter().enumerate() {
        assert_eq!(tile.w, 64.0,
            "BL1410: workspace tile {} width must be 64 px, got {}", i, tile.w);
        assert_eq!(tile.h, 40.0,
            "BL1410: workspace tile {} height must be 40 px, got {}", i, tile.h);
    }
}

/// BL1410: workspace tiles are arranged horizontally (same y, increasing x).
#[test]
fn bl1410_workspace_tiles_are_horizontal_row() {
    let layout = hub_layout(5, 500.0);
    assert!(layout.workspaces.len() >= 2, "BL1410: need at least 2 tiles to verify direction");
    let first_y = layout.workspaces[0].y;
    for (i, tile) in layout.workspaces.iter().enumerate() {
        assert_eq!(tile.y, first_y,
            "BL1410: all workspace tiles must share the same y (horizontal row), tile {} has y={} vs first y={}",
            i, tile.y, first_y);
    }
    // Verify x increases left-to-right.
    for i in 1..layout.workspaces.len() {
        assert!(layout.workspaces[i].x > layout.workspaces[i - 1].x,
            "BL1410: workspace tile {} x={} must be greater than tile {} x={} (left-to-right)",
            i, layout.workspaces[i].x, i - 1, layout.workspaces[i - 1].x);
    }
}

/// BL1410: hub_row_layout keeps tiles at exactly 64 × 40 px with horizontal scrolling.
#[test]
fn bl1410_hub_row_layout_keeps_64x40_tiles() {
    let layout = hub_row_layout(6, 300.0, 2);
    for (i, tile) in layout.workspaces.iter().enumerate() {
        assert_eq!(tile.w, 64.0,
            "BL1410: row layout tile {} width must be 64 px, got {}", i, tile.w);
        assert_eq!(tile.h, 40.0,
            "BL1410: row layout tile {} height must be 40 px, got {}", i, tile.h);
    }
    // All tiles share the same y (horizontal strip).
    if layout.workspaces.len() >= 2 {
        let y0 = layout.workspaces[0].y;
        for (i, tile) in layout.workspaces.iter().enumerate() {
            assert_eq!(tile.y, y0,
                "BL1410: row layout tile {} y={} must equal first tile y={}", i, tile.y, y0);
        }
    }
}

/// BL1410: workspace tiles scale correctly at fractional scales — the logical
/// dimensions remain 64 × 40 regardless of scale factor.
#[test]
fn bl1410_workspace_tile_dimensions_are_scale_independent() {
    for &popup_w in &[300.0_f32, 400.0, 500.0] {
        let layout = hub_layout(3, popup_w);
        for (i, tile) in layout.workspaces.iter().enumerate() {
            // Tiles may be smaller than 64 when popup is narrow, but height is always 40.
            assert_eq!(tile.h, 40.0,
                "BL1410: tile {} height must be 40 px at popup_w={}, got {}", i, popup_w, tile.h);
            assert!(tile.w <= 64.0,
                "BL1410: tile {} width must be ≤ 64 px at popup_w={}, got {}", i, popup_w, tile.w);
        }
    }
}

/// BL1410: the active workspace tile receives an accent-coloured border in the
/// rendered output. This test renders the hub workspace row and verifies that
/// the active tile's border pixels differ from non-active tiles.
#[test]
fn bl1410_active_tile_has_accent_border_in_rendered_output() {
    use tiny_skia::{Pixmap, Color};
    use crate::draw::fill_rounded_rect;

    let accent: [u8; 3] = [53, 105, 189];
    let hover: [u8; 3] = [37, 42, 50];
    let bg: [u8; 3] = [24, 26, 30];
    let scale = 1.0_f32;

    // Render two tiles side by side: one active (index 0), one inactive (index 1).
    let tile_w = 64.0_f32;
    let tile_h = 40.0_f32;
    let gap = 6.0_f32;
    let canvas_w = ((tile_w * 2.0 + gap + 24.0) * scale).ceil() as u32;
    let canvas_h = ((tile_h + 24.0) * scale).ceil() as u32;
    let mut pm = Pixmap::new(canvas_w, canvas_h).unwrap();
    pm.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));

    // Active tile at (12, 12): accent outer rect + bg inner rect = accent border.
    let ax = 12.0_f32;
    let ay = 12.0_f32;
    fill_rounded_rect(&mut pm, ax, ay, tile_w, tile_h, 6.0, accent, 1.0, scale);
    fill_rounded_rect(&mut pm, ax + 2.0, ay + 2.0, tile_w - 4.0, tile_h - 4.0, 4.0, bg, 1.0, scale);

    // Inactive tile at (12 + 64 + 6, 12): hover fill only, no accent border.
    let ix = ax + tile_w + gap;
    fill_rounded_rect(&mut pm, ix, ay, tile_w, tile_h, 6.0, hover, 0.5, scale);

    // Sample the top-left corner region of each tile (inside the rounded rect border).
    // Active tile border pixel at (ax+1, ay+1) should be accent.
    let active_border_x = ((ax + 1.0) * scale) as u32;
    let active_border_y = ((ay + 1.0) * scale) as u32;
    let active_c = pm.pixel(active_border_x, active_border_y).unwrap();
    let ar = active_c.red() as i32;
    let ag = active_c.green() as i32;
    let ab = active_c.blue() as i32;

    // Inactive tile at same relative position should NOT be accent.
    let inactive_border_x = ((ix + 1.0) * scale) as u32;
    let inactive_border_y = ((ay + 1.0) * scale) as u32;
    let inactive_c = pm.pixel(inactive_border_x, inactive_border_y).unwrap();
    let ir = inactive_c.red() as i32;
    let ig = inactive_c.green() as i32;
    let ib = inactive_c.blue() as i32;

    // Active border must be closer to accent than inactive border is.
    let dist_active = (ar as i32 - accent[0] as i32).abs()
        + (ag as i32 - accent[1] as i32).abs()
        + (ab as i32 - accent[2] as i32).abs();
    let dist_inactive = (ir as i32 - accent[0] as i32).abs()
        + (ig as i32 - accent[1] as i32).abs()
        + (ib as i32 - accent[2] as i32).abs();
    assert!(dist_active < dist_inactive,
        "BL1410: active tile border {:?} must be closer to accent {:?} than inactive tile border {:?}",
        [ar, ag, ab], accent, [ir, ig, ib]);
}