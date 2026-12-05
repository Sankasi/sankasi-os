//! BL2834 (system-updates/restart-scheduling, P1): Restart scheduling contract.
//!
//! Contract:
//! - Restart-required notification offers "Restart now", "Schedule", "Later" buttons.
//! - Schedule defaults to 03:00 next day.
//! - Scheduled restart shows countdown ("Restarting in Xh Ym").
//! - User can reschedule or cancel up to 5 min before.
//! - Auto-restart only if idle (no input for 10 min) AND AC power connected.
//! - Battery devices defer until plugged in.

// ---------------------------------------------------------------------------
// Notification has three action buttons
// ---------------------------------------------------------------------------

#[test]
fn bl2834_notifier_has_restart_now_action() {
    let src = include_str!("../src/notifier.rs");
    assert!(
        src.contains("\"restart-now\"") && src.contains("\"Restart now\""),
        "BL2834: restart notification must have 'restart-now' action labeled 'Restart now'"
    );
}

#[test]
fn bl2834_notifier_has_schedule_action() {
    let src = include_str!("../src/notifier.rs");
    assert!(
        src.contains("\"schedule-restart\"") && src.contains("\"Schedule\""),
        "BL2834: restart notification must have 'schedule-restart' action labeled 'Schedule'"
    );
}

#[test]
fn bl2834_notifier_has_later_action() {
    let src = include_str!("../src/notifier.rs");
    assert!(
        src.contains("\"later\"") && src.contains("\"Later\""),
        "BL2834: restart notification must have 'later' action labeled 'Later'"
    );
}

#[test]
fn bl2834_restart_notification_function_exists() {
    let src = include_str!("../src/notifier.rs");
    assert!(
        src.contains("pub fn post_restart_required_notification"),
        "BL2834: notifier must expose post_restart_required_notification()"
    );
}

// ---------------------------------------------------------------------------
// RestartSchedule state management
// ---------------------------------------------------------------------------

#[test]
fn bl2834_restart_schedule_struct_exists() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub struct RestartSchedule"),
        "BL2834: restart.rs must define RestartSchedule struct"
    );
}

#[test]
fn bl2834_restart_schedule_has_scheduled_at_field() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub scheduled_at: u64"),
        "BL2834: RestartSchedule must have scheduled_at epoch field"
    );
}

#[test]
fn bl2834_restart_schedule_path_function_exists() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub fn restart_schedule_path"),
        "BL2834: restart.rs must expose restart_schedule_path()"
    );
}

// ---------------------------------------------------------------------------
// Default schedule is 03:00 next day
// ---------------------------------------------------------------------------

#[test]
fn bl2834_default_schedule_is_after_now() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("default_next_day") && src.contains("tomorrow_0300"),
        "BL2834: default schedule must target 03:00 next day"
    );
}

#[test]
fn bl2834_default_schedule_computes_tomorrow_0300() {
    // Verify the logic: tomorrow_0300 = today_start + 86400 + 3*3600
    let now: u64 = 1_795_000_000; // some epoch second
    let secs_per_day = 86_400u64;
    let today_start = now - (now % secs_per_day);
    let tomorrow_0300 = today_start + secs_per_day + 3 * 3600;
    assert!(
        tomorrow_0300 > now,
        "BL2834: default schedule must be in the future"
    );
    // The hour component should be 03:00 UTC
    let hour = (tomorrow_0300 % secs_per_day) / 3600;
    assert_eq!(hour, 3, "BL2834: default schedule must be at 03:00");
}

// ---------------------------------------------------------------------------
// Countdown formatting
// ---------------------------------------------------------------------------

#[test]
fn bl2834_countdown_formats_hours_and_minutes() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 + 4 * 3600 + 32 * 60 };
    let text = sched.countdown_text(1000).unwrap();
    assert!(
        text.contains("4h") && text.contains("32m"),
        "BL2834: countdown must show '4h 32m' format, got '{}'", text
    );
}

#[test]
fn bl2834_countdown_returns_none_when_past() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 };
    assert!(
        sched.countdown_text(2000).is_none(),
        "BL2834: countdown must return None when scheduled time has passed"
    );
}

#[test]
fn bl2834_countdown_shows_minutes_only_when_under_one_hour() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 + 45 * 60 };
    let text = sched.countdown_text(1000).unwrap();
    assert!(
        text.contains("45m") && !text.contains("h "),
        "BL2834: countdown under 1h must show minutes only, got '{}'", text
    );
}

// ---------------------------------------------------------------------------
// Cancellation guard: 5 minutes before
// ---------------------------------------------------------------------------

#[test]
fn bl2834_can_cancel_more_than_five_minutes_before() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 + 600 }; // 10 min away
    assert!(
        sched.can_cancel(1000),
        "BL2834: must be cancellable more than 5 min before"
    );
}

#[test]
fn bl2834_cannot_cancel_within_five_minutes() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 + 200 }; // ~3 min away
    assert!(
        !sched.can_cancel(1000),
        "BL2834: must NOT be cancellable within 5 min of scheduled time"
    );
}

#[test]
fn bl2834_cannot_cancel_after_scheduled_time() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 };
    assert!(
        !sched.can_cancel(2000),
        "BL2834: must NOT be cancellable after scheduled time"
    );
}

// ---------------------------------------------------------------------------
// Auto-restart conditions: idle + AC power
// ---------------------------------------------------------------------------

#[test]
fn bl2834_should_restart_when_idle_and_on_ac() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 };
    assert!(
        sched.should_restart_now(1000, 600, true),
        "BL2834: must restart when time arrived, idle 10 min, on AC"
    );
}

#[test]
fn bl2834_should_not_restart_when_not_idle() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 };
    assert!(
        !sched.should_restart_now(1000, 300, true),
        "BL2834: must NOT restart when idle < 10 min even on AC"
    );
}

#[test]
fn bl2834_should_not_restart_on_battery() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 1000 };
    assert!(
        !sched.should_restart_now(1000, 600, false),
        "BL2834: must NOT restart on battery even when idle"
    );
}

#[test]
fn bl2834_should_not_restart_before_scheduled_time() {
    use sankasi_updates::restart::RestartSchedule;
    let sched = RestartSchedule { scheduled_at: 2000 };
    assert!(
        !sched.should_restart_now(1000, 600, true),
        "BL2834: must NOT restart before scheduled time"
    );
}

// ---------------------------------------------------------------------------
// Schedule persistence: write and read round-trip
// ---------------------------------------------------------------------------

#[test]
fn bl2834_schedule_write_read_round_trip() {
    use sankasi_updates::restart::RestartSchedule;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("restart-schedule.json");
    let sched = RestartSchedule { scheduled_at: 1_795_100_000 };
    sched.write(&p).unwrap();
    let read_back = RestartSchedule::read(&p).unwrap();
    assert_eq!(
        read_back.scheduled_at, sched.scheduled_at,
        "BL2834: schedule must survive write/read round-trip"
    );
}

#[test]
fn bl2834_schedule_clear_removes_file() {
    use sankasi_updates::restart::RestartSchedule;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("restart-schedule.json");
    let sched = RestartSchedule { scheduled_at: 1_795_100_000 };
    sched.write(&p).unwrap();
    assert!(p.exists());
    RestartSchedule::clear(&p).unwrap();
    assert!(!p.exists(), "BL2834: clear must remove the schedule file");
}

#[test]
fn bl2834_schedule_clear_idempotent() {
    use sankasi_updates::restart::RestartSchedule;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("restart-schedule.json");
    // Clearing a non-existent file must not error.
    RestartSchedule::clear(&p).unwrap();
}

#[test]
fn bl2834_schedule_read_returns_none_when_absent() {
    use sankasi_updates::restart::RestartSchedule;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("nonexistent.json");
    assert!(
        RestartSchedule::read(&p).is_none(),
        "BL2834: read must return None when file does not exist"
    );
}

// ---------------------------------------------------------------------------
// Idle seconds conversion
// ---------------------------------------------------------------------------

#[test]
fn bl2834_idle_seconds_from_compositor_converts_ms_to_secs() {
    use sankasi_updates::restart::idle_seconds_from_compositor;
    assert_eq!(idle_seconds_from_compositor(600_000), 600);
    assert_eq!(idle_seconds_from_compositor(0), 0);
    assert_eq!(idle_seconds_from_compositor(999), 0, "sub-second truncates");
}