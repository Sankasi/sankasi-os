//! BL5207: launcher grid last-row centering — incomplete final rows are
//! centred within the available width so a lone tile does not sit alone
//! on the left edge. Tests verify the centre-offset computation and that
//! tile_origin_wh produces centred X coordinates for incomplete rows.

use super::*;

#[test]
fn bl5207_last_row_centre_offset_zero_when_full_or_empty() {
 // Full row: no offset.
 assert_eq!(last_row_centre_offset(4, 72, 328, 4), 0);
 // Empty row: no offset.
 assert_eq!(last_row_centre_offset(4, 72, 328, 0), 0);
}

#[test]
fn bl5207_last_row_centre_offset_centres_single_tile() {
 // 4 columns of 72 px in 328 px inner width.
 // Single tile: used = 72, remaining = 256, offset = 128.
 let offset = last_row_centre_offset(4, 72, 328, 1);
 assert_eq!(offset, 128, "BL5207: single tile must be centred");
}

#[test]
fn bl5207_last_row_centre_offset_centres_two_tiles() {
 // Two tiles: used = 144, remaining = 184, offset = 92.
 let offset = last_row_centre_offset(4, 72, 328, 2);
 assert_eq!(offset, 92, "BL5207: two tiles must be centred");
}

#[test]
fn bl5207_last_row_centre_offset_centres_three_tiles() {
 // Three tiles: used = 216, remaining = 112, offset = 56.
 let offset = last_row_centre_offset(4, 72, 328, 3);
 assert_eq!(offset, 56, "BL5207: three tiles must be centred");
}

#[test]
fn bl5207_tile_origin_wh_centres_last_row_single_tile() {
 // Simulate a grid with 4 cols, 72×88 tiles, 328 px inner width.
 // Place 5 tiles: row 0 has 4, row 1 has 1 (should be centred).
 let card_x = 0i32;
 let pad = 16u32;
 let grid_y = 100i32;
 let cols = 4u32;
 let tile_w = 72u32;
 let tile_h = 88u32;
 let inner_w = 328u32;
 let count = 5usize;

 // Tile 4 is the lone tile in the last row.
 let (tx, _ty) = tile_origin_wh(card_x, pad, grid_y, cols, tile_w, tile_h, 0, count, 4, inner_w);
 // Expected: x0 (16) + centre offset (128) + 0 * 72 = 144
 assert_eq!(tx, 144, "BL5207: lone last-row tile must be centred at x=144");
}

#[test]
fn bl5207_tile_origin_wh_full_rows_are_not_offset() {
 // Tiles 0-3 fill the first row completely — no offset.
 let card_x = 0i32;
 let pad = 16u32;
 let grid_y = 100i32;
 let cols = 4u32;
 let tile_w = 72u32;
 let tile_h = 88u32;
 let inner_w = 328u32;
 let count = 5usize;

 let (tx0, _) = tile_origin_wh(card_x, pad, grid_y, cols, tile_w, tile_h, 0, count, 0, inner_w);
 assert_eq!(tx0, 16, "BL5207: first tile of full row must start at x0=16");

 let (tx3, _) = tile_origin_wh(card_x, pad, grid_y, cols, tile_w, tile_h, 0, count, 3, inner_w);
 assert_eq!(tx3, 16 + 3 * 72, "BL5207: fourth tile of full row must be at x0+3*72");
}

/// BL5207 (Reviewer reopen): tile_at hit-testing must use the same geometry
/// as the rendering path (tile_origin_wh with tile_w=72, tile_h=88).
/// Previously tile_at used tile_origin with single tile=72, producing
/// different vertical spacing and causing click targets to miss rendered
/// tiles. This test exercises the shipped tile_at function against
/// tile_origin_wh to verify they agree on every tile position.
#[test]
fn bl5207_tile_at_hits_centred_last_row_tile() {
 // Use a window size where inner_w != cols * tile so the mismatch is visible.
 // card_w = min(400, 360) = 360, pad = 16, inner_w = 328, tile = 72,
 // cols = 328/72 = 4, cols*tile = 288 ≠ 328.
 let g = grid_geom(400, 500, "", 6, 6);
 // 5 tiles: row 0 has 4 (full), row 1 has 1 (centred).
 let count = 5usize;
 let recent = 0usize;

 // Compute where tile 4 is rendered using tile_origin_wh (same as draw_frame_with).
 let (tx, ty) = tile_origin_wh(g.card_x, g.pad, g.grid_y, g.cols, g.tile, g.tile_h, recent, count, 4, g.inner_w);

 // Click at the centre of the rendered tile must hit index 4.
 let cx = tx as f64 + g.tile as f64 / 2.0;
 let cy = ty as f64 + g.tile_h as f64 / 2.0;
 let hit = tile_at(&g, count, recent, cx, cy);
 assert_eq!(hit, Some(4), "BL5207: click at centred tile 4 centre ({cx}, {cy}) must hit index 4, got {hit:?}");

 // Click just left of the centred tile must NOT hit it (should be None or a different tile).
 let left_of = tx as f64 - 1.0;
 let miss = tile_at(&g, count, recent, left_of, cy);
 assert_ne!(miss, Some(4), "BL5207: click left of centred tile must not hit index 4");
}

/// BL5207: behavioral test verifying tile_at and tile_origin_wh produce
/// identical positions for all VISIBLE tiles in the grid — not just the
/// last row. Tiles below limit_y are skipped (matching the rendering
/// path's `if ty + tile_h > limit_y { break }`). This catches any
/// geometry mismatch between rendering and hit-testing across full rows,
/// partial rows, and the recent section boundary.
#[test]
fn bl5207_tile_at_matches_rendering_geometry_for_all_tiles() {
 let g = grid_geom(400, 500, "", 6, 6);
 // Test with various tile counts to exercise full rows, partial last rows,
 // and the boundary between recent and rest sections.
 for &(count, recent) in &[(5, 0), (9, 0), (1, 0), (4, 0), (7, 2), (12, 3)] {
 for i in 0..count {
 let (render_tx, render_ty) = tile_origin_wh(
 g.card_x, g.pad, g.grid_y, g.cols, g.tile, g.tile_h,
 recent, count, i, g.inner_w,
 );
 // Skip tiles below limit_y — same as the rendering path's break condition.
 if render_ty + g.tile_h as i32 > g.limit_y {
 continue;
 }
 // Click at the centre of each rendered tile must hit that exact index.
 let cx = render_tx as f64 + g.tile as f64 / 2.0;
 let cy = render_ty as f64 + g.tile_h as f64 / 2.0;
 let hit = tile_at(&g, count, recent, cx, cy);
 assert_eq!(
 hit, Some(i),
 "BL5207: tile {i}/{count} (recent={recent}) at render pos ({render_tx},{render_ty}) \
 centre ({cx},{cy}) must hit index {i}, got {hit:?}"
 );
 }
 }
}

/// BL5207: grid_geom stores inner_w matching card_w - pad*2, not cols*tile.
#[test]
fn bl5207_grid_geom_inner_w_matches_card_minus_padding() {
 let g = grid_geom(400, 500, "", 6, 6);
 let expected_inner_w = 360u32 - 16u32 * 2; // card_w=360, pad=16
 assert_eq!(g.inner_w, expected_inner_w, "BL5207: inner_w must be card_w - 2*pad");
 assert_ne!(g.inner_w, g.cols * g.tile,
  "BL5207: inner_w ({}) must differ from cols*tile ({}) when cols doesn't evenly divide",
  g.inner_w, g.cols * g.tile);
}

/// BL5207 VERIFY FAIL fix: behavioral test proving grid_geom (hit-testing)
/// applies the same orphan avoidance as the rendering path in draw_frame_with.
/// When total_tiles % cols == 1 and cols > 2, both paths must reduce cols by 1.
/// Previously grid_geom did not receive total_tiles and skipped orphan avoidance,
/// causing hit-testing to use more columns than rendering.
#[test]
fn bl5207_grid_geom_applies_orphan_avoidance_matching_rendering() {
    // With card_w=360, pad=16, tile=72: inner_w = 360 - 32 = 328.
    // Raw cols = 328 / 72 = 4.
    // With 9 tiles: 9 % 4 == 1 → orphan avoidance triggers → cols becomes 3.
    let g = super::grid_geom(400, 500, "", 9, 5);
    assert_eq!(g.cols, 3,
        "BL5207: grid_geom must apply orphan avoidance for 9 tiles (9%4==1), \
         expected cols=3, got {}", g.cols);

    // With 8 tiles: 8 % 4 == 0 → no orphan avoidance → cols stays 4.
    let g_no_orphan = super::grid_geom(400, 500, "", 8, 5);
    assert_eq!(g_no_orphan.cols, 4,
        "BL5207: grid_geom must NOT apply orphan avoidance for 8 tiles (8%4==0), \
         expected cols=4, got {}", g_no_orphan.cols);

    // With 5 tiles: raw cols=4, 5%4==1 → orphan → cols=3.
    let g_five = super::grid_geom(400, 500, "", 5, 5);
    assert_eq!(g_five.cols, 3,
        "BL5207: grid_geom must apply orphan avoidance for 5 tiles (5%4==1), \
         expected cols=3, got {}", g_five.cols);

    // Verify tile_at uses the same cols as grid_geom — click on the last tile
    // of an orphan-avoided grid must resolve correctly.
    // 9 tiles in 3 cols: last tile is index 8 at row 2, col 2.
    let last_tile_origin = super::tile_origin_wh(
        g.card_x, g.pad, g.grid_y, g.cols, g.tile, g.tile_h,
        0, 9, 8, g.inner_w);
    // Click at centre of last tile must resolve to index 8.
    let click_x = last_tile_origin.0 as f64 + g.tile as f64 / 2.0;
    let click_y = last_tile_origin.1 as f64 + g.tile_h as f64 / 2.0;
    let hit = super::tile_at(&g, 9, 0, click_x, click_y);
    assert_eq!(hit, Some(8),
        "BL5207: tile_at must resolve click on last tile (index 8) with orphan-avoided cols={}, \
         got {:?}", g.cols, hit);
}
