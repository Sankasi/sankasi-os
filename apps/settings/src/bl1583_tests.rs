//! BL1583: the host owns the pane header (settings-host.md section 4): the same geometry for every pane, nothing of the host's
//! outside its four regions, and a pane that draws its own header fails the lint.
use crate::host::header;
use crate::panels::Panel;
use crate::state::{SettingsState, PANELS};
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

pub(crate) fn paint(panel: Panel, theme: &Theme, w: u32, h: u32) -> Renderer {
    crate::layout::set_unified(true);
    let mut state = SettingsState::new();
    state.set_active_panel(PANELS.iter().position(|p| p.label() == panel.label()).unwrap());
    let mut r = Renderer::new(w, h);
    let mut font = FontCache::new(13.0);
    let mut icons = crate::IconCache::new();
    let mut fm = sankasi_toolkit::focus::FocusManager::new();
    crate::paint_unified(&mut r, &mut Renderer::new(1, 1), theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
    crate::layout::set_unified(false);
    r
}

pub(crate) fn ink_bbox(r: &Renderer, x0: i32, x1: i32, y0: i32, y1: i32, bg: u32) -> Option<(i32, i32, i32, i32)> {
    let stride = r.size_px().0 as i32;
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for y in y0..y1 {
        for x in x0..x1 {
            if r.pixels()[(y * stride + x) as usize] != bg {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
                });
            }
        }
    }
    b
}

/// The row with the densest ink in a band, taken as the text baseline row (letters stand on it).
pub(crate) fn baseline_row(r: &Renderer, x0: i32, x1: i32, y0: i32, y1: i32, bg: u32) -> i32 {
    let stride = r.size_px().0 as i32;
    let dens: Vec<(i32, usize)> = (y0..y1)
        .map(|y| (y, (x0..x1).filter(|&x| r.pixels()[(y * stride + x) as usize] != bg).count()))
        .collect();
    let peak = dens.iter().map(|d| d.1).max().unwrap_or(0);
    dens.iter().rev().find(|d| d.1 * 2 >= peak && d.1 > 0).map(|d| d.0).unwrap_or(-1)
}

#[test]
fn bl1583_three_panes_have_one_header_geometry_and_no_host_chrome_outside_the_four_regions() {
    let theme = Theme::dark();
    let (w, h) = (1000u32, 2600u32);
    let panes = [Panel::Display, Panel::Sound, Panel::About];
    let mut marks = vec![];
    let mut baselines = vec![];
    for panel in panes {
        let r = paint(panel, &theme, w, h);
        let row = (0, crate::layout::ROW_H);
        let surf = theme.token("window").unwrap_or(theme.panel);
        let surf = rgb_to_u32(surf);
        // the mark: left of the title, 20 px square. BL1894 moved it from the gutter (x 244) to the content edge (x 272); the title follows it
        let mark = ink_bbox(&r, header::MARK_X - 2, header::TITLE_X - 2, row.0, row.1, surf).expect("the mark is drawn");
        marks.push(mark);
        assert_eq!((mark.2 - mark.0 + 1, mark.3 - mark.1 + 1), (20, 20), "{panel:?}: the mark is the 20 px enclosure");
        // BL5059: the title row holds only the mark and the title; the description is the calm line below the row
        let head = header::of(panel);
        assert!(!head.description.is_empty(), "{panel:?} supplies a one-line description");
        let font = FontCache::with_weight(20.0, 600);
        let title_w = font.measure(&head.title).ceil() as i32;
        let title_base = baseline_row(&r, header::TITLE_X, header::TITLE_X + title_w, 0, row.1, surf);
        assert!(title_base > 0, "{panel:?}: the title is drawn");
        // the description: its own line under the row, left-aligned with the title (band ends before the body at row+24)
        let desc_base = baseline_row(&r, header::TITLE_X, header::TITLE_X + 300, row.1, row.1 + 16, surf);
        assert!(desc_base > row.1, "{panel:?}: the description hangs below the title row");
        assert!((row.1 + header::DESCRIPTION_LINE_DROP - 2..=row.1 + header::DESCRIPTION_LINE_DROP).contains(&desc_base),
            "{panel:?}: the description sits the fixed drop under the row (got {desc_base})");
        baselines.push(desc_base);
        // the host has no footer: the bottom strip of the detail area and of the sidebar is the plain surface
        let stride = r.size_px().0 as i32;
        let bottom = h as i32 - 2;
        let detail_ref = r.pixels()[(bottom * stride + (w as i32 - 40)) as usize];
        for x in (260..(w as i32 - 20)).step_by(7) {
            assert_eq!(r.pixels()[(bottom * stride + x) as usize], detail_ref, "{panel:?}: host chrome at the bottom of the detail area x={x}");
        }
        // nothing else sits in the title row right of the title
        let after = header::TITLE_X + title_w + 12;
        // BL2069: the sidebar collapse control is the one other thing in the row, at its right end
        // BL3900: and the pane's "Learn more" link, which sits left of that control
        let right = crate::panels::settings_links::learn_more_rect(crate::learn_more_area_w(w), crate::layout::ROW_H as u32).0 as i32 + 240 - 2;
        assert!(ink_bbox(&r, after.min(w as i32 - 40).min(right), right, 0, row.1, surf).is_none() || after >= w as i32 - 48, "{panel:?}: stray chrome in the header row");
    }
    assert!(marks.windows(2).all(|m| m[0] == m[1]), "the mark stands in the same place for every pane: {marks:?}");
    assert!(baselines.windows(2).all(|b| b[0] == b[1]), "the header baseline is the same for every pane: {baselines:?}");
}

#[test]
fn bl1583_a_pane_that_draws_its_own_header_fails_the_lint() {
    use crate::lint::must_not::check;
    for src in [
        "fn draw_x() { draw_pane_header(buf, \"Mine\"); }",
        "fn draw_x() { sankasi_toolkit::text::with_semibold(20.0, |f| draw_text(buf, f, x, y, \"Mine\", fg)); }",
        "fn draw_x() { draw_page_title(buf, \"Mine\"); }",
    ] {
        let hits = check(src);
        assert!(hits.iter().any(|(r, _)| *r == "own-header"), "{src}: {hits:?}");
    }
}

#[test]
fn bl1583_every_builtin_pane_supplies_a_one_line_description() {
    for panel in PANELS.iter() {
        let h = header::of(*panel);
        assert!(!h.description.is_empty(), "{} has no description", h.title);
        assert!(!h.description.contains('\n') && h.description.len() < 64, "{}: one short line", h.title);
        assert!(!h.symbol.is_empty());
    }
}

/// BL1894: over every pane the header's mark starts at the content groups' left edge (not in the gutter beside the sidebar divider)
/// and sits the spacing scale's S1 below the top of the title row.
#[test]
fn bl1894_every_pane_header_mark_starts_at_the_content_edge_with_the_token_top_padding() {
    let theme = Theme::dark();
    let surf = rgb_to_u32(theme.token("window").unwrap_or(theme.panel));
    assert_eq!(header::MARK_X, header::CONTENT_X, "the mark is at the content edge");
    assert_eq!(header::TOP_PAD, sankasi_toolkit::spacing::S1 as i32, "top padding is the spacing token");
    for panel in PANELS.iter() {
        let r = paint(*panel, &theme, 1000, 1400);
        let mark = ink_bbox(&r, 241, header::TITLE_X - 2, 0, crate::layout::ROW_H, surf).unwrap_or_else(|| panic!("{panel:?}: the mark is drawn"));
        assert_eq!(mark.0, header::CONTENT_X, "{panel:?}: the mark's left edge is the content edge, not the gutter");
        assert_eq!(mark.1, header::TOP_PAD, "{panel:?}: the mark sits the spacing token below the row top");
        // the first group of the body starts at the same x: nothing of the body is left of the header's left edge
        let (stride, bottom) = (r.size_px().0 as i32, 1300);
        let body_left = (crate::layout::ROW_H + 4..bottom)
            .flat_map(|y| (241..header::CONTENT_X).map(move |x| (x, y)))
            .find(|&(x, y)| r.pixels()[(y * stride + x) as usize] != surf);
        assert!(body_left.is_none(), "{panel:?}: body ink left of the content edge at {body_left:?}");
    }
}
