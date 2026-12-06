//! BL3466: the background check's schedule: every 4, 6 (the default) or 12 hours, daily or manual; only on AC power; the metered opt-out kept.
use crate::{check_allowed_on, check_due, total_in, Schedule};

const H: u64 = 3600;

#[test]
fn the_intervals_are_4_6_12_24_hours_and_manual_has_none() {
    assert_eq!(Schedule::Hours4.interval_secs(), Some(4 * H));
    assert_eq!(Schedule::Hours6.interval_secs(), Some(6 * H));
    assert_eq!(Schedule::Hours12.interval_secs(), Some(12 * H));
    assert_eq!(Schedule::Daily.interval_secs(), Some(24 * H));
    assert_eq!(Schedule::Manual.interval_secs(), None);
}

#[test]
fn the_default_is_6_hours_for_a_missing_or_unknown_setting() {
    assert_eq!(Schedule::default(), Schedule::Hours6);
    assert_eq!(Schedule::from_config(""), Schedule::Hours6);
    assert_eq!(Schedule::from_config(r#"{"schedule":"bogus"}"#), Schedule::Hours6);
    assert_eq!(Schedule::parse_schedule(""), Schedule::Hours6);
}

#[test]
fn the_five_choices_round_trip_and_have_their_words() {
    let words: Vec<&str> = Schedule::OFFERED.iter().map(|s| s.label()).collect();
    assert_eq!(words, ["Every 4 hours", "Every 6 hours", "Every 12 hours", "Daily", "Manual"]);
    for s in Schedule::OFFERED {
        assert_eq!(Schedule::parse_schedule(s.as_str()), s);
        assert_eq!(Schedule::from_config(&format!("{{\"schedule\":\"{}\"}}", s.as_str())), s);
    }
    assert_eq!(Schedule::parse_schedule("weekly"), Schedule::Weekly, "an old setting still reads");
}

#[test]
fn a_4_hour_check_is_due_at_4_hours_and_not_before() {
    let t0 = 1_000_000;
    assert!(!check_due(Schedule::Hours4, Some(t0), t0 + 3 * H));
    assert!(check_due(Schedule::Hours4, Some(t0), t0 + 4 * H));
    assert!(check_due(Schedule::Hours4, None, t0), "the first check ever");
}

#[test]
fn a_battery_defers_the_check_and_the_plug_going_back_in_lets_it_run() {
    let t0 = 1_000_000;
    let due = t0 + 5 * H;
    assert!(!check_allowed_on(Schedule::Hours4, Some(t0), due, false, false, false, false), "on battery: deferred");
    assert!(check_allowed_on(Schedule::Hours4, Some(t0), due + H, false, false, true, false), "plugged in: it runs");
    assert!(check_allowed_on(Schedule::Hours4, Some(t0), due, false, false, false, true), "an explicit check from the Store still runs on battery");
}

#[test]
fn a_metered_link_still_needs_the_opt_in() {
    let t0 = 1_000_000;
    assert!(!check_allowed_on(Schedule::Hours6, Some(t0), t0 + 7 * H, true, false, true, false));
    assert!(check_allowed_on(Schedule::Hours6, Some(t0), t0 + 7 * H, true, true, true, false));
}

#[test]
fn manual_never_checks_by_itself_for_a_day_or_a_year() {
    let t0 = 1_000_000;
    for hours in 0..=24 {
        assert!(!check_allowed_on(Schedule::Manual, Some(t0), t0 + hours * H, false, false, true, false), "hour {hours}");
    }
    assert!(!check_allowed_on(Schedule::Manual, None, t0, false, false, true, false));
    assert!(check_allowed_on(Schedule::Manual, Some(t0), t0, false, false, true, true), "force still works");
}

#[test]
fn the_total_comes_out_of_the_status_file() {
    assert_eq!(total_in(r#"{"checked_at":5,"total":7,"security":1}"#), Some(7));
    assert_eq!(total_in("{}"), None);
}
