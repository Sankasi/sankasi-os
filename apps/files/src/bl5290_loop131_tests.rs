//! BL5290 (loop #131, review 2026-12-18-1413 item 09, 10-files 2/5: "The list is readable and
//! orderly. The toolbar's irregular search outline, unexplained blue circle and crowded utility
//! icons reduce polish. — Build one unified toolbar with a clean search field, useful breadcrumbs
//! and labeled tooltips for every action.").
//!
//! * one search treatment at every window width: the shared field (the search field's 22 px body with
//!   its magnifier and placeholder, a query drawn once) or the honest 32 px magnifier button — never
//!   the squashed third shape between them;
//! * every control the row registers answers `tooltip_at`, so no action is left unlabeled.

use crate::toolbar::{layout, NavState, Toolbar};

const PATH: &str = "/home/ciyora/Downloads";

fn draw(w: u32, tb: &Toolbar) -> (sankasi_toolkit::render::Renderer, [u8; 3]) {
    let theme = sankasi_toolkit::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let h = crate::layout::toolbar_h() as u32;
    let mut buf = sankasi_toolkit::render::Renderer::new(w.max(1), h.max(1));
    tb.draw_in_row(
        &mut buf, &theme, &mut font, 0, 0, w, PATH, "",
        NavState { back: true, forward: true, up: true },
        false, false, "Name", h as i32, false,
    );
    let band = crate::layout::band_bg(&theme);
    (buf, band)
}

/// The colour at (x, y).
fn px(buf: &sankasi_toolkit::render::Renderer, x: i32, y: i32) -> [u8; 3] {
    let (pw, _ph) = (buf.size().0 as i32, buf.size().1);
    let c = buf.pixels()[(y as u32 * pw as u32 + x as u32) as usize];
    [((c >> 16) & 0xff) as u8, ((c >> 8) & 0xff) as u8, (c & 0xff) as u8]
}

/// True when every pixel of the rectangle is within `tol` of its first pixel — one flat fill.
fn flat(buf: &sankasi_toolkit::render::Renderer, x0: i32, x1: i32, y0: i32, y1: i32, tol: u8) -> bool {
    let first = px(buf, x0, y0);
    (y0..y1).all(|y| (x0..x1).all(|x| px(buf, x, y).iter().zip(first).all(|(a, b)| a.abs_diff(b) <= tol)))
}

fn ink_count(buf: &sankasi_toolkit::render::Renderer, x0: i32, x1: i32, ink: [u8; 3], tol: u8) -> usize {
    let (pw, ph) = buf.size();
    let mut n = 0;
    for y in 0..ph {
        for x in x0.max(0)..x1.min(pw as i32) {
            let c = buf.pixels()[(y as u32 * pw as u32 + x as u32) as usize];
            let p = [((c >> 16) & 0xff) as u8, ((c >> 8) & 0xff) as u8, (c & 0xff) as u8];
            if p.iter().zip(ink).all(|(a, b)| a.abs_diff(b) <= tol) {
                n += 1;
            }
        }
    }
    n
}

/// One search treatment at every real window width (the toolbar spans the window, the sidebar aside).
/// The search is either the shared field (>= 140 px) or the honest icon button (<= 32 px); the
/// squashed widths between the two — loop #131's "irregular search outline", introduced by
/// 2d15ad1661 (loop #128) — are none of them.
#[test]
fn bl5290_loop131_search_is_one_treatment_at_every_window_width() {
    let sidebar = crate::layout::sidebar_w();
    let mut fields = 0;
    let mut icons = 0;
    for win in (520..=2400).step_by(8) {
        crate::layout::set_window_w(win);
        let s = layout(win - sidebar).search.1;
        if s >= 140 {
            fields += 1;
            continue;
        }
        assert!(s <= 32, "BL5290 loop131: search of {s} px at window {win} is neither the field nor the icon button");
        icons += 1;
    }
    assert!(fields > 0 && icons > 0, "BL5290 loop131: only {fields} field and {icons} icon widths seen");
    assert!(fields >= icons, "BL5290 loop131: the icon button shows at {icons} widths while the field shows at {fields}");
}

/// Painted, the search is exactly one shape: at a width the field shows, one flat fill across the
/// query zone above and below the text line (no second shape, no glyph struck twice) and the
/// placeholder in its own ink; at a width the icon button shows, the bare magnifier and nothing else.
#[test]
fn bl5290_loop131_painted_search_is_exactly_one_shape() {
    let theme = sankasi_toolkit::theme::Theme::dark();
    let sidebar = crate::layout::sidebar_w();
    let tb = Toolbar::new();
    let h = crate::layout::toolbar_h();
    let fh = sankasi_toolkit::fields::layout::field_h();
    let sy = (h - fh) / 2;

    let (mut field_w, mut icon_w) = (0u32, 0u32);
    for win in (520..=2400).step_by(8) {
        crate::layout::set_window_w(win);
        let s = layout(win - sidebar).search.1;
        if field_w == 0 && s >= 140 { field_w = win; }
        if icon_w == 0 && s > 0 && s <= 32 { icon_w = win; }
        if field_w > 0 && icon_w > 0 { break; }
    }
    assert!(field_w > 0 && icon_w > 0, "BL5290 loop131: the sweep found no {field_w}/{icon_w}");

    // the field
    crate::layout::set_window_w(field_w);
    let w = field_w - sidebar;
    let l = layout(w);
    let (buf, band) = draw(w, &tb);
    let (sx, sw) = (l.search.0, l.search.1);
    let face = px(&buf, sx + 6, sy + 2);
    assert!(face.iter().zip(band).all(|(a, b)| a.abs_diff(b) <= 30), "BL5290 loop131: the field body at window {field_w} is not a fill of the band family");
    let q0 = sx + 34;
    let q1 = sx + sw - 6;
    for (lo, hi, what) in [(sy + 4, sy + 6, "above"), (sy + fh - 6, sy + fh - 4, "below")] {
        assert!(
            flat(&buf, q0, q1, lo, hi, 2),
            "BL5290 loop131: the field at window {field_w} is not one flat fill {} its text line",
            what
        );
    }
    let ph_ink = sankasi_toolkit::fields::placeholder_ink(&theme, face);
    assert!(ink_count(&buf, sx, sx + sw, ph_ink, 24) > 30, "BL5290 loop131: the field at window {field_w} shows no placeholder");

    // the icon button: the band is the toolbar's own surface token
    crate::layout::set_window_w(icon_w);
    let w = icon_w - sidebar;
    let l = layout(w);
    let (buf, band) = draw(w, &tb);
    let ink = sankasi_toolkit::fields::placeholder_ink(&theme, band);
    let gs = 14i32.min(l.search.1.saturating_sub(4)).max(6);
    let gx = l.search.0 + (l.search.1 - gs) / 2;
    let inside = ink_count(&buf, gx, gx + gs + 1, ink, 24);
    let outside = ink_count(&buf, l.search.0, l.search.0 + l.search.1, ink, 24) - inside;
    assert!(inside > 10, "BL5290 loop131: the icon button at window {icon_w} paints no magnifier");
    assert_eq!(outside, 0, "BL5290 loop131: ink beside the magnifier at window {icon_w} — a squeezed field or stray text");
    let surface = theme.token("surface").unwrap_or(theme.bg); let _ = surface;

}

/// Every control the row registers has a label: at a 1280 px toolbar, the pointer's control across
/// the whole row is never without a tooltip.
#[test]
fn bl5290_loop131_every_control_has_a_label() {
    let tb = Toolbar::new();
    let w = 1280u32;
    crate::layout::set_window_w(w);
    let l = layout(w);
    let h = crate::layout::toolbar_h();
    let ranges: [(&str, (i32, i32)); 13] = [
        ("sidebar", l.sidebar_toggle), ("back", l.back), ("forward", l.forward), ("up", l.up),
        ("search", l.search), ("sort", l.sort), ("modes", l.modes), ("cycle", l.cycle),
        ("new folder", l.new_folder), ("columns", l.columns), ("view", l.view),
        ("overflow", l.overflow), ("view & sort", l.view_sort_overflow),
    ];
    let mut checked = 0;
    for (name, r) in ranges {
        if r.1 <= 0 { continue; }
        let tip = tb.tooltip_at(w, r.0 + r.1 / 2, h / 2, h, true);
        assert!(tip.is_some(), "BL5290 loop131: {name} has no label");
        assert!(!tip.unwrap().is_empty(), "BL5290 loop131: {name} has an empty label");
        checked += 1;
    }
    assert!(checked >= 8, "BL5290 loop131: only {checked} controls at a 1280 px toolbar");
}
