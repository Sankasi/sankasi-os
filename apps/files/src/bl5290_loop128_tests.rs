//! BL5290 (loop #128, review 2026-12-18-0434 item 06, 10-files 2/5: "The list is readable, but
//! the toolbar contains compressed or unexplained shapes"): the search no longer collapses to a
//! squashed stub — it is either a legible field (magnifier + placeholder) or an honest magnifier
//! icon button that opens the field over the path on click — and the right-hand cluster re-anchors
//! to the margin when the view pill takes the duplicated buttons, so Sort, the view-cycle button,
//! the pill and New Folder read as one group instead of floating shapes over a dead band.

use crate::toolbar::{layout, NavState, Toolbar};

fn draw(w: u32, tb: &Toolbar, query: &str) -> (sankasi_toolkit::render::Renderer, [u8; 3], [u8; 3]) {
    let theme = sankasi_toolkit::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let h = crate::layout::toolbar_h() as u32;
    let mut buf = sankasi_toolkit::render::Renderer::new(w.max(1), h.max(1));
    tb.draw_in_row(
        &mut buf, &theme, &mut font, 0, 0, w, "/home/ciyora", query,
        NavState { back: true, forward: true, up: true },
        false, false, "Name", h as i32, false,
    );
    let band = crate::layout::band_bg(&theme);
    (buf, band, theme.token("surface").unwrap_or(theme.bg))
}

/// Pixels within `tol` per channel of `ink` — text and glyph ink is anti-aliased, so few pixels
/// match exactly.
fn ink_count(buf: &sankasi_toolkit::render::Renderer, w: u32, x0: i32, x1: i32, ink: [u8; 3], tol: u8) -> usize {
    let (pw, ph) = buf.size();
    let mut n = 0;
    for y in 0..ph {
        for x in (x0.max(0))..x1.min(pw as i32) {
            let c = buf.pixels()[(y as u32 * pw + x as u32) as usize];
            let p = [((c >> 16) & 0xff) as u8, ((c >> 8) & 0xff) as u8, (c & 0xff) as u8];
            if p.iter().zip(ink).all(|(a, b)| a.abs_diff(b) <= tol) {
                n += 1;
            }
        }
    }
    let _ = w;
    n
}

/// The search is never a squashed stub at any width: it is absent, a legible field
/// (≥ 140 px: magnifier + "Search") or an honest icon button (≤ 32 px) — and every control
/// stays inside the row.
#[test]
fn bl5290_loop128_search_is_never_a_squashed_stub() {
    for w in (320..=1600).step_by(8) {
        crate::layout::set_window_w(w);
        let l = layout(w);
        let s = l.search.1;
        assert!(
            s == 0 || s >= 140 || s <= 32,
            "BL5290 loop128: squashed search of {s} px at toolbar width {w}"
        );
        for (name, r) in [
            ("path", &l.path), ("search", &l.search), ("sort", &l.sort),
            ("cycle", &l.cycle), ("modes", &l.modes), ("new_folder", &l.new_folder),
        ] {
            if r.1 > 0 {
                assert!(r.0 >= 0 && r.0 + r.1 <= w as i32, "BL5290 loop128: {name} out of the row at {w}");
            }
        }
    }
}

/// At the widths the capture showed the blob (a tight middle), the shipped draw path now paints a
/// legible field: the placeholder's ink is present inside the field rect.
#[test]
fn bl5290_loop128_tight_middle_paints_a_legible_field() {
    // A toolbar width whose middle is tight but not icon-small: the old code left a 32 px stub.
    let w = 800u32;
    crate::layout::set_window_w(w + 232);
    let l = layout(w);
    assert!(l.search.1 >= 140, "BL5290 loop128: the test needs a legible field, got {} px at {w}", l.search.1);
    let theme = sankasi_toolkit::theme::Theme::dark();
    let band = crate::layout::band_bg(&theme);
    let placeholder = sankasi_toolkit::fields::placeholder_ink(&theme, band);
    let tb = Toolbar::new();
    let (buf, _, _) = draw(w, &tb, "");
    let n = ink_count(&buf, w, l.search.0, l.search.0 + l.search.1, placeholder, 24);
    assert!(n > 30, "BL5290 loop128: no legible Search placeholder painted in the field at {w} (search={} path={} ink={})", l.search.1, l.path.1, n);
}

/// A middle too tight for the field paints the honest magnifier icon button — and nothing else:
/// the placeholder text is not squeezed beside a half-drawn glyph.
#[test]
fn bl5290_loop128_icon_search_is_a_bare_magnifier() {
    // Find a width in icon mode via the shipped layout.
    let mut icon_w = 0u32;
    for w in (440..=900).step_by(4) {
        crate::layout::set_window_w(w + 232);
        let l = layout(w);
        if l.search.1 > 0 && l.search.1 < 140 && l.path.1 >= 120 {
            icon_w = w;
            break;
        }
    }
    assert!(icon_w > 0, "BL5290 loop128: no icon-mode width found in 440..900");
    crate::layout::set_window_w(icon_w + 232);
    let l = layout(icon_w);
    let theme = sankasi_toolkit::theme::Theme::dark();
    let band = crate::layout::band_bg(&theme);
    let ink = sankasi_toolkit::fields::placeholder_ink(&theme, band);
    let tb = Toolbar::new();
    let (buf, _, _) = draw(icon_w, &tb, "");
    let gs = 14i32.min(l.search.1.saturating_sub(4)).max(6);
    let gx = l.search.0 + (l.search.1 - gs) / 2;
    let inside = ink_count(&buf, icon_w, gx, gx + gs + 1, ink, 24);
    let outside = ink_count(&buf, icon_w, l.search.0, l.search.0 + l.search.1, ink, 24) - inside;
    assert!(inside > 10, "BL5290 loop128: the magnifier is not painted in the icon button at {icon_w}");
    assert_eq!(outside, 0, "BL5290 loop128: ink outside the magnifier box at {icon_w} — a squeezed field or stray text");
}

/// Clicking the magnifier opens the field over the path: the expanded field takes the whole
/// middle (the path hides while typing), it is never the old 44 px stub.
#[test]
fn bl5290_loop128_opened_field_takes_the_middle() {
    let w = 600u32;
    crate::layout::set_window_w(w + 232);
    let closed = layout(w);
    let mut tb = Toolbar::new();
    tb.toggle_search();
    let opened = tb.control_layout(w);
    assert_eq!(opened.path.1, 0, "BL5290 loop128: the path must hide while the field is open");
    assert!(opened.search.1 >= 140, "BL5290 loop128: the opened field is {} px at {w} — still a stub", opened.search.1);
    assert_eq!(opened.search.0, closed.path.0, "BL5290 loop128: the opened field must start at the path's left edge");
    assert!(opened.search.0 + opened.search.1 <= closed.search.0 + closed.search.1 + 1,
        "BL5290 loop128: the opened field runs past the middle at {w}");
    // and the shipped draw path paints the opened field (no panic, query ink present)
    let theme = sankasi_toolkit::theme::Theme::dark();
    let band = crate::layout::band_bg(&theme);
    let text_ink = sankasi_toolkit::fields::placeholder_ink(&theme, band); // BL5290 loop #131: the field draws its own query
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let h = crate::layout::toolbar_h() as u32;
    let mut buf = sankasi_toolkit::render::Renderer::new(w.max(1), h.max(1));
    tb.draw_in_row(
        &mut buf, &theme, &mut font, 0, 0, w, "/home/ciyora", "loop",
        NavState::all_enabled(), false, false, "Name", h as i32, false,
    );
    let n = ink_count(&buf, w, opened.search.0, opened.search.0 + opened.search.1, text_ink, 24);
    assert!(n > 10, "BL5290 loop128: the opened field does not paint the query at {w} ({n} px of ink)");
}

/// Where the view pill shows, the right side is one anchored group: [pill][cycle][Sort][New
/// Folder] with the same token gap between neighbours and New Folder at the right margin — no
/// dead band for the accent square and the cycle glyph to float over.
#[test]
fn bl5290_loop128_pill_widths_anchor_the_right_cluster() {
    let sg = crate::layout::space(3);
    let s4 = crate::layout::space(4);
    let mut checked = 0;
    for w in (560..=1400).step_by(8) {
        crate::layout::set_window_w(w + 232);
        let l = layout(w);
        if l.modes.1 == 0 || l.cycle.1 == 0 || l.sort.1 == 0 || l.new_folder.1 == 0 {
            continue;
        }
        checked += 1;
        assert_eq!(l.new_folder.0 + l.new_folder.1 + s4, w as i32,
            "BL5290 loop128: New Folder is off the right margin at {w}");
        assert_eq!(l.sort.0 + l.sort.1 + sg, l.new_folder.0,
            "BL5290 loop128: Sort is not sg from New Folder at {w}");
        assert_eq!(l.cycle.0 + l.cycle.1, l.sort.0,
            "BL5290 loop128: the cycle button does not touch Sort at {w}");
        assert_eq!(l.modes.0 + l.modes.1 + sg, l.cycle.0,
            "BL5290 loop128: the pill is not sg from the cycle button at {w}");
        // and nothing in the group overlaps at any width (the 112 px sort label at ≥ 920 px):
        // left to right, [pill][cycle][Sort][New Folder].
        assert!(l.modes.0 + l.modes.1 <= l.cycle.0 && l.cycle.0 + l.cycle.1 <= l.sort.0
            && l.sort.0 + l.sort.1 <= l.new_folder.0,
            "BL5290 loop128: the right cluster overlaps at {w}");
    }
    assert!(checked >= 20, "BL5290 loop128: the sweep found only {checked} pill widths — the test proves nothing");
}

/// The search control is explained on hover like every other toolbar control.
#[test]
fn bl5290_loop128_search_tooltip() {
    let w = 900u32;
    crate::layout::set_window_w(w + 232);
    let l = layout(w);
    let tb = Toolbar::new();
    let h = crate::layout::toolbar_h() as i32;
    let x = l.search.0 + l.search.1 / 2;
    assert_eq!(tb.tooltip_at(w, x, h / 2, h, true), Some("Search"),
        "BL5290 loop128: the search button has no tooltip at {w}");
}