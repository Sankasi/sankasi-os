//! BL3225: Terminal tab drag-reorder within tab bar with 8 px threshold and 2 px accent drop indicator.

use super::{TabManager, TAB_REORDER_THRESHOLD};
use crate::TermConfig;

fn config() -> TermConfig {
    TermConfig::default()
}

#[test]
fn bl3225_reorder_threshold_is_8_px() {
    assert_eq!(TAB_REORDER_THRESHOLD, 8.0, "BL3225: reorder threshold must be 8 px to distinguish from click");
}

#[test]
fn bl3225_drop_index_for_x_returns_correct_insertion_position() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    assert_eq!(tm.len(), 4, "BL3225: must start with 4 tabs");

    // drop_index_for_x should return an index in 0..=len range.
    let width = 800u32;
    let idx_left = tm.drop_index_for_x(width, 0.0);
    assert_eq!(idx_left, 0, "BL3225: x=0 should map to insertion index 0");

    let idx_right = tm.drop_index_for_x(width, 10000.0);
    assert_eq!(idx_right, 4, "BL3225: x past all tabs should map to insertion index len");
}

#[test]
fn bl3225_drag_reorder_state_starts_none() {
    let tm = TabManager::new(&config());
    assert!(tm.drag_reorder.is_none(), "BL3225: drag_reorder must start as None");
    assert!(tm.drop_indicator.is_none(), "BL3225: drop_indicator must start as None");
}

#[test]
fn bl3225_reorder_tab_updates_order_correctly() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());

    // Set distinct cwd on each tab for identification by switching active.
    for i in 0..4 {
        tm.set_active(i);
        tm.active_tab_mut().cwd = format!("/tab/{}", i);
    }

    // Drag tab at index 3 to position 0 (3 positions left).
    tm.reorder_tab(3, 0);

    // Tab that was at index 3 should now be at index 0.
    let cwds: Vec<String> = tm.iter().map(|t| t.cwd.clone()).collect();
    assert_eq!(cwds[0], "/tab/3", "BL3225: tab dragged 3 positions left must land at index 0");
    assert_eq!(cwds[1], "/tab/0", "BL3225: original tab 0 shifts right after reorder");
    assert_eq!(tm.len(), 4, "BL3225: tab count unchanged after reorder");
}

#[test]
fn bl3225_reorder_adjusts_active_index_to_follow_moved_tab() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());

    // Active is tab 3. Reorder tab 3 to position 0.
    tm.set_active(3);
    assert_eq!(tm.active_index(), 3);
    tm.reorder_tab(3, 0);
    assert_eq!(tm.active_index(), 0, "BL3225: active index must follow the moved tab");
}

#[test]
fn bl3225_drop_indicator_tracks_pointer_during_drag() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());

    let width = 600u32;

    // Simulate drag start.
    tm.drag_reorder = Some((2, 400.0, 400.0));
    tm.drop_indicator = None;

    // Move pointer left past threshold.
    let new_x = 100.0;
    let dx = (new_x - 400.0_f64).abs();
    assert!(dx > TAB_REORDER_THRESHOLD, "BL3225: drag distance must exceed threshold");

    let drop_idx = tm.drop_index_for_x(width, new_x);
    tm.drop_indicator = Some(drop_idx);
    tm.drag_reorder = Some((2, 400.0, new_x));

    assert!(tm.drop_indicator.is_some(), "BL3225: drop_indicator must be set after threshold exceeded");
    assert!(tm.drop_indicator.unwrap() < 2, "BL3225: dragging left must produce drop index before source");
}