//! BL4143: calendar empty state uses headline typography instead of the old
//! title3 text_secondary treatment.
use crate::ui::*;
use chrono::NaiveDate;
use sankasi_appui::Fonts;
use sankasi_calendar::Store;
use sankasi_toolkit::render::{Renderer, rgb_to_u32};
use sankasi_ui::theme::Theme;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

fn ui() -> CalendarUi {
    CalendarUi::new(Store::new(), day(14), chrono::NaiveTime::from_hms_opt(10, 30, 0).unwrap())
}

/// BL4143: when search_results is empty, the search results panel must render
/// non-background content (headline text) in the centred region, not just the
/// old title3 muted text.
#[test]
fn bl4143_empty_search_state_renders_headline() {
    let theme = Theme::dark();
    let scale = 2.0f32;
    let (w, h) = (960u32, 720u32);
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));

    let mut ui = ui();
    ui.search_query = "nonexistent".into();
    ui.search_results.clear(); // ensure empty

    let mut fonts = Fonts::new();

    // Draw the search results panel (the empty-state branch is inside draw_search_results).
    ui.draw_search_results(&mut buf, &theme, &mut fonts, SIDEBAR_W, w as i32, h as i32);

    let bg = rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
    let (pw, ph) = buf.size_px();
    let pixels = buf.pixels();

    // The popover is drawn at x = SIDEBAR_W, y = TOOLBAR_H + 4.
    // Scan the centred region for non-bg pixels proving content was rendered.
    let pop_x = SIDEBAR_W as u32;
    let pop_y = (TOOLBAR_H + 4) as u32;
    let pop_w = w - pop_x;
    let pop_h = ph / 2; // upper half of the popover area

    let mut non_bg_count = 0u32;
    for y in pop_y..(pop_y + pop_h).min(ph) {
        for x in pop_x..(pop_x + pop_w).min(pw) {
            if pixels[(y * pw + x) as usize] != bg {
                non_bg_count += 1;
            }
        }
    }

    assert!(
        non_bg_count > 500,
        "BL4143: empty search state must render visible headline content \
         ({} non-bg pixels found, expected >500)",
        non_bg_count
    );
}

/// BL4143: verify the source code uses Headline role (not Title3) for the
/// empty-state message.
#[test]
fn bl4143_source_uses_headline_role() {
    let src = include_str!("ui.rs");
    // The empty-state block must use Headline typography role.
    assert!(
        src.contains("Role::Headline"),
        "BL4143: empty state must use Role::Headline, not Title3"
    );
    // Must NOT contain the old Title3 usage in the empty-state block.
    let empty_block_start = src.find("search_results.is_empty()").expect("must find empty check");
    let empty_block_end = src[empty_block_start..].find("return;").expect("must find return") + empty_block_start;
    let empty_block = &src[empty_block_start..empty_block_end];
    assert!(
        !empty_block.contains("Role::Title3"),
        "BL4143: empty state block must not use Role::Title3"
    );
}