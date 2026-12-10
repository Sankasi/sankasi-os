//! The desktop grid: where icons sit and how a dropped icon snaps (shell-blueprint: icons on a grid, snap-to-grid).
//!
//! All coordinates are desktop points (logical pixels), y down. The cell pitch is the "desktop tile pitch" the sheaf arc
//! radius is a multiple of (docs/design/desktop-sheaf.md 4.2).

use std::collections::HashSet;

/// Cell size (the pitch the sheaf arc scales with), points.
pub const CELL: f32 = 96.0;
/// The tile inside a cell, points (the gathered tablet is drawn in this square).
pub const TILE: f32 = 88.0;
/// Where the grid starts: clear of the top bar. design-pending: the real margins.
pub const ORIGIN_X: f32 = 12.0;
pub const ORIGIN_Y: f32 = 48.0;
/// BL5111 (loop24/desktop-widget-fit): the margin every desktop widget keeps from the
/// right and bottom screen edges - the review's Weather card ran past the right edge,
/// so the widget work grid is the icon grid minus this margin.
pub const WORK_MARGIN: f32 = 12.0;

/// Columns and rows that fit an output of `w` x `h` points.
pub fn grid_dims(w: f32, h: f32) -> (u16, u16) {
    let cols = ((w - ORIGIN_X) / CELL).floor().max(1.0) as u16;
    let rows = ((h - ORIGIN_Y) / CELL).floor().max(1.0) as u16;
    (cols, rows)
}

/// Top-left of the tile in cell (`col`, `row`).
pub fn tile_origin(col: u16, row: u16) -> (f32, f32) {
    (ORIGIN_X + col as f32 * CELL + (CELL - TILE) / 2.0, ORIGIN_Y + row as f32 * CELL + (CELL - TILE) / 2.0)
}

/// The cell nearest to the tile whose top-left is (`x`, `y`), clamped into the grid.
pub fn snap(x: f32, y: f32, cols: u16, rows: u16) -> (u16, u16) {
    let cx = x + TILE / 2.0 - ORIGIN_X;
    let cy = y + TILE / 2.0 - ORIGIN_Y;
    let col = (cx / CELL).floor().clamp(0.0, (cols - 1) as f32) as u16;
    let row = (cy / CELL).floor().clamp(0.0, (rows - 1) as f32) as u16;
    (col, row)
}

/// The first free cell, filling a column top to bottom before the next column (the order desktops list their icons in).
pub fn first_free(occupied: &HashSet<(u16, u16)>, cols: u16, rows: u16) -> Option<(u16, u16)> {
    for col in 0..cols {
        for row in 0..rows {
            if !occupied.contains(&(col, row)) {
                return Some((col, row));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_sit_centred_in_their_cell_and_snap_back_to_it() {
        let (cols, rows) = grid_dims(1280.0, 720.0);
        assert_eq!((cols, rows), (13, 7));
        for (c, r) in [(0, 0), (3, 2), (12, 6)] {
            let (x, y) = tile_origin(c, r);
            assert_eq!(snap(x, y, cols, rows), (c, r));
            // dropped a little off-centre it still snaps to the same cell
            assert_eq!(snap(x + 30.0, y - 30.0, cols, rows), (c, r));
        }
    }

    #[test]
    fn a_drop_between_cells_goes_to_the_nearer_one_and_is_clamped_into_the_grid() {
        let (cols, rows) = grid_dims(1280.0, 720.0);
        let (x0, y0) = tile_origin(2, 2);
        assert_eq!(snap(x0 + 60.0, y0, cols, rows), (3, 2), "more than half a cell right");
        assert_eq!(snap(x0 + 20.0, y0, cols, rows), (2, 2), "less than half a cell right");
        assert_eq!(snap(-500.0, -500.0, cols, rows), (0, 0));
        assert_eq!(snap(9999.0, 9999.0, cols, rows), (cols - 1, rows - 1));
    }

    #[test]
    fn first_free_fills_columns_top_to_bottom() {
        let mut occ = HashSet::new();
        assert_eq!(first_free(&occ, 3, 2), Some((0, 0)));
        occ.insert((0, 0));
        assert_eq!(first_free(&occ, 3, 2), Some((0, 1)));
        occ.insert((0, 1));
        assert_eq!(first_free(&occ, 3, 2), Some((1, 0)));
        for c in 0..3 {
            for r in 0..2 {
                occ.insert((c, r));
            }
        }
        assert_eq!(first_free(&occ, 3, 2), None);
    }
}
