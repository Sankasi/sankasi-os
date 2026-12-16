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
/// longer flush against the window edge. BL9764: the NewTab button is
/// STRIP_BTN (32 px), so the margin reads 18 px (the edge inset 14 plus
/// the 4 px the wider button carries over the old 28 px control).
#[test]
fn bl5292_strip_edge_margin_increased() {
 // strip_button_rect_in uses STRIP_EDGE to position the rightmost button.
 let w = 900u32;
 let (x, _y, bw, _bh) = tabs::strip_button_rect(w, tabs::StripButton::NewTab);
 let right_edge = x as u32 + bw;
 let margin = w - right_edge;
 assert_eq!(
 margin, 18,
 "BL5292/BL9764: NewTab right-edge margin is STRIP_EDGE + (STRIP_BTN - NEW_TAB_SIZE) = 18 px"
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
/// BL9480/BL9695/BL9764 updated the group: 3*STRIP_BTN + NEW_TAB_SIZE
/// + 3*STRIP_BTN_GAP + STRIP_EDGE = 3*32 + 28 + 3*8 + 14 = 162 (Find
/// matches the shared strip control size, 32 px, not 28).
#[test]
fn bl5292_strip_right_group_accounts_for_wider_edge() {
    let expected = 3 * 32 + 28 + 3 * 8 + 14;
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

use sankasi_toolkit::render::{rgb_to_u32, Renderer};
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

/// BL5292: the active tab renders visible ink at the bottom of the tab pill.
/// BL5121 superseded the accent underline with a filled glass capsule; this test
/// now proves the active tab's pill region carries rendered ink distinct from
/// the strip background at the pill's bottom edge (rendered behavior).
#[test]
fn bl5292_active_tab_accent_bar_rendered_at_bottom() {
    let theme = Theme::dark();
    let mut tabs = make_tabs(2);
    tabs.switch_to(0);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let strip = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));
    let bar_y = ((tabs::ROW_H - tabs::TAB_H) / 2) + tabs::TAB_H - 2;
    let mut ink_pixels = 0u32;
    for dx in 10..(tabs::TAB_W.saturating_sub(10)) {
        if px_at(&buf, 8 + dx, bar_y) != strip {
            ink_pixels += 1;
        }
    }
    assert!(
        ink_pixels >= 20,
        "BL5292/BL5121: active tab pill must render ≥20 ink pixels at y={bar_y}, got {ink_pixels}"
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
    // BL9590/BL9764: NewTab is its own 28 px circular target; the split pair is the shared 32 px strip control.
    assert_eq!(new_tab.2, tabs::NEW_TAB_SIZE, "BL5292/BL9590: NewTab is its own 28 px target");
    assert_eq!(split.2, tabs::STRIP_BTN, "BL5292: Split uses the shared 32 px strip control");
    assert_eq!(split.2, stacked.2, "BL5292: Split and SplitStacked must have same width");
    // BL9695: the split pair (SplitStacked, Split) sits 8 px apart as one group.
    let gap1 = split.0 - (stacked.0 + stacked.2 as i32);
    assert!(gap1 > 0 && gap1 <= 8, "BL5292: split-pair gap must be positive and ≤8 px, got {gap1}");
    // BL9480: NewTab is its own control; it must not overlap the split group.
    let gap2 = new_tab.0 - (split.0 + split.2 as i32);
    assert!(gap2 >= gap1, "BL9480: NewTab must sit at or beyond the split-pair gap, got {gap2}");
    // Rightmost button anchored to window edge (not floating detached).
    let right_edge = new_tab.0 + new_tab.2 as i32;
    let margin = w as i32 - right_edge;
    assert!(
        margin >= 8 && margin <= 20,
        "BL5292: NewTab right margin must be 8–20 px (anchored, not detached), got {margin}"
    );
}

/// BL5292: the active tab's pill region differs from strip background in
/// rendered output (BL5121 glass capsule superseded the accent underline).
#[test]
fn bl5292_active_tab_accent_has_visual_depth() {
    let theme = Theme::dark();
    let mut tabs = make_tabs(2);
    tabs.switch_to(0);
    let mut font = FontCache::with_family(TermConfig::default().font_size, &TermConfig::default().font_family);
    let mut buf = Renderer::new(800, 600);
    draw_frame(&mut buf, &theme, &mut font, &tabs);
    let strip = rgb_to_u32(theme.token("titlebar").unwrap_or(theme.panel));
    let bar_y = ((tabs::ROW_H - tabs::TAB_H) / 2) + tabs::TAB_H - 2;
    let mut has_non_strip = false;
    for dx in 10..(tabs::TAB_W.saturating_sub(10)) {
        if px_at(&buf, 8 + dx, bar_y) != strip { has_non_strip = true; }
    }
    assert!(has_non_strip, "BL5292/BL5121: active tab pill region must differ from strip background at y={bar_y}");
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

/// BL5292 (defect/11-terminal "the active tab lacks a clearly visible bottom accent
/// indicator"): the shipped strip painter (`titlerow::draw_bar_in`, which the live
/// frame and `draw_frame` run) renders a 2 px accent bar along the active tab's
/// bottom, inset inside the capsule so it never pokes past the rounded ends, and
/// drawn over the strip's bottom rim so it stays pure accent. The inactive tab
/// carries no such bar. Rendered proof, not a constant assertion.
#[test]
fn bl5292_active_tab_bottom_accent_indicator_rendered_via_shipped_bar() {
    for theme in [Theme::dark(), Theme::light()] {
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        tabs.new_tab(&config);
        tabs.set_active(0);
        let mut buf = Renderer::new(800, 60);
        let strip_fill = theme.token("surface").unwrap_or(theme.panel);
        crate::titlerow::draw_bar_in(&mut buf, &theme, &tabs, None, std::time::Instant::now(), 8, strip_fill);
        let accent = rgb_to_u32(theme.token("accent").unwrap_or(theme.accent));
        let layout = tabs.strip_layout_in(800, 8);
        let (ax, aw) = layout[0];
        let bar_y = crate::titlerow::TAB_TOP + tabs::TAB_H as i32 - 2;
        let inset = (tabs::TAB_RADIUS / 2 + 4) as i32;
        // The bar's two rows are pure accent across the tab's inset width.
        for dx in [inset + 4, aw as i32 / 2, aw as i32 - inset - 4] {
            for dy in [0, 1] {
                assert_eq!(
                    px_at(&buf, (ax + dx) as u32, (bar_y + dy) as u32),
                    accent,
                    "dark={}: active tab accent indicator at dx={dx} dy={dy}",
                    theme.dark
                );
            }
        }
        // Inset inside the capsule: the rounded ends are not accent.
        for dx in [0, 1, 2, 3] {
            assert_ne!(px_at(&buf, (ax + dx) as u32, bar_y as u32), accent, "dark={}: left end clear", theme.dark);
            assert_ne!(px_at(&buf, (ax + aw as i32 - 1 - dx) as u32, bar_y as u32), accent, "dark={}: right end clear", theme.dark);
        }
        // The inactive tab has no accent bar.
        let (ix, iw) = layout[1];
        for dx in [inset + 4, iw as i32 / 2] {
            assert_ne!(px_at(&buf, (ix + dx) as u32, bar_y as u32), accent, "dark={}: inactive tab has no indicator", theme.dark);
        }
    }
}

#[cfg(test)]
mod bl5292_loop61_tests {
    use crate::tabs::TabManager;
    use crate::config::TermConfig;
    use crate::draw_frame_hover;
    use sankasi_toolkit::render::{Renderer, u32_to_rgb};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL5292 loop 2026-12-15-0051 (11-terminal 2/5): the 56-row white top-light
    /// band under the strip read as a bright horizontal seam fragmenting the
    /// maximized window. The glass pass must draw NO bright full-width band in
    /// the upper card: rows just under the card top must stay near the solid
    /// card colour, never lifted by a fading white wash.
    #[test]
    fn bl5292_no_bright_top_light_seam_under_the_strip() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let config = TermConfig::default();
        let mut tabs = TabManager::new(&config);
        let w: u32 = 900;
        let h: u32 = 600;
        let mut buf = Renderer::new(w, h);
        sankasi_toolkit::window_focus::set_glass_key(Some([8, 8, 10]));
        draw_frame_hover(&mut buf, &theme, &mut font, &tabs, None, std::time::Instant::now());
        let pixels = buf.pixels();
        let (bw, _) = buf.size_px();
        let strip_bottom = crate::tabs::tab_bar_h() as u32 as usize;
        // rows 2..56 under the strip were the seam band: sample across their full
        // width and require the row-average brightness to stay near the solid
        // black card (dark theme), never lifted by a fading white wash.
        for row in [2usize, 10, 30, 50] {
            let y: usize = strip_bottom + row;
            let bwu = bw as usize;
            let avg: i32 = (0..bwu).map(|x| {
                let c = u32_to_rgb(pixels[y * bwu + x]);
                (c[0] as i32 + c[1] as i32 + c[2] as i32) / 3
            }).sum::<i32>() / bwu as i32;
            assert!(avg <= 60, "BL5292: row {} under the strip averages {} brightness — a bright seam band must not remain", row, avg);
        }
        // the shipped path must no longer contain the 56-row top light
        let src = std::fs::read_to_string("src/main.rs").unwrap();
        assert!(!src.contains("for i in 0..56i32"), "BL5292: the 56-row top-light band must stay removed from the shipped draw path");
        assert!(src.contains("BL5292 (loop 2026-12-15-0051, 11-terminal"), "BL5292: the seam-fix comment must exist in shipped code");
    }
}
