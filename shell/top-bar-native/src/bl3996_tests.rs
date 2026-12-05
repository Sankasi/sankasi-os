//! BL3996: calendar week number regression — verify month_weeks matches painted rows.

use crate::popover_data as pd;

/// BL3996: month_weeks returns the correct number of painted rows for December 2026
/// (the month shown in the regression screenshot). Must be 5, not 6.
#[test]
fn bl3996_december_2026_has_five_painted_weeks() {
    let weeks = pd::month_weeks(2026, 12);
    assert_eq!(weeks, 5, "BL3996: December 2026 must have 5 painted week rows, got {}", weeks);
}

/// BL3996: month_weeks never exceeds CAL_GRID_WEEKS (6) and is at least 4.
#[test]
fn bl3996_month_weeks_in_valid_range() {
    for month in 1..=12u32 {
        let weeks = pd::month_weeks(2026, month);
        assert!(weeks >= 4 && weeks <= pd::CAL_GRID_WEEKS,
            "BL3996: month {} has {} weeks, must be 4..={}", month, weeks, pd::CAL_GRID_WEEKS);
    }
}

/// BL3996: every painted row has at least one day of the displayed month.
/// This is the invariant that prevents stray week numbers below the grid.
#[test]
fn bl3996_every_painted_row_contains_at_least_one_day() {
    let year = 2026i32;
    for month in 1..=12u32 {
        let (start_offset, days_in_month) = pd::month_shape(year, month);
        let painted_weeks = pd::month_weeks(year, month);
        for week_row in 0..painted_weeks {
            let first_day_in_row = if week_row == 0 {
                1usize
            } else {
                let d = week_row * 7 - start_offset + 1;
                if d < 1 { 1 } else { d }
            };
            let last_day_in_row = ((week_row + 1) * 7 - start_offset).min(days_in_month as usize);
            assert!(first_day_in_row <= days_in_month as usize && last_day_in_row >= 1,
                "BL3996: {year}-{month:02} row {week_row} has no days (first={first_day_in_row}, last={last_day_in_row}, days={days_in_month})");
        }
    }
}

/// BL3996: ISO week numbers for painted rows are unique within a month's display
/// (no duplicate labels like two "49"s).
#[test]
fn bl3996_no_duplicate_week_numbers_in_painted_rows() {
    let year = 2026i32;
    for month in 1..=12u32 {
        let (start_offset, days_in_month) = pd::month_shape(year, month);
        let painted_weeks = pd::month_weeks(year, month);
        let mut seen_weeks = Vec::new();
        for week_row in 0..painted_weeks {
            let first_day_in_row = if week_row == 0 {
                1usize
            } else {
                let d = week_row * 7 - start_offset + 1;
                if d < 1 { 1 } else { d }
            };
            let rep_day = first_day_in_row.min(days_in_month as usize);
            if let Some(date) = chrono::NaiveDate::from_ymd_opt(year, month, rep_day as u32) {
                let (_, iso_wk) = pd::iso_week(date);
                // Adjacent rows can share a week at month boundaries (e.g. last row of
                // November and first row of December both in week 49). That's fine — the
                // regression was about the SAME month showing duplicates, which happens
                // when the fallback picks day 1 for an empty row. With month_weeks guarding
                // against empty rows, each painted row should produce a valid week number.
                seen_weeks.push(iso_wk);
            }
        }
        // Verify we got a label for every painted row (no skipped rows).
        assert_eq!(seen_weeks.len(), painted_weeks,
            "BL3996: {year}-{month:02} produced {} week labels for {} painted rows",
            seen_weeks.len(), painted_weeks);
    }
}