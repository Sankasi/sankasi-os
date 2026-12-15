//! BL2412 (terminal/grouping, P1): Terminal split/new-tab controls grouped adjacent to the tab row.
//!
//! Split and new-tab buttons sit at the right end of the tab row itself, as 32 × 32
//! icon buttons with 4 px gap, matching traffic-light hit-target conventions.
//!
//! Test: verifies strip buttons are 32 × 32, vertically centred in the 28 px band,
//! positioned at the right edge with correct spacing, and that hit testing works
//! within the button bounds.

use crate::tabs::{self, StripButton};

const W: u32 = 900;
const BAR_H: u32 = 28;

/// BL2412: strip buttons are 32 × 32, not the old 28 × bar_height.
#[test]
fn bl2412_strip_buttons_are_22x22_icon_buttons() {
    for b in [StripButton::NewTab, StripButton::Split, StripButton::SplitStacked] {
        let (_x, _y, w, h) = tabs::strip_button_rect_in(W, b, BAR_H);
        assert_eq!(w, 32, "BL2412: {b:?} width must be 32 px (BL4406)");
        assert_eq!(h, 32, "BL2412: {b:?} height must be 32 px (BL4406)");
    }
}

/// BL2412: buttons are vertically centred within the bar band.
#[test]
fn bl2412_strip_buttons_vertically_centred_in_bar() {
    let expected_y = ((BAR_H as i32) - (tabs::STRIP_BTN as i32)) / 2;
    for b in [StripButton::NewTab, StripButton::Split, StripButton::SplitStacked] {
        let (_x, y, _w, _h) = tabs::strip_button_rect_in(W, b, BAR_H);
        assert_eq!(
            y, expected_y,
            "BL2412: {b:?} y-offset must centre 32 px button in {BAR_H} px bar"
        );
    }
}

/// BL2412: buttons are grouped at the right edge with consistent gap and edge margin.
/// BL9695 (pc5audit/terminal-chrome): gap increased from 4 to 8 px for distinct controls.
#[test]
fn bl2412_strip_buttons_grouped_at_right_edge_with_correct_spacing() {
    let btn = tabs::STRIP_BTN as i32;
    let gap = 8i32; // BL9695: increased from 4 for breathing room
    let edge = 14i32; // BL5292 (newer): STRIP_EDGE is 14 px

    let new = tabs::strip_button_rect_in(W, StripButton::NewTab, BAR_H);
    let split = tabs::strip_button_rect_in(W, StripButton::Split, BAR_H);
    let stacked = tabs::strip_button_rect_in(W, StripButton::SplitStacked, BAR_H);

    // NewTab is rightmost, ending edge px from the strip's right edge.
    assert_eq!(
        new.0 + btn + edge,
        W as i32,
        "BL2412: NewTab must end {edge} px from strip edge"
    );

    // Split is left of NewTab with gap px between them (via Find button).
    // BL9480: Find sits between NewTab and Split, so the gap is larger.
    let find_gap = new.0 - (split.0 + btn);
    assert!(
        find_gap >= gap,
        "BL2412: Split must be at least {gap} px left of NewTab (got {find_gap})"
    );

    // SplitStacked is left of Split with gap px between them.
    assert_eq!(
        split.0 - (stacked.0 + btn),
        gap,
        "BL2412: SplitStacked must be {gap} px left of Split"
    );
}

/// BL2412: all three buttons sit within the same horizontal band as the tabs.
/// BL4406: the band is the 36 px unified row (BL4108), where the 32 px targets fit.
#[test]
fn bl2412_strip_buttons_in_same_band_as_tabs() {
    let bar_h = tabs::tab_bar_h();
    // Buttons must be within the bar band (y >= 0, y + h <= bar_h).
    for b in [StripButton::NewTab, StripButton::Split, StripButton::SplitStacked] {
        let (_x, y, _w, h) = tabs::strip_button_rect_in(W, b, bar_h);
        assert!(
            y >= 0 && y + h as i32 <= bar_h as i32,
            "BL2412: {b:?} must fit within the {bar_h} px bar band, got y={y} h={h}"
        );
    }
}

/// BL2412: hit testing finds the correct button within its 32 × 32 bounds.
#[test]
fn bl2412_hit_testing_finds_buttons_within_bounds() {
    // BL4108: the new-tab button is not in this group any more (it follows the last tab)
    for b in [StripButton::Split, StripButton::SplitStacked] {
        let (bx, by, bw, bh) = tabs::strip_button_rect_in(W, b, BAR_H);
        // Centre of the button must hit it.
        let cx = bx as f64 + bw as f64 / 2.0;
        let cy = by as f64 + bh as f64 / 2.0;
        let hit = tabs::strip_button_hit(W, cx, cy);
        assert_eq!(hit, Some(b), "BL2412: centre of {b:?} must hit it");

        // Just outside the button must not hit it.
        let outside_x = (bx + bw as i32) as f64 + 1.0;
        let miss = tabs::strip_button_hit(W, outside_x, cy);
        assert_ne!(miss, Some(b), "BL2412: point right of {b:?} must not hit it");
    }
}

/// BL2412: STRIP_RIGHT_GROUP accounts for the button sizes and gaps.
/// BL9480: Find button added. BL9695: gap increased from 4 to 8 px.
#[test]
fn bl2412_strip_right_group_matches_button_layout() {
    // BL9695: 2*STRIP_BTN + FIND_BTN + NEW_TAB_SIZE + 3*STRIP_BTN_GAP(8) + STRIP_EDGE(14)
    let expected = 2 * tabs::STRIP_BTN + tabs::FIND_BTN + tabs::NEW_TAB_SIZE + 3 * 8 + 14;
    assert_eq!(
        tabs::STRIP_RIGHT_GROUP, expected,
        "BL2412: STRIP_RIGHT_GROUP must match current button layout = {expected}"
    );
}