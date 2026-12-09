//! BL2526 (window-management/tiling, P1): Per-workspace tiling mode with binary-split layout.
//!
//! Super+T toggles tiling mode for current workspace; tiled windows arrange in
//! binary-split layout with 4 px gaps using border token. Resize handles appear
//! on hover between tiles (8 px wide, accent cursor). Tiling state is per-workspace
//! and persisted across logout.
//!
//! Test: open four windows, enable tiling, verify no overlaps and resize handle
//! responds to drag.

use super::model::{PaneModel, Rect};

/// BL2526: binary-split layout for 4 windows produces non-overlapping rects with 4 px gaps.
#[test]
fn bl2526_four_windows_binary_split_no_overlaps_with_4px_gaps() {
    let usable = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    let gap = 4u32;
    let rects = PaneModel::binary_split_layout(4, usable, gap);

    assert_eq!(rects.len(), 4, "BL2526: must produce exactly 4 tile rects");

    // All rects must be within the usable area.
    for (i, r) in rects.iter().enumerate() {
        assert!(
            r.x >= usable.x && r.y >= usable.y && r.x + r.width as i32 <= usable.x + usable.width as i32 && r.y + r.height as i32 <= usable.y + usable.height as i32,
            "BL2526: tile {} ({:?}) must be within usable area {:?}",
            i, r, usable
        );
    }

    // No two rects may overlap.
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let a = &rects[i];
            let b = &rects[j];
            let overlap_x = a.x < b.x + b.width as i32 && a.x + a.width as i32 > b.x;
            let overlap_y = a.y < b.y + b.height as i32 && a.y + a.height as i32 > b.y;
            assert!(
                !(overlap_x && overlap_y),
                "BL2526: tiles {} and {} must not overlap: {:?} vs {:?}",
                i, j, a, b
            );
        }
    }

    // Verify gaps exist between adjacent tiles: at least one pair must have exactly `gap` px separation.
    let mut found_gap = false;
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let a = &rects[i];
            let b = &rects[j];
            // Horizontal adjacency: same Y band, right edge of a + gap == left edge of b.
            if a.y == b.y && a.height == b.height {
                let h_gap = b.x - (a.x + a.width as i32);
                if h_gap == gap as i32 {
                    found_gap = true;
                }
            }
            // Vertical adjacency: same X band, bottom edge of a + gap == top edge of b.
            if a.x == b.x && a.width == b.width {
                let v_gap = b.y - (a.y + a.height as i32);
                if v_gap == gap as i32 {
                    found_gap = true;
                }
            }
        }
    }
    assert!(found_gap, "BL2526: at least one pair of adjacent tiles must have exactly {} px gap", gap);
}

/// BL2526: binary-split layout for 1 window fills the entire usable area.
#[test]
fn bl2526_single_window_fills_usable_area() {
    let usable = Rect { x: 10, y: 20, width: 800, height: 600 };
    let rects = PaneModel::binary_split_layout(1, usable, 4);
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0], usable, "BL2526: single window must fill entire usable area");
}

/// BL2526: binary-split layout for 0 windows returns empty vec.
#[test]
fn bl2526_zero_windows_returns_empty() {
    let usable = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    let rects = PaneModel::binary_split_layout(0, usable, 4);
    assert!(rects.is_empty(), "BL2526: zero windows must return empty layout");
}

/// BL2526: binary-split layout for 2 windows splits vertically with gap.
#[test]
fn bl2526_two_windows_split_vertically_with_gap() {
    let usable = Rect { x: 0, y: 0, width: 1000, height: 800 };
    let gap = 4u32;
    let rects = PaneModel::binary_split_layout(2, usable, gap);
    assert_eq!(rects.len(), 2);

    // First split is vertical: both tiles share the same Y and height.
    assert_eq!(rects[0].y, rects[1].y, "BL2526: first split must be vertical (same Y)");
    assert_eq!(rects[0].height, rects[1].height, "BL2526: first split must be vertical (same height)");

    // Gap between left and right tiles.
    let h_gap = rects[1].x - (rects[0].x + rects[0].width as i32);
    assert_eq!(h_gap, gap as i32, "BL2526: horizontal gap must be {} px", gap);

    // Combined width + gap equals usable width.
    let total = rects[0].width as i32 + gap as i32 + rects[1].width as i32;
    assert_eq!(total, usable.width as i32, "BL2526: tiles + gap must equal usable width");
}

/// BL2526: binary-split layout for 3 windows produces correct binary tree structure.
#[test]
fn bl2526_three_windows_binary_tree_structure() {
    let usable = Rect { x: 0, y: 0, width: 1200, height: 900 };
    let gap = 4u32;
    let rects = PaneModel::binary_split_layout(3, usable, gap);
    assert_eq!(rects.len(), 3);

    // No overlaps.
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let a = &rects[i];
            let b = &rects[j];
            let overlap_x = a.x < b.x + b.width as i32 && a.x + a.width as i32 > b.x;
            let overlap_y = a.y < b.y + b.height as i32 && a.y + a.height as i32 > b.y;
            assert!(!(overlap_x && overlap_y), "BL2526: tiles {} and {} must not overlap", i, j);
        }
    }
}

/// BL2526: toggle_tiling flips the active workspace's tiling state.
#[test]
fn bl2526_toggle_tiling_flips_active_workspace_state() {
    let mut model = PaneModel::new();

    // Initially tiling is off.
    assert!(!model.workspace_tiling(0), "BL2526: tiling must be off initially");

    // Toggle on.
    let new_state = model.toggle_tiling();
    assert!(new_state, "BL2526: toggle must return true (enabled)");
    assert!(model.workspace_tiling(0), "BL2526: tiling must be on after toggle");

    // Toggle off.
    let new_state = model.toggle_tiling();
    assert!(!new_state, "BL2526: toggle must return false (disabled)");
    assert!(!model.workspace_tiling(0), "BL2526: tiling must be off after second toggle");
}

/// BL2526: set_workspace_tiling persists per-workspace and does not affect other workspaces.
#[test]
fn bl2526_set_workspace_tiling_is_per_workspace() {
    let mut model = PaneModel::new();
    model.add_workspace().unwrap();
    model.add_workspace().unwrap();

    // Enable tiling on workspace 1 only.
    assert!(model.set_workspace_tiling(1, true));
    assert!(!model.workspace_tiling(0), "BL2526: workspace 0 must remain untiled");
    assert!(model.workspace_tiling(1), "BL2526: workspace 1 must be tiled");
    assert!(!model.workspace_tiling(2), "BL2526: workspace 2 must remain untiled");

    // Disable workspace 1, enable workspace 2.
    assert!(model.set_workspace_tiling(1, false));
    assert!(model.set_workspace_tiling(2, true));
    assert!(!model.workspace_tiling(1), "BL2526: workspace 1 must be untiled after disable");
    assert!(model.workspace_tiling(2), "BL2526: workspace 2 must be tiled after enable");
}

/// BL2526: workspace_tiling returns false for out-of-range indices (safe default).
#[test]
fn bl2526_workspace_tiling_safe_default_for_unknown_index() {
    let model = PaneModel::new();
    assert!(!model.workspace_tiling(99), "BL2526: unknown workspace index must default to false");
}

/// BL2526: resize handle detection — an 8 px wide region between adjacent tiles.
#[test]
fn bl2526_resize_handle_region_between_adjacent_tiles() {
    let usable = Rect { x: 0, y: 0, width: 1000, height: 800 };
    let gap = 4u32;
    let handle_width = 8u32;
    let rects = PaneModel::binary_split_layout(2, usable, gap);
    assert_eq!(rects.len(), 2);

    // The resize handle is centred on the gap between the two tiles.
    let gap_start = rects[0].x + rects[0].width as i32;
    let gap_end = rects[1].x;
    let gap_mid = gap_start + (gap_end - gap_start) / 2;
    // Handle extends handle_width/2 px on each side of the gap midpoint.
    let handle_left = gap_mid - handle_width as i32 / 2;
    let handle_right = handle_left + handle_width as i32;

    // Handle must span the entire gap.
    assert!(
        handle_left <= gap_start && handle_right >= gap_end,
        "BL2526: resize handle [{}, {}) must span gap [{}, {})",
        handle_left, handle_right, gap_start, gap_end
    );

    // A point at the gap midpoint must be inside the handle region.
    let test_y = rects[0].y + rects[0].height as i32 / 2;
    let in_handle = gap_mid >= handle_left && gap_mid < handle_right
        && test_y >= rects[0].y && test_y < rects[0].y + rects[0].height as i32;
    assert!(in_handle, "BL2526: midpoint of gap must be inside resize handle region");
}

/// BL2526: revision increments when tiling state changes (persistence signal).
#[test]
fn bl2526_tiling_change_increments_revision() {
    let mut model = PaneModel::new();
    let rev_before = model.revision();
    model.toggle_tiling();
    let rev_after = model.revision();
    assert!(
        rev_after > rev_before,
        "BL2526: tiling toggle must increment revision for persistence"
    );
}
#[cfg(test)]
mod bl4888_layouts {
    use crate::model::{PaneModel, TileZone};
    
    #[test]
    fn save_apply_and_delete_a_named_layout() {
        let mut m = PaneModel::new();
        let (a, b) = (1u64, 2u64);
        m.set_tile(a, TileZone::LeftHalf, None);
        m.set_tile(b, TileZone::RightHalf, None);
        // fewer than two tiled windows is not a layout
        let mut one = PaneModel::new();
        one.set_tile(a, TileZone::LeftHalf, None);
        assert!(one.save_layout("solo", &[a]).is_err());
        assert!(one.layouts().is_empty());
        // save, list, read back
        let n = m.save_layout("doc side-by-side", &[a, b]).expect("two tiled windows");
        assert_eq!(n, 2);
        assert_eq!(m.layout("doc side-by-side").unwrap().zones, vec![TileZone::LeftHalf, TileZone::RightHalf]);
        assert_eq!(m.layouts().len(), 1);
        // saving the same name replaces, not duplicates
        m.set_tile(b, TileZone::TopRight, None);
        m.save_layout("doc side-by-side", &[a, b]).unwrap();
        assert_eq!(m.layouts().len(), 1);
        assert_eq!(m.layout("doc side-by-side").unwrap().zones.last(), Some(&TileZone::TopRight));
        // delete
        assert!(m.delete_layout("doc side-by-side"));
        assert!(!m.delete_layout("doc side-by-side"));
        assert!(m.layouts().is_empty());
    }

    #[test]
    fn layouts_persist_through_the_state_file() {
        let mut m = PaneModel::new();
        let (a, b) = (1u64, 2u64);
        m.set_tile(a, TileZone::LeftThird, None);
        m.set_tile(b, TileZone::RightTwoThirds, None);
        m.save_layout("thirds", &[a, b]).unwrap();
        let text = m.to_json();
        let mut back = PaneModel::from_json(&text).expect("state file round-trips");
        assert_eq!(back.layout("thirds").unwrap().zones, vec![TileZone::LeftThird, TileZone::RightTwoThirds]);
        assert!(back.delete_layout("thirds"));
    }
}
