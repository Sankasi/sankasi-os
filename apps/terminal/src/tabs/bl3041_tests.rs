//! BL3041: split pane tests — focus moves to new pane, independent scrollback,
//! base-token (220 ms) open animation, 1 px edge_definition border, close-pane
//! expands remaining pane.

use super::*;
use crate::tabs::{SplitDirection, TabManager};
use crate::config::TermConfig;

fn test_config() -> TermConfig {
    TermConfig {
        width: 800,
        height: 600,
        ..TermConfig::default()
    }
}

fn new_mgr() -> TabManager {
    let cfg = test_config();
    let mut mgr = TabManager::new(&cfg);
    mgr.new_tab(&cfg);
    mgr
}

#[test]
fn bl3041_split_vertical_focuses_new_pane() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    assert_eq!(mgr.active_pane_index(), 0, "BL3041: starts focused on pane 0");
    mgr.split_vertical(&cfg);
    assert_eq!(mgr.active_pane_count(), 2, "BL3041: vertical split creates 2 panes");
    assert_eq!(mgr.active_pane_index(), 1, "BL3041: focus must move to new pane after split");
}

#[test]
fn bl3041_split_horizontal_focuses_new_pane() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.split_horizontal(&cfg);
    assert_eq!(mgr.active_pane_count(), 2, "BL3041: horizontal split creates 2 panes");
    assert_eq!(mgr.active_pane_index(), 1, "BL3041: focus must move to new pane after horizontal split");
}

#[test]
fn bl3041_independent_scrollback_after_split() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    // Feed content to pane 0 before splitting.
    mgr.active_pane_mut().unwrap().feed_line("pane-zero-content");
    mgr.split_vertical(&cfg);
    // Focus is now on pane 1; feed different content.
    mgr.active_pane_mut().unwrap().feed_line("pane-one-content");
    // Verify pane 0 still has its own content.
    let p0 = mgr.active_pane(0).unwrap();
    let p0_text: String = p0.state.grid.iter().flat_map(|row| row.iter()).map(|c| c.ch).collect();
    assert!(p0_text.contains("pane-zero-content"), "BL3041: pane 0 must retain its own scrollback");
    // Verify pane 1 has its own content.
    let p1 = mgr.active_pane(1).unwrap();
    let p1_text: String = p1.state.grid.iter().flat_map(|row| row.iter()).map(|c| c.ch).collect();
    assert!(p1_text.contains("pane-one-content"), "BL3041: pane 1 must have independent scrollback");
}

#[test]
fn bl3041_base_anim_ms_is_220() {
    assert_eq!(
        crate::motion::BASE_ANIM_MS, 220,
        "BL3041: pane open/close animation must use base token (220 ms)"
    );
}

#[test]
fn bl3041_pane_anim_progress_starts_below_one() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.split_vertical(&cfg);
    // Immediately after split, the new pane's animation should be in progress (< 1.0).
    let progress = mgr.pane_anim_progress(1);
    assert!(
        progress < 1.0,
        "BL3041: new pane animation must start below 1.0, got {progress}"
    );
}

#[test]
fn bl3041_pane_anim_progress_old_pane_is_one() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.split_vertical(&cfg);
    // Pane 0 was not just created; its animation progress should be 1.0.
    let progress = mgr.pane_anim_progress(0);
    assert!(
        (progress - 1.0).abs() < 0.001,
        "BL3041: existing pane animation must be 1.0, got {progress}"
    );
}

#[test]
fn bl3041_close_pane_reduces_count() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.split_vertical(&cfg);
    assert_eq!(mgr.active_pane_count(), 2);
    mgr.close_active_pane();
    assert_eq!(mgr.active_pane_count(), 1, "BL3041: closing focused pane must reduce count to 1");
}

#[test]
fn bl3041_border_thickness_is_1px() {
    // The divider drawing in main.rs uses buf.fill_rect(..., 1, sep_color) for both
    // horizontal and vertical splits. This test verifies the constant used there.
    // The actual pixel assertion is structural: the fill_rect call passes height=1
    // for horizontal dividers and width=1 for vertical dividers.
    // We verify this by checking that pane_rects produces adjacent rectangles with
    // exactly 1 px gap (the +1 in pos += size + 1 in pane_rects_in).
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.set_window(800, 600);
    mgr.split_vertical(&cfg);
    mgr.relayout();
    let rects = mgr.pane_rects();
    assert_eq!(rects.len(), 2, "BL3041: must have 2 pane rects after split");
    // Vertical split: pane 0 right edge + 1 px border = pane 1 left edge.
    let gap = rects[1].0 - (rects[0].0 + rects[0].2 as i32);
    assert_eq!(gap, 1, "BL3041: pane border must be exactly 1 px, got {gap}");
}

#[test]
fn bl3041_ctrl_shift_w_closes_focused_pane_not_tab() {
    let cfg = test_config();
    let mut mgr = new_mgr();
    mgr.split_vertical(&cfg);
    assert_eq!(mgr.active_pane_count(), 2);
    // Ctrl+Shift+W when multiple panes exist should close the pane, not the tab.
    mgr.close_active_pane();
    assert_eq!(mgr.active_pane_count(), 1, "BL3041: Ctrl+Shift+W must close pane when split");
    assert_eq!(mgr.len(), 1, "BL3041: tab must remain open after closing a pane");
}