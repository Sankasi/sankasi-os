//! BL9341 (astra48/calendar-spacing): the Add event row sits 8 px under the last date row in every month: the six reserved week rows show
//! the adjacent months' days (no empty sixth row) and no band is left between the grid and the row.

use super::*;
use chrono::NaiveDate;
use tiny_skia::Pixmap;

fn render(now: NaiveDate, scale: f32) -> Pixmap {
    let pw = 320.0_f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new((pw * scale).ceil() as u32, (600.0 * scale).ceil() as u32).unwrap();
    draw_hover(&mut pm, &mut text, pw, now, 0, Some(now), &theme, &[], &[], None, scale);
    pm
}

fn ink_rows(pm: &Pixmap, x0: u32, x1: u32, y0: u32, y1: u32) -> Vec<u32> {
    (y0..y1.min(pm.height()))
        .filter(|&y| (x0..x1.min(pm.width())).any(|x| pm.pixel(x, y).is_some_and(|p| p.alpha() > 40)))
        .collect()
}

#[test]
fn bl9341_add_event_row_is_8px_under_the_last_date_row_in_geometry() {
    let last = pd::cal_cell_rect(320.0, pd::CAL_GRID_WEEKS * 7 - 1);
    let grid_top = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0;
    let rhythm = pd::calendar_rhythm(grid_top, 5);
    let add_top = rhythm.after_date + pd::CAL_QUICK_EVENT_GUTTER;
    let gap = add_top - (last.1 + last.3);
    assert!((gap - 8.0).abs() <= 1.0, "BL9341: last date row to Add event row is {gap} px, want 8 ± 1");
}

/// December 2026 and February 2026 need five and four week rows of their own; the reserved rows below are filled with the next month's
/// days, and the pixels show the Add event capsule 8 ± 1 px under the sixth row (the gap was 50 px in December, 78 in February 2026).
#[test]
fn bl9341_every_reserved_row_is_painted_and_the_capsule_follows_8px_under_it() {
    for now in [NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(), NaiveDate::from_ymd_opt(2026, 2, 10).unwrap()] {
        assert!(pd::month_weeks(now.year(), now.month()) < 6, "{now}: a month with an unused reserved row");
        let pm = render(now, 1.0);
        let last = pd::cal_cell_rect(320.0, pd::CAL_GRID_WEEKS * 7 - 1);
        let (row_top, row_bottom) = (last.1 as u32, (last.1 + last.3) as u32);
        // the sixth row has day figures in it (the next month's), across the grid's columns
        let first = pd::cal_cell_rect(320.0, pd::CAL_GRID_WEEKS * 7 - 7);
        assert!(!ink_rows(&pm, first.0 as u32, (last.0 + last.2) as u32, row_top, row_bottom).is_empty(),
            "BL9341 {now}: the sixth reserved row is painted, not empty");
        // the capsule: the first ink row under the grid in the middle of the popover, where no day figure sits
        let below = ink_rows(&pm, 150, 170, row_bottom, row_bottom + 40);
        let top = *below.first().expect("the Add event capsule under the grid");
        let gap = top as f32 - (last.1 + last.3);
        assert!((gap - 8.0).abs() <= 1.0, "BL9341 {now}: capsule top {top} is {gap} px under the last date row, want 8 ± 1");
    }
}

#[test]
fn bl9341_adjacent_days_use_the_disabled_ink_not_the_weekday_ink() {
    let theme = sankasi_ui::theme::Theme::dark();
    let src = include_str!("calendar_panel.rs");
    assert!(src.contains("theme.token(\"text_disabled\")"), "BL9341: adjacent-month days are drawn in text_disabled");
    assert!(theme.token("text_disabled").is_some(), "BL9341: the dark theme carries text_disabled");
}
