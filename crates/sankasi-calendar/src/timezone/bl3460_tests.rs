//! BL3460: Calendar handles time-zone travel without event corruption.
//!
//! Contract:
//! - Changing system timezone shifts all-day event display to local date
//!   boundary correctly.
//! - Timed events retain absolute UTC instant and display in new local time.
//! - DST-aware recurrence rules (e.g., "every Monday 9 AM") compute next
//!   occurrence in target zone's wall clock.
//! - Timezone change reflected in Calendar UI within `fast` token (140 ms).

use super::*;
use crate::event::{End, Event, Freq, Occurrence, Recurrence};
use chrono::{NaiveDate, NaiveDateTime, Timelike};

fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
}

// ---------------------------------------------------------------------------
// TZ_REFRESH_MS constant
// ---------------------------------------------------------------------------

#[test]
fn bl3460_tz_refresh_is_fast_token_140ms() {
    assert_eq!(
        TZ_REFRESH_MS, 140,
        "BL3460: timezone-change UI refresh must use fast token (140 ms)"
    );
}

// ---------------------------------------------------------------------------
// All-day event date boundary across timezone changes
// ---------------------------------------------------------------------------

#[test]
fn bl3460_all_day_event_keeps_date_boundary_on_zone_change() {
    let start = dt(2026, 12, 1, 0, 0);
    let end = dt(2026, 12, 2, 0, 0);
    assert!(is_all_day(start, end));

    // Travel from UTC+0 to UTC+5: all-day event must stay on Dec 1.
    let (new_start, new_end) = convert_for_display(start, end, TzOffset::UTC, TzOffset::from_hours(5));
    assert_eq!(
        new_start.date(),
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        "BL3460: all-day event date must not shift on zone change"
    );
    assert_eq!(new_end.date(), NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
}

#[test]
fn bl3460_all_day_multiday_stable_across_zones() {
    let start = dt(2026, 12, 1, 0, 0);
    let end = dt(2026, 12, 5, 0, 0);
    assert!(is_all_day(start, end));

    let (new_start, new_end) =
        convert_for_display(start, end, TzOffset::from_hours(-8), TzOffset::from_hours(9));
    assert_eq!(new_start, start, "BL3460: multi-day all-day start must not shift");
    assert_eq!(new_end, end, "BL3460: multi-day all-day end must not shift");
}

// ---------------------------------------------------------------------------
// Timed events retain absolute UTC instant
// ---------------------------------------------------------------------------

#[test]
fn bl3460_timed_event_shifts_to_new_local_time() {
    // Event at 14:00 UTC+0 → should show 19:00 in UTC+5.
    let start = dt(2026, 12, 1, 14, 0);
    let end = dt(2026, 12, 1, 15, 0);
    let (new_start, new_end) = convert_for_display(start, end, TzOffset::UTC, TzOffset::from_hours(5));

    assert_eq!(new_start.hour(), 19, "BL3460: 14:00 UTC must display as 19:00 in UTC+5");
    assert_eq!(new_end.hour(), 20);
    assert_eq!(new_start.date(), start.date());
}

#[test]
fn bl3460_timed_event_negative_offset() {
    // Event at 14:00 UTC+0 → should show 09:00 in UTC-5.
    let start = dt(2026, 12, 1, 14, 0);
    let end = dt(2026, 12, 1, 15, 0);
    let (new_start, _) = convert_for_display(start, end, TzOffset::UTC, TzOffset::from_hours(-5));

    assert_eq!(new_start.hour(), 9, "BL3460: 14:00 UTC must display as 09:00 in UTC-5");
}

#[test]
fn bl3460_timed_event_utc_round_trip_preserves_instant() {
    let start = dt(2026, 6, 15, 14, 30);
    let end = dt(2026, 6, 15, 15, 30);
    let tz_a = TzOffset::from_hours(5);
    let tz_b = TzOffset::from_hours(-3);

    // Convert A→B→A: must round-trip exactly.
    let (b_start, b_end) = convert_for_display(start, end, tz_a, tz_b);
    let (a_start, a_end) = convert_for_display(b_start, b_end, tz_b, tz_a);
    assert_eq!(a_start, start, "BL3460: timed event must round-trip through zones");
    assert_eq!(a_end, end);
}

// ---------------------------------------------------------------------------
// DST-aware recurrence: next occurrence in target zone's wall clock
// ---------------------------------------------------------------------------

#[test]
fn bl3460_weekly_recurrence_next_occurrence_in_target_zone() {
    // "Every Monday 9 AM" starting Monday 2026-11-30 09:00.
    let base_start = dt(2026, 11, 30, 9, 0); // Monday
    let base_end = dt(2026, 11, 30, 10, 0);
    let recurrence = Recurrence::new(Freq::Weekly, End::Never);

    // After Sunday Dec 6 at midnight, next Monday is Dec 7.
    let after = dt(2026, 12, 6, 0, 0);
    let target_tz = TzOffset::from_hours(5);

    let (next_start, next_end) = next_occurrence_in_tz(
        base_start,
        base_end,
        &recurrence,
        after,
        target_tz,
    )
    .expect("BL3460: must find next weekly occurrence");

    // The next occurrence must be on Monday Dec 7 at 09:00 in the target zone.
    assert_eq!(
        next_start.date(),
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
        "BL3460: next weekly occurrence must be on the correct Monday"
    );
    assert_eq!(
        next_start.hour(),
        9,
        "BL3460: recurring 9 AM event must stay at 9 AM in target zone"
    );
    assert_eq!(next_end.hour(), 10, "BL3460: duration must be preserved");
}

#[test]
fn bl3460_daily_recurrence_across_dst_boundary() {
    // "Every day 9 AM" starting 2026-03-07 09:00 (just before US spring-forward).
    let base_start = dt(2026, 3, 7, 9, 0);
    let base_end = dt(2026, 3, 7, 10, 0);
    let recurrence = Recurrence::new(Freq::Daily, End::Never);

    // After March 8 (DST transition day in US), next occurrence should still
    // be 9 AM wall-clock in the target zone.
    let after = dt(2026, 3, 8, 0, 0);
    let target_tz = TzOffset::from_hours(-5); // EST (pre-DST offset for simplicity)

    let (next_start, _) = next_occurrence_in_tz(
        base_start,
        base_end,
        &recurrence,
        after,
        target_tz,
    )
    .expect("BL3460: must find next daily occurrence after DST boundary");

    assert_eq!(
        next_start.hour(),
        9,
        "BL3460: daily 9 AM recurrence must stay at 9 AM wall-clock across DST"
    );
    assert_eq!(
        next_start.date(),
        NaiveDate::from_ymd_opt(2026, 3, 8).unwrap(),
        "BL3460: next daily occurrence must be on the correct date"
    );
}

#[test]
fn bl3460_all_day_recurrence_keeps_date_in_target_zone() {
    // All-day weekly event starting Monday 2026-11-30.
    let base_start = dt(2026, 11, 30, 0, 0);
    let base_end = dt(2026, 12, 1, 0, 0);
    assert!(is_all_day(base_start, base_end));
    let recurrence = Recurrence::new(Freq::Weekly, End::Never);

    let after = dt(2026, 12, 6, 12, 0);
    let target_tz = TzOffset::from_hours(9);

    let (next_start, next_end) = next_occurrence_in_tz(
        base_start,
        base_end,
        &recurrence,
        after,
        target_tz,
    )
    .expect("BL3460: must find next all-day weekly occurrence");

    assert_eq!(
        next_start.date(),
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
        "BL3460: all-day weekly recurrence must land on correct Monday"
    );
    assert!(
        is_all_day(next_start, next_end),
        "BL3460: all-day recurrence must remain all-day in target zone"
    );
}

#[test]
fn bl3460_recurrence_with_count_limit() {
    // Weekly event with count=3: only 3 occurrences total.
    let base_start = dt(2026, 11, 30, 9, 0);
    let base_end = dt(2026, 11, 30, 10, 0);
    let recurrence = Recurrence::new(Freq::Weekly, End::Count(3));

    // After the 3rd occurrence (Dec 14), no more should exist.
    let after = dt(2026, 12, 14, 10, 0);
    let result = next_occurrence_in_tz(
        base_start,
        base_end,
        &recurrence,
        after,
        TzOffset::UTC,
    );
    assert!(
        result.is_none(),
        "BL3460: recurrence with count=3 must have no occurrence after the 3rd"
    );
}

// ---------------------------------------------------------------------------
// Batch occurrence conversion for display
// ---------------------------------------------------------------------------

#[test]
fn bl3460_convert_occurrences_shifts_timed_preserves_allday() {
    let old_tz = TzOffset::UTC;
    let new_tz = TzOffset::from_hours(5);

    let occurrences = vec![
        // Timed event: 14:00 UTC → 19:00 UTC+5.
        Occurrence {
            uid: "timed".into(),
            title: "Meeting".into(),
            start: dt(2026, 12, 1, 14, 0),
            end: dt(2026, 12, 1, 15, 0),
            location: String::new(),
            calendar: "Personal".into(),
            instance: dt(2026, 12, 1, 14, 0),
            changed: false,
            reminders: vec![],
        },
        // All-day event: must stay on same date.
        Occurrence {
            uid: "allday".into(),
            title: "Holiday".into(),
            start: dt(2026, 12, 1, 0, 0),
            end: dt(2026, 12, 2, 0, 0),
            location: String::new(),
            calendar: "Personal".into(),
            instance: dt(2026, 12, 1, 0, 0),
            changed: false,
            reminders: vec![],
        },
    ];

    let converted = convert_occurrences_for_display(&occurrences, old_tz, new_tz);

    // Timed event shifted.
    assert_eq!(converted[0].start.hour(), 19, "BL3460: timed occurrence must shift to new zone");
    assert_eq!(converted[0].end.hour(), 20);

    // All-day event unchanged.
    assert_eq!(
        converted[1].start, occurrences[1].start,
        "BL3460: all-day occurrence must not shift"
    );
    assert_eq!(converted[1].end, occurrences[1].end);
}

#[test]
fn bl3460_convert_occurrences_preserves_metadata() {
    let occ = Occurrence {
        uid: "uid-123".into(),
        title: "Standup".into(),
        start: dt(2026, 12, 1, 9, 0),
        end: dt(2026, 12, 1, 9, 30),
        location: "Room A".into(),
        calendar: "Work".into(),
        instance: dt(2026, 12, 1, 9, 0),
        changed: true,
        reminders: vec![15],
    };

    let converted = convert_occurrences_for_display(&[occ.clone()], TzOffset::UTC, TzOffset::from_hours(3));

    assert_eq!(converted[0].uid, "uid-123");
    assert_eq!(converted[0].title, "Standup");
    assert_eq!(converted[0].location, "Room A");
    assert_eq!(converted[0].calendar, "Work");
    assert_eq!(converted[0].changed, true);
    assert_eq!(converted[0].reminders, vec![15]);
}

// ---------------------------------------------------------------------------
// Integration: Event.occurrences + timezone conversion
// ---------------------------------------------------------------------------

#[test]
fn bl3460_event_occurrences_convert_correctly_on_zone_change() {
    let mut event = Event::new(
        "Weekly Standup",
        dt(2026, 11, 30, 9, 0),  // Monday 9 AM
        dt(2026, 11, 30, 9, 30),
    );
    event.recurrence = Some(Recurrence::new(Freq::Weekly, End::Never));

    // Get occurrences for the first two weeks in UTC.
    let from = dt(2026, 11, 30, 0, 0);
    let to = dt(2026, 12, 14, 0, 0);
    let occs = event.occurrences(from, to);
    assert_eq!(occs.len(), 2, "BL3460: two weekly occurrences in two weeks");

    // Convert to UTC+5: both must shift by +5 hours.
    let converted = convert_occurrences_for_display(&occs, TzOffset::UTC, TzOffset::from_hours(5));
    for (orig, conv) in occs.iter().zip(converted.iter()) {
        let expected_hour = (orig.start.hour() as i32 + 5) % 24;
        assert_eq!(
            conv.start.hour() as i32,
            expected_hour,
            "BL3460: occurrence at {} must shift to hour {}",
            orig.start.hour(),
            expected_hour
        );
    }
}