//! BL5150: calendar popover layout test — asserts no overlapping content regions
//! at 1x and 2x scale after the analog clock header was added (BL5144) and fixed.

use super::*;
use chrono::NaiveDate;
use tiny_skia::Pixmap;

/// Render the calendar popover at a given scale and return the pixmap.
fn render_calendar(scale: f32) -> Pixmap {
    let pw = 320.0_f32;
    let now = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    // Estimate height generously to avoid clipping.
    let ph = 600u32;
    let w = (pw * scale).ceil() as u32;
    let h = (ph as f32 * scale).ceil() as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    draw_hover(
        &mut pm, &mut text, pw, now, 0, Some(now), &theme, &[], &[], None, scale,
    );
    pm
}

/// Sample a horizontal band of pixels and return true if any non-background ink is found.
fn band_has_ink(pm: &Pixmap, y: u32, h: u32, threshold: u8) -> bool {
    let w = pm.width();
    for row in y..(y + h).min(pm.height()) {
        for col in 0..w {
            if let Some(px) = pm.pixel(col, row) {
                if px.alpha() > threshold {
                    return true;
                }
            }
        }
    }
    false
}

/// BL5150: the analog clock circle must not extend below the header boundary.
/// The clock is drawn centred vertically within the header; verify that pixels
/// in the left third (where the clock sits) below the header bottom are empty,
/// meaning the clock rim doesn't bleed into the weekday label zone.
#[test]
fn bl5150_analog_clock_does_not_bleed_below_header_at_1x_and_2x() {
    for &(scale, label) in &[(1.0_f32, "1x"), (2.0_f32, "2x")] {
        let pm = render_calendar(scale);
        let header_bottom = ((pd::PAD + pd::ROW_H + 4.0
            + pd::CAL_ANALOG_HEADER_H)
            * scale)
            .ceil() as u32;
        // Check only the left third of the popover (where the analog clock is drawn).
        // Weekday labels span the full width, so checking the full width would always
        // find ink. The clock occupies roughly the first 80px at 1x.
        let clock_zone_w = (80.0 * scale).ceil() as u32;
        let gap_band = 6u32;
        let mut has_bleed = false;
        for row in header_bottom..(header_bottom + gap_band).min(pm.height()) {
            for col in 0..clock_zone_w.min(pm.width()) {
                if let Some(px) = pm.pixel(col, row) {
                    if px.alpha() > 15 + sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA { // BL9003: the text shadow is not ink
                        has_bleed = true;
                        break;
                    }
                }
            }
            if has_bleed { break; }
        }
        assert!(
            !has_bleed,
            "{}: analog clock bleeds below header at y={} in left {}px zone",
            label, header_bottom, clock_zone_w
        );
    }
}

/// BL5150: the selected day renders as a white circle (macOS style), not a bar.
/// At 1x, sample the centre of a selected day cell and verify white-ish pixels are present.
#[test]
fn bl5150_selected_day_is_white_circle_not_bar() {
    let pm = render_calendar(1.0);
    // Day 10 is selected (now = Dec 10, selected = Some(now)).
    let (cx, cy, cw, ch) = pd::cal_day_rect(320.0, 2026, 12, 10);
    let centre_x = (cx + cw / 2.0).round() as u32;
    let centre_y = (cy + ch / 2.0).round() as u32;
    // The white circle should have high-alpha white-ish pixels near the centre.
    let mut found_white = false;
    for dy in 0..4u32 {
        for dx in 0..4u32 {
            if let Some(px) = pm.pixel(centre_x + dx - 2, centre_y + dy - 2) {
                if px.alpha() > 150 && px.red() > 200 && px.green() > 200 && px.blue() > 200 {
                    found_white = true;
                    break;
                }
            }
        }
        if found_white { break; }
    }
    assert!(found_white, "selected day centre should contain white circle pixels");
}

/// BL5150: the old date line below the grid is removed (now shown in the header).
/// Verify no duplicate full-date text appears below the grid by checking that the
/// region where the old date line lived has minimal ink.
#[test]
fn bl5150_no_duplicate_date_line_below_grid() {
    let pm = render_calendar(1.0);
    // BL9341: the six reserved rows are all painted (adjacent months' days) and the Add event row follows 8 px under them: the gutter
    // between is where a date line below the grid would show, and it stays empty.
    let grid_bottom = pd::PAD + pd::ROW_H + 4.0 + pd::CAL_ANALOG_HEADER_H + pd::CAL_DATE_ROW_H + 22.0
        + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H;
    let date_line_y = grid_bottom.ceil() as u32 + 1;
    let has_text = band_has_ink(&pm, date_line_y, pd::CAL_QUICK_EVENT_GUTTER as u32 - 2, 30 + sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA); // BL9003
    assert!(
        !has_text,
        "old date line region at y={} should be empty (date moved to header)",
        date_line_y
    );
}

/// BL5150 REOPENED: render the calendar popover at its actual computed height
/// and verify that no two content zones overlap vertically. Each zone is defined
/// by its logical Y range; we convert to physical pixels and assert strict
/// ordering (each zone starts at or after the previous zone ends).
#[test]
fn bl5150_no_vertical_overlap_at_real_popover_size_1x_and_2x() {
    for &(scale, label) in &[(1.0_f32, "1x"), (2.0_f32, "2x")] {
        let pw = 320.0_f32;
        let now = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let theme = sankasi_ui::theme::Theme::dark();
        let mut text = crate::text::TextRenderer::new(13.0);
        // Use the real computed popover height, not a generous estimate.
        let content = pd::PopupContent {
            cal_action: true,
            cal_events: 0,
            cal_clocks: 0,
            ..Default::default()
        };
        let ph = pd::calendar_height(&content);
        let w = (pw * scale).ceil() as u32;
        let h = ph; // already in physical pixels from calendar_height
        let mut pm = Pixmap::new(w, h).unwrap();
        draw_hover(
            &mut pm, &mut text, pw, now, 0, Some(now), &theme, &[], &[], None, scale,
        );

        // Define the expected vertical zones in logical pixels.
        // Nav row: PAD .. PAD + ROW_H
        let nav_top = pd::PAD;
        let nav_bot = pd::PAD + pd::ROW_H;
        // Analog clock header: nav_bot + 4 .. nav_bot + 4 + CAL_ANALOG_HEADER_H
        let analog_top = nav_bot + 4.0;
        let analog_bot = analog_top + pd::CAL_ANALOG_HEADER_H;
        // Weekday labels: analog_bot .. analog_bot + 22
        // BL9341: the date row (CAL_DATE_ROW_H) sits between the header and the weekday labels, as cal_day_rect places the grid; leaving it
        // out put this test's "gap" on the grid's fifth and sixth rows (empty in December only while the reserved rows were unpainted)
        let weekday_top = analog_bot + pd::CAL_DATE_ROW_H;
        let weekday_bot = weekday_top + 22.0;
        // Grid: weekday_bot .. weekday_bot + 6 * CAL_ROW_H
        let grid_top = weekday_bot;
        let grid_bot = grid_top + pd::CAL_GRID_WEEKS as f32 * pd::CAL_ROW_H;
        // After grid: SPACE_STEP gap, then date line (should be empty now),
        // then section gap, then UPCOMING EVENTS label.
        let rhythm = pd::calendar_rhythm(grid_top, pd::month_weeks(2026, 12));
        // BL9341: the Add event row is the next zone, CAL_QUICK_EVENT_GUTTER under the grid; the gap checked is that gutter
        let upcoming_top = rhythm.after_date + pd::CAL_QUICK_EVENT_GUTTER;

        // Assert strict vertical ordering: each zone starts >= previous zone end.
        assert!(
            analog_top >= nav_bot,
            "{}: analog header top ({}) must be >= nav bottom ({})",
            label, analog_top, nav_bot
        );
        assert!(
            weekday_top >= analog_bot,
            "{}: weekday top ({}) must be >= analog bottom ({})",
            label, weekday_top, analog_bot
        );
        assert!(
            grid_top >= weekday_bot,
            "{}: grid top ({}) must be >= weekday bottom ({})",
            label, grid_top, weekday_bot
        );
        assert!(
            upcoming_top >= grid_bot,
            "{}: UPCOMING EVENTS top ({}) must be >= grid bottom ({})",
            label, upcoming_top, grid_bot
        );

        // Verify the rendered pixmap has ink in the expected zones and no ink
        // bleeding between them. Check that the gap between grid bottom and
        // UPCOMING EVENTS is actually empty (no overlap).
        let gap_start = (grid_bot * scale).ceil() as u32;
        let gap_end = (upcoming_top * scale).floor() as u32;
        if gap_end > gap_start {
            let gap_has_ink = band_has_ink(&pm, gap_start, gap_end - gap_start, 20);
            assert!(
                !gap_has_ink,
                "{}: gap between grid and UPCOMING EVENTS (y={}-{}) should be empty",
                label, gap_start, gap_end
            );
        }
    }
}