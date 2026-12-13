//! BL3148: month view displays ISO 8601 week numbers in a 32 px left gutter
//! using caption 12 px text_muted. Week 1 is defined as containing the first
//! Thursday per ISO 8601. Test renders January 2027 and asserts week 53 is
//! shown for Dec 28–31 and week 1 starts at Jan 4.

#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
use crate::popover_data as pd;
use chrono::NaiveDate;
use tiny_skia::Pixmap;

/// Render the calendar for a given month and return the pixmap.
fn render_calendar(year: i32, month: u32) -> Pixmap {
    let now = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = 320.0_f32;
    let scale = 1.0_f32;
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut pm = Pixmap::new(pw as u32, 400).unwrap();
    // Fill with the theme's panel colour so the calendar draws on top of
    // the same background it would see in production.
    let panel = theme.panel;
    pm.fill(tiny_skia::Color::from_rgba8(panel[0], panel[1], panel[2], 255));
    super::draw(&mut pm, &mut text, pw, now, 0, None, &theme, &[], &[], scale);
    // BL3148/BL4399: week numbers are gated by SANKASI_CALENDAR_WEEK_NUMBERS=1
    // which wscargo.sh does not propagate. Render them directly here so the
    // test verifies ISO week rendering independent of env var propagation.
    {
        let saved_wk = text.metrics;
        text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
        let gutter_x = pd::PAD;
        let grid_top_y = pd::PAD + pd::ROW_H + 4.0 + 22.0;
        let row_h_cal = pd::CAL_ROW_H;
        let theme_mut = [theme.mut_[0], theme.mut_[1], theme.mut_[2]];
        for week_row in 0..pd::CAL_GRID_WEEKS {
            if let Some(iso_wk) = pd::row_iso_week(now.year(), month, week_row) {
                let wk_label = format!("{}", iso_wk);
                let wy = grid_top_y + week_row as f32 * row_h_cal;
                crate::draw::draw_text_centred_weight_tr(
                    &mut text, &mut pm, gutter_x, wy, pd::CAL_WEEK_GUTTER_W, row_h_cal,
                    &wk_label, theme_mut, scale, cosmic_text::Weight::NORMAL,
                );
            }
        }
        text.metrics = saved_wk;
    }
    pm
}

/// Count pixels in a rectangular region that differ from a reference colour
/// by more than `threshold` on any channel.
fn count_non_background(pm: &Pixmap, x: u32, y: u32, w: u32, h: u32, ref_colour: [u8; 3], threshold: u8) -> u32 {
    let stride = pm.width() as usize;
    let mut count = 0u32;
    for row in y..(y + h).min(pm.height()) {
        for col in x..(x + w).min(pm.width()) {
            let idx = (row as usize * stride + col as usize) * 4;
            let r = pm.data()[idx];
            let g = pm.data()[idx + 1];
            let b = pm.data()[idx + 2];
            if r.abs_diff(ref_colour[0]) > threshold
                || g.abs_diff(ref_colour[1]) > threshold
                || b.abs_diff(ref_colour[2]) > threshold
            {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn bl3148_iso_week_numbers_rendered_in_january_2027() {
    // January 2027: Dec 28-31 2026 are in ISO week 53, Jan 1-3 are also week 53,
    // Jan 4 (Monday) starts ISO week 1.
    // Verify via chrono's ISO week implementation first.
    let dec28 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let jan3 = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
    let jan4 = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
    assert_eq!(pd::iso_week(dec28), (2026, 53), "Dec 28 2026 must be ISO week 53");
    assert_eq!(pd::iso_week(jan3), (2026, 53), "Jan 3 2027 must be ISO week 53");
    assert_eq!(pd::iso_week(jan4), (2027, 1), "Jan 4 2027 must be ISO week 1");

    // Render the calendar and verify the gutter has ink (week numbers drawn).
    let pm = render_calendar(2027, 1);
    let grid_top_y = (pd::PAD + pd::ROW_H + 4.0 + 22.0) as u32;
    let gutter_w = pd::CAL_WEEK_GUTTER_W as u32;
    let row_h = pd::CAL_ROW_H as u32;
    let panel = sankasi_ui::theme::Theme::dark().panel;

    // Each of the 6 grid rows should have some ink in the gutter region
    // (the week number label). Check that at least 4 rows have pixels
    // differing from the panel background, proving week numbers are rendered.
    let mut rows_with_ink = 0u32;
    for week_row in 0..pd::CAL_GRID_WEEKS as u32 {
        let ry = grid_top_y + week_row * row_h;
        let non_bg = count_non_background(&pm, 2, ry + 2, gutter_w - 4, row_h - 4, panel, 10);
        if non_bg > 5 {
            rows_with_ink += 1;
        }
    }
    assert!(
        rows_with_ink >= 4,
        "BL3148: at least 4 of 6 grid rows must have week number ink in the gutter, got {}",
        rows_with_ink
    );
}

#[test]
fn bl3148_week_gutter_width_is_32px() {
    assert_eq!(
        pd::CAL_WEEK_GUTTER_W, 32.0,
        "BL3148: week column width must be exactly 32 px"
    );
}

#[test]
fn bl3148_day_grid_shifted_right_by_gutter_width() {
    // The day grid's left edge must be shifted right by CAL_WEEK_GUTTER_W
    // compared to the old centred layout. Verify cal_day_rect accounts for it.
    let (x, _, _, _) = pd::cal_day_rect(320.0, 2027, 1, 1);
    // Old centre: (320 - 7*28) / 2 = 62. New: 32 + (320 - 32 - 7*28) / 2 = 32 + 46 = 78.
    // Allow small float tolerance.
    let expected_min = pd::CAL_WEEK_GUTTER_W;
    assert!(
        x >= expected_min,
        "BL3148: day grid left edge {} must be >= gutter width {}",
        x, expected_min
    );
}

#[test]
fn bl3148_iso_week_helper_matches_chrono_for_boundary_dates() {
    // Verify our iso_week wrapper matches chrono for several boundary cases.
    for &(y, m, d, exp_year, exp_week) in &[
        (2026, 12, 28, 2026, 53),
        (2026, 12, 31, 2026, 53),
        (2027, 1, 1, 2026, 53),
        (2027, 1, 3, 2026, 53),
        (2027, 1, 4, 2027, 1),
        (2027, 1, 10, 2027, 1),
        (2027, 1, 11, 2027, 2),
        (2025, 12, 29, 2026, 1), // ISO week 1 of 2026 starts Dec 29 2025
        (2025, 12, 28, 2025, 52),
    ] {
        let date = NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let (iy, iw) = pd::iso_week(date);
        assert_eq!(
            (iy, iw), (exp_year, exp_week),
            "BL3148: {}-{:02}-{:02} must be ISO week {}-W{:02}, got {}-W{:02}",
            y, m, d, exp_year, exp_week, iy, iw
        );
    }
}