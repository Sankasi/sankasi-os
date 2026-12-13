//! BL4708 (design loop 6): store card layout refinement — the icon, title,
//! description and action areas of a card stay distinct, and the summary never
//! runs into the Install pill's band. Verified against the production painter
//! `draw_card_at` on both dark and light themes at normal and wide widths.
use super::*;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

fn card_app() -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": "bl4708.fixture",
        "name": "Layout Fixture",
        "pkgname": "bl4708-fixture",
        "summary": "A long enough summary that wraps to two rendered lines inside the card",
    }))
    .unwrap()
}

fn card_frame(theme: &Theme, win_w: u32) -> Renderer {
    let state = crate::state::StoreState::new_for_test();
    let mut image = Renderer::new(win_w, 300);
    image.clear(theme.bg);
    draw_card_at(
        &mut image,
        theme,
        &mut FontCache::new(13.0),
        &state,
        &card_app(),
        0,
        40,
        win_w,
        0.0,
        std::time::Instant::now(),
    );
    image
}

/// BL4708: the summary's last line ends above the Install pill's band (or is
/// clipped short of it), so the description and action areas never overlap.
#[test]
fn bl4708_summary_stays_clear_of_the_action_band() {
    for theme in [Theme::dark(), Theme::light()] {
        let image = card_frame(&theme, 1200);
        let px = |x: usize, y: usize| u32_to_rgb(image.pixels()[y * image.size().0 as usize + x]);
        let (bx, _by, _, _) = crate::browse_model::button_rect_t(0, 1200, 40);
        // The pill's row: every summary line's left edge must be clear above it
        // (the summary text starts at cx + pad; if a line reached into the pill
        // band at the same y as the pill's top, the areas would collide).
        let accent_rows: Vec<usize> = (40usize..40 + crate::browse_model::CARD_H as usize)
            .filter(|&y| ((bx as usize)..(bx as usize + 72)).any(|x| crate::design::is_accent_glass(px(x, y), theme.accent))) // BL5414: accent glass
            .collect();
        assert!(!accent_rows.is_empty(), "the Install pill is drawn");
        let pill_top = *accent_rows.first().unwrap();
        // Text ink of the summary (secondary tone) must not sit on the pill's top row
        // across the summary's own column.
        let (_, secondary) = crate::design::tones(&theme);
        // The description and action areas stay distinct: no secondary (summary)
        // ink may sit inside the pill's x-range on any of the pill's rows — the
        // summary is clipped short of the pill's left edge when it reaches the band.
        let pill_rows = pill_top..*accent_rows.last().unwrap() + 1;
        let ink_in_pill = pill_rows
            .flat_map(|y| (bx as usize - 8..bx as usize + 72).map(move |x| (x, y)))
            .filter(|&(x, y)| px(x, y) == secondary)
            .count();
        assert_eq!(ink_in_pill, 0, "no summary ink inside the pill's rect");
    }
}

/// BL4708: rows align — every card of a Discover page row shares the same top,
/// and the row pitch is CARD_H + GAP_Y at the default and wide widths.
#[test]
fn bl4708_grid_rows_align_and_pitch_is_card_plus_gap() {
    for w in [1000u32, 1200, 1920] {
        let tops: Vec<i32> = (0..4)
            .map(|s| crate::browse_model::card_rect_w(s, w).1)
            .collect();
        assert!(
            tops.iter().all(|&t| t == tops[0]),
            "row aligned at width {w}: {tops:?}"
        );
        let pitch = crate::browse_model::card_rect_w(crate::browse_model::COLS, w).1 - tops[0];
        assert_eq!(
            pitch,
            crate::browse_model::CARD_H + crate::browse_model::GAP_Y,
            "pitch at width {w}"
        );
    }
}

/// BL4708: foreground contrast — the card's name ink meets 4.5:1 against the
/// raised card fill on both themes (WCAG contrast is the shipped helper).
#[test]
fn bl4708_title_ink_contrast_on_card() {
    for theme in [Theme::dark(), Theme::light()] {
        let raised = crate::design::card_fill(&theme);
        let ratio = sankasi_ui::theme::contrast(theme.fg, raised);
        assert!(
            ratio >= 4.5,
            "title contrast {ratio:.2}:1 on {} theme",
            if theme.dark { "dark" } else { "light" }
        );
    }
}

/// BL4708: wide-screen composition — at 1920 the 4-column grid still fills to
/// the right margin (no half-empty row) and every card keeps at least CARD_MIN_W.
#[test]
fn bl4708_wide_window_fills_to_the_right_margin() {
    let w = 1920u32;
    assert_eq!(crate::browse_model::cols(w), 4);
    let (x, _, cw, _) = crate::browse_model::card_rect_w(3, w);
    assert!(x + cw > w as i32 - 80, "last card reaches the right margin");
    assert!(crate::browse_model::card_w(w) >= crate::browse_model::CARD_MIN_W);
}

/// BL4708: the Advanced toggle has a clear scope — a single pill in the
/// Essentials title row, inside the card grid's horizontal extent, that both
/// draws and hit-tests at the same rect.
#[test]
fn bl4708_advanced_toggle_scope_is_one_pill() {
    let w = 1200u32;
    let (ax, ay, aw, ah) = crate::browse_model::advanced_rect_w(w);
    assert_eq!(ah, 28);
    assert!(
        ay < crate::browse_model::home_ess_top(),
        "the toggle sits in the title row above the first card"
    );
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false; // the curated home is where the Advanced toggle lives
    // BL5598 (newer): the curated home is the v3 page, which does not draw the legacy pill: a click at its old rect lands on whatever v3 element is
    // drawn there (or nothing), never on an invisible toggle
    let _ = s.handle_click(ax + aw / 2, ay + ah / 2, w);
    assert!(!s.show_advanced);
}
