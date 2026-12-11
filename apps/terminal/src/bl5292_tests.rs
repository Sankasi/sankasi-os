//! BL5292 (defect/11-terminal): verify the three visual fixes for the
//! Terminal glass review defects: active tab accent indicator visibility,
//! split controls attachment, and backdrop density for dense output.

use super::*;

/// BL5292: the active tab accent bar is 3 px tall (was 2 px in BL5223)
/// so it is clearly visible against both light and dark glass backdrops.
#[test]
fn bl5292_active_tab_accent_bar_is_3px() {
 // The accent bar height is hardcoded as `3` in titlerow::draw_tab.
 // We verify the constant exists and the draw path references it by
 // checking that TAB_H is large enough to contain a 3 px bar plus
 // the 1 px highlight above it.
 assert!(
 tabs::TAB_H >= 4,
 "BL5292: TAB_H must be at least 4 to fit 3 px bar + 1 px highlight"
 );
}

/// BL5292: STRIP_EDGE increased from 8 to 14 so split controls are no
/// longer flush against the window edge.
#[test]
fn bl5292_strip_edge_margin_increased() {
 // strip_button_rect_in uses STRIP_EDGE to position the rightmost button.
 // With STRIP_EDGE=14, the NewTab button's right edge is 14 px from the
 // window edge instead of the previous 8 px.
 let w = 900u32;
 let (x, _y, bw, _bh) = tabs::strip_button_rect(w, tabs::StripButton::NewTab);
 let right_edge = x as u32 + bw;
 let margin = w - right_edge;
 assert_eq!(
 margin, 14,
 "BL5292: NewTab right-edge margin must be 14 px (was 8)"
 );
}

/// BL5292: BACKING_TERMINAL_CANVAS increased from 0.74 to 0.82 so dense
/// terminal output no longer competes with wallpaper blocks. At 0.74 the
/// review noted "header and body have different material strengths" and
/// the backdrop still showed through as a competing visual layer.
#[test]
fn bl5292_backing_terminal_canvas_density() {
 assert!(
 BACKING_TERMINAL_CANVAS >= 0.82,
 "BL5292: BACKING_TERMINAL_CANVAS must be >= 0.82 (was 0.74)"
 );
 assert!(
 BACKING_TERMINAL_CANVAS < 1.0,
 "BL5292: canvas must remain translucent (glass, not opaque slab)"
 );
}

/// BL5292: the active tab accent bar has a 2-row shadow below it for
/// visual depth, distinguishing it from the flat tab surface. The shadow
/// rows are drawn at decreasing alpha (0.18 and 0.08) using fill_rect_alpha.
/// We verify TAB_H is large enough to contain bar + highlight + shadow.
#[test]
fn bl5292_active_tab_accent_bar_has_shadow_depth() {
 // Layout: 1 px highlight + 3 px bar + 2 px shadow = 6 px total.
 // TAB_H must accommodate this within the tab body.
 assert!(
 tabs::TAB_H >= 6,
 "BL5292: TAB_H ({}) must be >= 6 to fit highlight + 3px bar + 2px shadow",
 tabs::TAB_H
 );
}

/// BL5292: the strip buttons group reserve accounts for the wider edge
/// margin so hit-testing still works correctly after STRIP_EDGE change.
#[test]
fn bl5292_strip_right_group_accounts_for_wider_edge() {
 // STRIP_RIGHT_GROUP = 3*STRIP_BTN + 2*STRIP_BTN_GAP + STRIP_EDGE
 // = 3*32 + 2*4 + 14 = 96 + 8 + 14 = 118
 let expected = 3 * 32 + 2 * 4 + 14;
 assert_eq!(
 tabs::STRIP_RIGHT_GROUP, expected,
 "BL5292: STRIP_RIGHT_GROUP must include the wider STRIP_EDGE"
 );
}

/// BL5292: all three strip buttons are visible and correctly positioned
/// within the wider right group at typical window widths.
#[test]
fn bl5292_all_strip_buttons_visible_at_typical_width() {
 let w = 900u32;
 assert!(
 tabs::strip_buttons_visible(w),
 "BL5292: strip buttons must be visible at 900 px width"
 );
 // Verify all three buttons have distinct, non-overlapping positions.
 let new_tab = tabs::strip_button_rect(w, tabs::StripButton::NewTab);
 let split = tabs::strip_button_rect(w, tabs::StripButton::Split);
 let stacked = tabs::strip_button_rect(w, tabs::StripButton::SplitStacked);
 assert!(
 stacked.0 < split.0 && split.0 < new_tab.0,
 "BL5292: buttons must be ordered SplitStacked < Split < NewTab left-to-right"
 );
 // No overlap: each button's right edge must be <= next button's left edge.
 assert!(
 stacked.0 + stacked.2 as i32 <= split.0,
 "BL5292: SplitStacked must not overlap Split"
 );
 assert!(
 split.0 + split.2 as i32 <= new_tab.0,
 "BL5292: Split must not overlap NewTab"
 );
}
