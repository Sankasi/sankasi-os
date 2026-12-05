//! BL3313: Timezone-aware event display — events store UTC internally, convert on
//! display. All-day events remain on the correct date across timezone changes;
//! timed events shift to the new local time. Toast announces zone change with
//! instant feedback (80 ms) per look-and-feel.md §9.

use chrono::{FixedOffset, NaiveDate, NaiveDateTime, TimeZone as ChronoTimeZone, Utc};

/// BL3313: toast feedback duration for timezone change announcement per
/// look-and-feel.md §9 (`instant` token).
pub const TZ_TOAST_MS: u32 = 80;

/// A timezone offset in seconds east of UTC (e.g. +18000 for UTC+5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TzOffset(pub i32);

impl TzOffset {
    /// UTC+0.
    pub const UTC: Self = Self(0);

    /// Create from hours east of UTC (e.g. 5 for UTC+5, -3 for UTC-3).
    pub fn from_hours(hours: i32) -> Self {
        Self(hours * 3600)
    }

    /// The fixed chrono offset for this timezone.
    pub fn fixed_offset(self) -> FixedOffset {
        FixedOffset::east_opt(self.0).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
    }

    /// Human-readable name like "UTC+5" or "UTC-3".
    pub fn display_name(self) -> String {
        let total_secs = self.0;
        if total_secs == 0 {
            return "UTC".to_string();
        }
        let sign = if total_secs >= 0 { '+' } else { '-' };
        let abs = total_secs.unsigned_abs();
        let hours = abs / 3600;
        let minutes = (abs % 3600) / 60;
        if minutes == 0 {
            format!("UTC{}{}", sign, hours)
        } else {
            format!("UTC{}{}:{:02}", sign, hours, minutes)
        }
    }

    /// Read the current system timezone offset from `/etc/localtime` or `TZ` env.
    /// Falls back to UTC when detection fails.
    pub fn current_system() -> Self {
        // Try TZ environment variable first.
        if let Ok(tz) = std::env::var("TZ") {
            if let Some(offset) = parse_tz_env(&tz) {
                return offset;
            }
        }
        // Fall back to chrono::Local which reads /etc/localtime.
        let now = chrono::Local::now();
        Self(now.offset().local_minus_utc())
    }
}

/// Parse a TZ environment variable like "UTC+5" or "GMT-3" into an offset.
fn parse_tz_env(tz: &str) -> Option<TzOffset> {
    let tz = tz.trim();
    if tz.is_empty() || tz == "UTC" || tz == "GMT" {
        return Some(TzOffset::UTC);
    }
    // Handle "UTC+N", "UTC-N", "GMT+N", "GMT-N" formats.
    let rest = tz.strip_prefix("UTC").or_else(|| tz.strip_prefix("GMT"))?;
    if rest.is_empty() {
        return Some(TzOffset::UTC);
    }
    let (sign, num_str) = if let Some(s) = rest.strip_prefix('+') {
        (1, s)
    } else if let Some(s) = rest.strip_prefix('-') {
        (-1, s)
    } else {
        return None;
    };
    // Handle "H" or "H:MM" formats.
    let (hours, minutes) = if let Some((h, m)) = num_str.split_once(':') {
        (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?)
    } else {
        (num_str.parse::<i32>().ok()?, 0)
    };
    Some(TzOffset(sign * (hours * 3600 + minutes * 60)))
}

/// Convert a UTC naive datetime to local time in the given timezone.
pub fn utc_to_local(utc: NaiveDateTime, tz: TzOffset) -> NaiveDateTime {
    let offset = tz.fixed_offset();
    Utc.from_utc_datetime(&utc)
        .with_timezone(&offset)
        .naive_local()
}

/// Convert a local naive datetime (interpreted as being in `tz`) to UTC.
pub fn local_to_utc(local: NaiveDateTime, tz: TzOffset) -> NaiveDateTime {
    let offset = tz.fixed_offset();
    offset.from_local_datetime(&local)
        .single()
        .map(|dt| dt.with_timezone(&Utc).naive_utc())
        .unwrap_or(local)
}

/// BL3313: whether an event is all-day (starts at midnight and lasts exactly
/// one or more whole days). All-day events keep their date across timezone
/// changes; only timed events shift.
pub fn is_all_day(start: NaiveDateTime, end: NaiveDateTime) -> bool {
    if start.time() != chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap() {
        return false;
    }
    let duration = end.signed_duration_since(start);
    duration.num_seconds() > 0 && duration.num_seconds() % 86400 == 0
}

/// BL3313: convert an event's display times when the timezone changes.
/// All-day events keep their original date; timed events shift by the offset
/// difference. Returns `(new_start, new_end)` in the new timezone's local time.
pub fn convert_for_display(
    start: NaiveDateTime,
    end: NaiveDateTime,
    old_tz: TzOffset,
    new_tz: TzOffset,
) -> (NaiveDateTime, NaiveDateTime) {
    if is_all_day(start, end) {
        // All-day events stay on the same date regardless of timezone.
        (start, end)
    } else {
        // Timed events: interpret stored time as old_tz local, convert to new_tz local.
        let utc_start = local_to_utc(start, old_tz);
        let utc_end = local_to_utc(end, old_tz);
        (utc_to_local(utc_start, new_tz), utc_to_local(utc_end, new_tz))
    }
}

/// Format the toast message for a timezone change.
pub fn tz_change_toast(tz: TzOffset) -> String {
    format!("Timezone changed to {}", tz.display_name())
}

// ---------------------------------------------------------------------------
// BL3461: DST-aware local↔UTC conversion using chrono_tz
// ---------------------------------------------------------------------------

/// BL3461: result of converting a local wall-clock time to UTC in an
/// IANA timezone that observes DST.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DstLocalResult {
    /// The local time maps to exactly one UTC instant (normal case).
    Single(NaiveDateTime),
    /// Spring-forward gap: the local time does not exist. Contains the
    /// next valid local time (the instant the gap ends) as a NaiveDateTime
    /// so callers can shift events/alarms forward.
    Gap(NaiveDateTime),
    /// Fall-back ambiguity: the local time occurs twice. Contains both
    /// possible UTC instants (earlier first, later second).
    Ambiguous(NaiveDateTime, NaiveDateTime),
}

/// BL3461: convert a local wall-clock time to UTC using an IANA timezone,
/// correctly handling spring-forward gaps and fall-back ambiguities.
///
/// - **Gap** (spring forward): returns `DstLocalResult::Gap(next_valid_local)`
///   where `next_valid_local` is the first valid wall-clock time after the gap.
///   Callers should shift events/alarms to this time.
/// - **Ambiguous** (fall back): returns `DstLocalResult::Ambiguous(earlier_utc, later_utc)`.
///   For events, use the earlier occurrence; for alarms, fire at the earlier instant.
/// - **Single**: normal unambiguous mapping.
pub fn local_to_utc_dst(local: NaiveDateTime, tz: chrono_tz::Tz) -> DstLocalResult {
    use chrono::LocalResult;
    match tz.from_local_datetime(&local) {
        LocalResult::Single(dt) => DstLocalResult::Single(dt.naive_utc()),
        LocalResult::None => {
            // Spring-forward gap: find the next valid wall-clock time after
            // the gap. Search forward from the input time in 1-minute steps
            // until we find a valid local time. Gaps are typically 1 hour,
            // so this converges quickly.
            let mut candidate = local;
            let limit = local + chrono::Duration::hours(2);
            while candidate < limit {
                if let LocalResult::Single(_) | LocalResult::Ambiguous(_, _) =
                    tz.from_local_datetime(&candidate)
                {
                    return DstLocalResult::Gap(candidate);
                }
                candidate += chrono::Duration::seconds(1);
            }
            // Fallback: should never reach here for real IANA zones.
            DstLocalResult::Gap(local + chrono::Duration::hours(1))
        }
        LocalResult::Ambiguous(earlier, later) => {
            DstLocalResult::Ambiguous(earlier.naive_utc(), later.naive_utc())
        }
    }
}

/// BL3461: resolve a local wall-clock time to a single UTC instant for
/// event storage. Gaps shift forward to the next valid instant; ambiguous
/// times pick the earlier occurrence (standard convention for "first 1:30 AM").
pub fn local_to_utc_resolved(local: NaiveDateTime, tz: chrono_tz::Tz) -> NaiveDateTime {
    use chrono::TimeZone as _;
    match local_to_utc_dst(local, tz) {
        DstLocalResult::Single(utc) => utc,
        DstLocalResult::Gap(next_valid_local) => {
            // The gap resolver found the next valid wall-clock time.
            // Convert it to UTC via chrono_tz (will be Single now).
            tz.from_local_datetime(&next_valid_local)
                .single()
                .map(|dt| dt.naive_utc())
                .unwrap_or(next_valid_local)
        }
        DstLocalResult::Ambiguous(earlier_utc, _later_utc) => earlier_utc,
    }
}

/// BL3461: resolve a local wall-clock time for alarm firing. Gaps shift
/// forward to the next valid instant; ambiguous times fire at the earlier
/// occurrence so the alarm is never missed.
pub fn alarm_fire_time(local: NaiveDateTime, tz: chrono_tz::Tz) -> NaiveDateTime {
    local_to_utc_resolved(local, tz)
}

impl DstLocalResult {
    /// Extract the single UTC instant, or `None` for gap/ambiguous results.
    pub fn single_utc(self) -> Option<NaiveDateTime> {
        match self {
            DstLocalResult::Single(utc) => Some(utc),
            _ => None,
        }
    }

    /// Whether this result represents a spring-forward gap.
    pub fn is_gap(self) -> bool {
        matches!(self, DstLocalResult::Gap(_))
    }

    /// Whether this result represents a fall-back ambiguity.
    pub fn is_ambiguous(self) -> bool {
        matches!(self, DstLocalResult::Ambiguous(_, _))
    }
}

// ---------------------------------------------------------------------------
// BL3460: DST-aware recurrence and timezone travel
// ---------------------------------------------------------------------------

/// BL3460: duration for timezone-change UI refresh per look-and-feel.md §9
/// (`fast` token = 140 ms).
pub const TZ_REFRESH_MS: u32 = 140;

/// BL3460: compute the next occurrence of a recurring event after `after`
/// in the target timezone's wall clock. Recurrence rules like "every Monday
/// 9 AM" are evaluated in the target zone so that DST transitions don't
/// shift the wall-clock time. All-day events keep their date boundary.
///
/// Returns `None` when no future occurrence exists (series ended).
pub fn next_occurrence_in_tz(
    base_start: NaiveDateTime,
    base_end: NaiveDateTime,
    recurrence: &crate::event::Recurrence,
    after: NaiveDateTime,
    target_tz: TzOffset,
) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let dur = base_end.signed_duration_since(base_start);
    if is_all_day(base_start, base_end) {
        // All-day events: find next occurrence by date, keep date boundary.
        for occ_start in recurrence.starts(base_start) {
            if occ_start.date() > after.date() || (occ_start.date() == after.date() && occ_start > after) {
                return Some((occ_start, occ_start + dur));
            }
        }
        None
    } else {
        // Timed events: recurrence produces floating wall-clock times per
        // RFC 5545. "Every Monday 9 AM" means 9 AM in whatever zone you're
        // in, so we use the recurrence output directly as the target-zone
        // local time without any UTC conversion.
        let _ = target_tz; // wall-clock semantics: zone doesn't shift the time
        for occ_start in recurrence.starts(base_start) {
            if occ_start > after {
                return Some((occ_start, occ_start + dur));
            }
        }
        None
    }
}

/// BL3460: convert all occurrences of an event into a target timezone for
/// display. All-day events keep their date; timed events shift to the new
/// local time while preserving the absolute UTC instant.
pub fn convert_occurrences_for_display(
    occurrences: &[crate::event::Occurrence],
    old_tz: TzOffset,
    new_tz: TzOffset,
) -> Vec<crate::event::Occurrence> {
    occurrences
        .iter()
        .map(|occ| {
            let (new_start, new_end) =
                convert_for_display(occ.start, occ.end, old_tz, new_tz);
            crate::event::Occurrence {
                start: new_start,
                end: new_end,
                ..occ.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod bl3313_tests {
    use super::*;
    use chrono::{NaiveDate, Timelike};

    fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
    }

    /// BL3313: timed event at 14:00 UTC+0 shows 19:00 in UTC+5.
    #[test]
    fn bl3313_timed_event_shifts_on_zone_change() {
        let start = dt(2026, 11, 30, 14, 0);
        let end = dt(2026, 11, 30, 15, 0);
        let old = TzOffset::UTC;
        let new = TzOffset::from_hours(5);
        let (new_start, new_end) = convert_for_display(start, end, old, new);
        assert_eq!(new_start.hour(), 19, "BL3313: 14:00 UTC+0 must show 19:00 in UTC+5");
        assert_eq!(new_end.hour(), 20, "BL3313: 15:00 UTC+0 must show 20:00 in UTC+5");
        assert_eq!(new_start.date(), start.date());
    }

    /// BL3313: all-day event date unchanged across timezone switch.
    #[test]
    fn bl3313_all_day_event_date_unchanged_across_zones() {
        let start = dt(2026, 11, 30, 0, 0);
        let end = dt(2026, 12, 1, 0, 0);
        assert!(is_all_day(start, end), "BL3313: midnight-to-midnight must be all-day");
        let old = TzOffset::UTC;
        let new = TzOffset::from_hours(5);
        let (new_start, new_end) = convert_for_display(start, end, old, new);
        assert_eq!(new_start, start, "BL3313: all-day start date must not change");
        assert_eq!(new_end, end, "BL3313: all-day end date must not change");
    }

    /// BL3313: multi-day all-day event stays stable across zones.
    #[test]
    fn bl3313_multiday_all_day_stable() {
        let start = dt(2026, 11, 30, 0, 0);
        let end = dt(2026, 12, 3, 0, 0);
        assert!(is_all_day(start, end));
        let (_, new_end) = convert_for_display(start, end, TzOffset::from_hours(-8), TzOffset::from_hours(9));
        assert_eq!(new_end, end, "BL3313: multi-day all-day end must not shift");
    }

    /// BL3313: non-midnight start is not all-day.
    #[test]
    fn bl3313_non_midnight_not_all_day() {
        let start = dt(2026, 11, 30, 9, 0);
        let end = dt(2026, 12, 1, 9, 0);
        assert!(!is_all_day(start, end), "BL3313: 09:00-to-09:00 must not be all-day");
    }

    /// BL3313: zero-duration midnight event is not all-day.
    #[test]
    fn bl3313_zero_duration_not_all_day() {
        let start = dt(2026, 11, 30, 0, 0);
        assert!(!is_all_day(start, start), "BL3313: zero duration must not be all-day");
    }

    /// BL3313: UTC round-trip preserves instant.
    #[test]
    fn bl3313_utc_round_trip() {
        let local = dt(2026, 6, 15, 14, 30);
        let tz = TzOffset::from_hours(5);
        let utc = local_to_utc(local, tz);
        let back = utc_to_local(utc, tz);
        assert_eq!(back, local, "BL3313: local→UTC→local must round-trip");
    }

    /// BL3313: negative offset conversion works correctly.
    #[test]
    fn bl3313_negative_offset_conversion() {
        let start = dt(2026, 11, 30, 14, 0);
        let end = dt(2026, 11, 30, 15, 0);
        let old = TzOffset::UTC;
        let new = TzOffset::from_hours(-5);
        let (new_start, _) = convert_for_display(start, end, old, new);
        assert_eq!(new_start.hour(), 9, "BL3313: 14:00 UTC must show 09:00 in UTC-5");
    }

    /// BL3313: toast message includes timezone name.
    #[test]
    fn bl3313_toast_message_format() {
        let msg = tz_change_toast(TzOffset::from_hours(5));
        assert_eq!(msg, "Timezone changed to UTC+5", "BL3313: toast must include zone name");
        let msg_utc = tz_change_toast(TzOffset::UTC);
        assert_eq!(msg_utc, "Timezone changed to UTC");
    }

    /// BL3313: toast feedback duration is 80 ms per look-and-feel.md §9.
    #[test]
    fn bl3313_toast_duration_is_80ms() {
        assert_eq!(TZ_TOAST_MS, 80, "BL3313: toast must use instant token (80 ms)");
    }

    /// BL3313: display_name formats half-hour offsets correctly.
    #[test]
    fn bl3313_display_name_half_hour_offset() {
        let tz = TzOffset(5 * 3600 + 30 * 60);
        assert_eq!(tz.display_name(), "UTC+5:30", "BL3313: half-hour offset must format correctly");
    }

    /// BL3313: parse_tz_env handles common TZ formats.
    #[test]
    fn bl3313_parse_tz_env_formats() {
        assert_eq!(parse_tz_env("UTC"), Some(TzOffset::UTC));
        assert_eq!(parse_tz_env("UTC+5"), Some(TzOffset::from_hours(5)));
        assert_eq!(parse_tz_env("UTC-3"), Some(TzOffset::from_hours(-3)));
        assert_eq!(parse_tz_env("GMT+5:30"), Some(TzOffset(5 * 3600 + 30 * 60)));
        assert_eq!(parse_tz_env(""), Some(TzOffset::UTC));
        assert_eq!(parse_tz_env("America/New_York"), None);
    }

    /// BL3313: converting same-zone produces identical times.
    #[test]
    fn bl3313_same_zone_no_change() {
        let start = dt(2026, 11, 30, 14, 0);
        let end = dt(2026, 11, 30, 15, 0);
        let tz = TzOffset::from_hours(3);
        let (new_start, new_end) = convert_for_display(start, end, tz, tz);
        assert_eq!(new_start, start, "BL3313: same-zone conversion must be identity");
        assert_eq!(new_end, end);
    }
// -------------------------------------------------------------------
    // BL3461: DST spring-forward and fall-back correctness
    // -------------------------------------------------------------------

    /// BL3461: event at 2:30 AM on US spring-forward day (2026-03-08, clocks
    /// jump 2:00→3:00) shifts forward to 3:00 AM without duplication.
    #[test]
    fn bl3461_spring_forward_event_shifts_to_3am() {
        use chrono::TimeZone as _;
        use chrono_tz::America::New_York;
        // 2:30 AM does not exist on 2026-03-08 in America/New_York.
        let local = dt(2026, 3, 8, 2, 30);
        let result = local_to_utc_dst(local, New_York);
        assert!(result.is_gap(), "BL3461: 2:30 AM spring-forward must be a gap");
        // Resolved time must be 3:00 AM (the next valid instant).
        let resolved_utc = local_to_utc_resolved(local, New_York);
        let back = New_York.from_utc_datetime(&resolved_utc).naive_local();
        assert_eq!(back.hour(), 3, "BL3461: spring-forward event must shift to 3 AM");
        assert_eq!(back.minute(), 0, "BL3461: shifted event must be at :00");
    }

    /// BL3461: event at 1:30 AM on US fall-back day (2026-11-01, clocks
    /// repeat 1:00–2:00) resolves to the earlier occurrence with correct UTC.
    #[test]
    fn bl3461_fall_back_event_picks_earlier_occurrence() {
        use chrono_tz::America::New_York;
        // 1:30 AM occurs twice on 2026-11-01 in America/New_York.
        let local = dt(2026, 11, 1, 1, 30);
        let result = local_to_utc_dst(local, New_York);
        assert!(result.is_ambiguous(), "BL3461: 1:30 AM fall-back must be ambiguous");
        if let DstLocalResult::Ambiguous(earlier_utc, later_utc) = result {
            assert!(
                earlier_utc < later_utc,
                "BL3461: earlier UTC must precede later UTC"
            );
            // The resolved time must use the earlier occurrence.
            let resolved = local_to_utc_resolved(local, New_York);
            assert_eq!(resolved, earlier_utc, "BL3461: must pick earlier UTC for fall-back");
        }
    }

    /// BL3461: alarm set for 2:30 AM on spring-forward day fires at 3:00 AM
    /// (the next valid instant after the gap).
    #[test]
    fn bl3461_alarm_spring_forward_fires_at_next_valid() {
        use chrono::TimeZone as _;
        use chrono_tz::America::New_York;
        let alarm_local = dt(2026, 3, 8, 2, 30);
        let fire_utc = alarm_fire_time(alarm_local, New_York);
        // Convert back to local via chrono_tz to verify it lands at 3:00 AM EDT.
        let fire_local = New_York.from_utc_datetime(&fire_utc).naive_local();
        assert_eq!(fire_local.hour(), 3, "BL3461: alarm must fire at 3 AM after spring-forward gap");
        assert_eq!(fire_local.minute(), 0, "BL3461: alarm fire minute must be :00");
    }

    /// BL3461: normal (non-DST) local-to-UTC conversion returns Single.
    #[test]
    fn bl3461_normal_time_is_single() {
        use chrono_tz::America::New_York;
        let local = dt(2026, 6, 15, 14, 0); // mid-June, no DST boundary
        let result = local_to_utc_dst(local, New_York);
        assert!(
            matches!(result, DstLocalResult::Single(_)),
            "BL3461: normal summer time must be Single"
        );
    }

    /// BL3461: world-clock cities show correct DST-adjusted time.
    /// New York in summer is EDT (UTC-4), in winter is EST (UTC-5).
    #[test]
    fn bl3461_world_clock_dst_offset_correct() {
        use chrono_tz::America::New_York;
        // Summer: 2026-07-01 12:00 UTC → New York should be 08:00 EDT (UTC-4).
        let summer_utc = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let summer_local = New_York.from_utc_datetime(&summer_utc).naive_local();
        assert_eq!(summer_local.hour(), 8, "BL3461: NYC summer must be UTC-4 (08:00 from 12:00 UTC)");

        // Winter: 2026-01-15 12:00 UTC → New York should be 07:00 EST (UTC-5).
        let winter_utc = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let winter_local = New_York.from_utc_datetime(&winter_utc).naive_local();
        assert_eq!(winter_local.hour(), 7, "BL3461: NYC winter must be UTC-5 (07:00 from 12:00 UTC)");
    }

    /// BL3461: DstLocalResult helper methods work correctly.
    #[test]
    fn bl3461_dst_result_helpers() {
        let single = DstLocalResult::Single(dt(2026, 6, 15, 12, 0));
        assert!(!single.is_gap());
        assert!(!single.is_ambiguous());
        assert!(single.single_utc().is_some());

        let gap = DstLocalResult::Gap(dt(2026, 3, 8, 3, 0));
        assert!(gap.is_gap());
        assert!(!gap.is_ambiguous());
        assert!(gap.single_utc().is_none());

        let amb = DstLocalResult::Ambiguous(dt(2026, 11, 1, 5, 30), dt(2026, 11, 1, 6, 30));
        assert!(!amb.is_gap());
        assert!(amb.is_ambiguous());
        assert!(amb.single_utc().is_none());
    }
}

#[cfg(test)]
mod bl3460_tests;
