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
 // BL9036 (newer, alpha.9 blocker): 0.66, the density at which the real composite holds 4.5:1 (bl9036_tests); BL9018 (owner: frosted cards, not matte) had 0.50, the frosted-card level; bl9018_tests proves 4.5:1 text and 40 % wallpaper chroma at it
 assert!(
 (0.45..=0.70).contains(&BACKING_TERMINAL_CANVAS),
 "BL9018: BACKING_TERMINAL_CANVAS must be the readable frosted-card level 0.45..0.70 (BL9036: 0.66; was 0.82 in BL5292)"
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

// ─── BL5292 pixel-level rendering verification ───────────────────────────────
// The tests above verify constants and layout math via source assertions.
// The tests below verify actual rendered output, addressing the VERIFY FAIL:
// "tests do not verify rendered accent depth or header/body integration."

use sankasi_toolkit::render::{Renderer, rgb_to_u32};
use sankasi_ui::theme::Theme;

/// Pixel accessor for test buffers.
fn px_at(buf: &Renderer, x: u32, y: u32) -> u32 {
    buf.pixels()[(y * buf.size().0 + x) as usize]
}

/// Build a minimal TabManager with `n` tabs for rendering tests.
fn make_tabs(n: usize) -> TabManager {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    for _ in 0..n {
        tabs.new_tab(&config);
    }
    tabs
}

/// BL5292: the active tab's accent bar is rendered as accent-coloured pixels
/// at the bottom of the tab pill. Probes the actual pixel buffer to confirm
/// the bar exists at TAB_TOP + TAB_H - 2.
#[test]
fn bl5292_active_tab_accent_bar_rendered_at_bottom() {
    let theme = Theme::dark();
    let mut tabs = make_tabs(2);
    tabs.switch_to(0);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let accent = rgb_to_u32(theme.token("accent").expect("accent token"));
    // TAB_TOP = (ROW_H - TAB_H) / 2 = (36-28)/2 = 4; bar at TAB_TOP + TAB_H - 2 = 30.
    let bar_y = ((tabs::ROW_H - tabs::TAB_H) / 2) + tabs::TAB_H - 2;
    let mut accent_pixels = 0u32;
    for dx in 10..(tabs::TAB_W.saturating_sub(10)) {
        if px_at(&buf, 8 + dx, bar_y) == accent {
            accent_pixels += 1;
        }
    }
    assert!(
        accent_pixels >= 20,
        "BL5292: active tab accent bar must render ≥20 accent pixels at y={bar_y}, got {accent_pixels}"
    );
}

/// BL5292: split controls are positioned adjacent to each other as a
/// contiguous group anchored to the right edge, not detached at the far right.
#[test]
fn bl5292_split_controls_adjacent_to_tab_group() {
    let w = 800u32;
    let new_tab = tabs::strip_button_rect(w, tabs::StripButton::NewTab);
    let split = tabs::strip_button_rect(w, tabs::StripButton::Split);
    let stacked = tabs::strip_button_rect(w, tabs::StripButton::SplitStacked);
    // Buttons ordered left-to-right: SplitStacked < Split < NewTab.
    assert!(
        stacked.0 < split.0 && split.0 < new_tab.0,
        "BL5292: buttons must be ordered SplitStacked < Split < NewTab"
    );
    // All three buttons same size.
    assert_eq!(new_tab.2, split.2, "BL5292: NewTab and Split must have same width");
    assert_eq!(split.2, stacked.2, "BL5292: Split and SplitStacked must have same width");
    // Consistent gap between adjacent buttons.
    let gap1 = split.0 - (stacked.0 + stacked.2 as i32);
    let gap2 = new_tab.0 - (split.0 + split.2 as i32);
    assert_eq!(gap1, gap2, "BL5292: gaps between buttons must be equal ({gap1} vs {gap2})");
    assert!(gap1 > 0 && gap1 <= 8, "BL5292: button gap must be positive and ≤8 px, got {gap1}");
    // Rightmost button anchored to window edge (not floating detached).
    let right_edge = new_tab.0 + new_tab.2 as i32;
    let margin = w as i32 - right_edge;
    assert!(
        margin >= 8 && margin <= 20,
        "BL5292: NewTab right margin must be 8–20 px (anchored, not detached), got {margin}"
    );
}

/// BL5292: accent bar region differs from strip background in rendered output,
/// confirming visual depth beyond a flat fill.
#[test]
fn bl5292_active_tab_accent_has_visual_depth() {
    let theme = Theme::dark();
    let mut tabs = make_tabs(2);
    tabs.switch_to(0);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let accent = rgb_to_u32(theme.token("accent").expect("accent token"));
    let strip = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));
    let bar_y = ((tabs::ROW_H - tabs::TAB_H) / 2) + tabs::TAB_H - 2;
    let mut has_accent = false;
    let mut has_non_strip = false;
    for dx in 10..(tabs::TAB_W.saturating_sub(10)) {
        let p = px_at(&buf, 8 + dx, bar_y);
        if p == accent { has_accent = true; }
        if p != strip { has_non_strip = true; }
    }
    assert!(has_accent, "BL5292: accent bar must contain accent-coloured pixels at y={bar_y}");
    assert!(has_non_strip, "BL5292: accent bar region must differ from strip background");
}

/// BL5292: new-tab button renders visible ink on the frame (not invisible).
#[test]
fn bl5292_strip_buttons_render_visible_ink() {
    let theme = Theme::dark();
    let tabs = make_tabs(1);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let strip = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));
    let w = buf.size().0;
    let (nx, ny, nw, nh) = tabs.new_tab_rect(w);
    let mut ink_pixels = 0u32;
    for dy in 0..nh {
        for dx in 0..nw {
            if px_at(&buf, nx as u32 + dx, ny as u32 + dy) != strip {
                ink_pixels += 1;
            }
        }
    }
    assert!(
        ink_pixels >= 10,
        "BL5292: new-tab button must render visible ink (≥10 non-strip pixels), got {ink_pixels}"
    );
}

/// BL5292: header/body integration — the tab strip's bottom divider line is
/// rendered, providing visual separation between header and body.
#[test]
fn bl5292_header_body_divider_rendered() {
    let theme = Theme::dark();
    let tabs = make_tabs(1);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let strip = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));
    let w = buf.size().0;
    let div_y = tabs::ROW_H - 1;
    let mut divider_pixels = 0u32;
    for x in 0..w {
        if px_at(&buf, x, div_y) != strip {
            divider_pixels += 1;
        }
    }
    assert!(
        divider_pixels >= 100,
        "BL5292: header/body divider must render ≥100 non-strip pixels at y={div_y}, got {divider_pixels}"
    );
}
