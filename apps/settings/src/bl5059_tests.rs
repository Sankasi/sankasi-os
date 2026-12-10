//! BL5059: calm Settings page headers. The title row holds only the mark and the title; the pane's one-line description is its
//! own quiet line below the row, left-aligned with the title; every pane's first group starts at the same consistent y under the
//! header; and the row carries no duplicated controls (nothing but title, mark, the Learn more link and the sidebar toggle).
use crate::bl1583_tests::{baseline_row, ink_bbox, paint};
use crate::host::header;
use crate::panels::Panel;
use sankasi_toolkit::render::rgb_to_u32;
use sankasi_ui::theme::Theme;

const PAGES: [Panel; 5] = [Panel::Display, Panel::Network, Panel::Sound, Panel::Appearance, Panel::About];

/// The description hangs on its own line below the title row at a fixed drop, for all 5 pages.
#[test]
fn bl5059_description_is_its_own_calm_line_below_the_row_for_five_pages() {
    let theme = Theme::dark();
    let surf = rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    let row = crate::layout::ROW_H;
    let mut desc_bases = vec![];
    for panel in PAGES {
        let r = paint(panel, &theme, 1000, 1400);
        let head = header::of(panel);
        assert!(!head.description.is_empty(), "{panel:?} has a description");
        // the description sits at the fixed drop under the row, left-aligned with the title (band ends before the body at row+24)
        let desc_base = baseline_row(&r, header::TITLE_X, header::TITLE_X + 320, row, row + 16, surf);
        assert!(desc_base > row, "{panel:?}: the description hangs below the title row");
        assert!((row + header::DESCRIPTION_LINE_DROP - 2..=row + header::DESCRIPTION_LINE_DROP).contains(&desc_base),
            "{panel:?}: fixed drop below the row (got {desc_base})");
        desc_bases.push(desc_base);
    }
    assert!(desc_bases.windows(2).all(|b| b[0] == b[1]), "the description line is the same for every page: {desc_bases:?}");
}

/// The description starts at the title's left edge, never crowded onto the title baseline.
#[test]
fn bl5059_description_left_aligns_with_the_title_and_leaves_the_baseline_clear() {
    let theme = Theme::dark();
    let surf = rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    let row = crate::layout::ROW_H;
    for panel in PAGES {
        let r = paint(panel, &theme, 1000, 1400);
        let head = header::of(panel);
        let font = sankasi_toolkit::text::FontCache::with_weight(20.0, 600);
        let title_w = font.measure(&head.title).ceil() as i32;
        // no description ink on the title's baseline: the row right of the title is clean
        let after_title = header::TITLE_X + title_w + 4;
        assert!(ink_bbox(&r, after_title, after_title + 200, 0, row, surf).is_none(),
            "{panel:?}: no description crowded onto the title row right of the title");
        // the description's first ink column is the title's left edge (the same x, the shared content alignment);
        // the band ends before the pane body starts (row+24)
        let desc_box = ink_bbox(&r, header::CONTENT_X - 2, header::CONTENT_X + 400, row, row + 16, surf)
            .unwrap_or_else(|| panic!("{panel:?}: the description is drawn"));
        assert_eq!(desc_box.0, header::TITLE_X, "{panel:?}: the description starts at the title's left edge");
    }
}

/// Consistent spacing above the first group: no pane's body ink crowds the description line — every
/// page's first group starts at or below the same clearance under the header.
#[test]
fn bl5059_first_group_keeps_the_same_clearance_for_five_pages() {
    let theme = Theme::dark();
    let surf = rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    // the header's reserved band below the description line: the description's baseline sits DESCRIPTION_LINE_DROP
    // under the row (its ascenders reach ~row+2, its descenders ~row+drop+3); the first group keeps the gap under it.
    let scan_from = crate::layout::ROW_H + header::DESCRIPTION_LINE_DROP + 4;
    // the body's first group sits at 52 (the BL994 body origin), so the clearance band stops there
    let clear_to = 52;
    for panel in PAGES {
        let r = paint(panel, &theme, 1000, 1400);
        let early = (scan_from..clear_to)
            .find(|&yy| (header::CONTENT_X..960).any(|x| r.pixels()[(yy * r.size_px().0 as i32 + x) as usize] != surf));
        // the description line itself is allowed (title x range only); anything else in the band is a crowd
        assert!(early.is_none(), "{panel:?}: body ink at y={early:?} inside the header's reserved band (clear to {clear_to})");
    }
}
