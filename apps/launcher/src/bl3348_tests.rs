//! BL3348 (the divider's gaps) under the spec that decides it: docs/design/always-on-top-pin.md 2.3 (BL3328) puts the divider 4 px below the last
//! recent tile row and 4 px above the next section, symmetric and subordinate; the 8 px of the BL3348 row is superseded. These measure the
//! numbers the frame and the hit test share (`recent_section`), not the text of the source.
use crate::{recent_section, tile_origin, RECENT_DIVIDER_GAP, RECENT_HEADER_GAP, RECENT_HEADER_H};

#[test]
fn the_divider_is_4_px_below_the_recent_tiles_and_4_px_above_the_rest() {
    assert_eq!(RECENT_DIVIDER_GAP, 4, "always-on-top-pin.md 2.3: 4 px each side");
    for (recent, cols, tile) in [(1usize, 4u32, 72u32), (4, 4, 72), (5, 4, 72), (8, 3, 72), (3, 5, 64)] {
        let rows = (recent as u32).div_ceil(cols) as i32;
        let s = recent_section(100, cols, tile, recent);
        assert_eq!(s.header_y, 100);
        assert_eq!(s.recent_y, 100 + RECENT_HEADER_H + RECENT_HEADER_GAP, "the first recent row sits under the header");
        let last_row_bottom = s.recent_y + rows * tile as i32;
        assert_eq!(s.divider_y - last_row_bottom, 4, "{recent} recent in {cols} columns: 4 px below the tiles");
        assert_eq!(s.rest_y - (s.divider_y + 1), 4, "{recent} recent in {cols} columns: 4 px above the rest (the divider is 1 px)");
    }
}

#[test]
fn the_tiles_of_the_rest_start_at_the_row_under_the_divider_and_the_recent_ones_under_the_header() {
    let (cols, tile, recent) = (4u32, 72u32, 5usize);
    let s = recent_section(100, cols, tile, recent);
    assert_eq!(tile_origin(10, 16, 100, cols, tile, recent, 12, 0, cols * tile), (26, s.recent_y));
    assert_eq!(tile_origin(10, 16, 100, cols, tile, recent, 12, 4, cols * tile), (26, s.recent_y + 72), "the fifth recent is the second row");
    assert_eq!(tile_origin(10, 16, 100, cols, tile, recent, 12, 5, cols * tile), (26, s.rest_y), "the first of the rest");
    // no recent section (nothing recent, or nothing but recent): the grid from its own top
    assert_eq!(tile_origin(10, 16, 100, cols, tile, 0, 12, 5, cols * tile), (26 + 72, 100 + 72));
}
