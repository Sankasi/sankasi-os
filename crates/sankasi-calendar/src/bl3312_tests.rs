//! BL3312: Calendar alarms fire after suspend/resume with missed-alarm notification.
//! Tests verify wall-clock delta detection, missed_due_to_sleep flag, notification
//! body text, and the 60-second threshold.

use crate::event::{Event, Local};
use crate::reminders::{Engine, Reminder, SUSPEND_DELTA_SECS};
use crate::store::Store;
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};

fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> Local {
    NaiveDateTime::new(
        NaiveDate::from_ymd_opt(y, m, d).unwrap(),
        NaiveTime::from_hms_opt(h, min, 0).unwrap(),
    )
}

fn store_with_event(uid: &str, start: Local, end: Local, reminders: &[u32]) -> Store {
    let mut s = Store::default();
    s.events.push(Event {
        uid: uid.into(),
        title: "Test Alarm".into(),
        start,
        end,
        location: String::new(),
        description: String::new(),
        calendar: String::new(),
        recurrence: None,
        reminders: reminders.to_vec(),
        exceptions: Vec::new(),
        etag: 0,
        attendees: Vec::new(),
    });
    s
}

/// BL3312: SUSPEND_DELTA_SECS is 60 seconds per design decision.
#[test]
fn bl3312_suspend_delta_threshold_is_60_seconds() {
    assert_eq!(SUSPEND_DELTA_SECS, 60);
}

/// BL3312: a reminder whose fire_at falls during a suspend gap (>60s) is marked
/// missed_due_to_sleep. Event starts at 10:10 with 5-min reminder → fire_at = 10:05.
/// last_checked = 10:02 (180s before now=10:05), since = 10:02. fire_at (10:05) > since (10:02) ✓.
#[test]
fn bl3312_reminder_during_suspend_marked_missed() {
    let now = local(2026, 11, 30, 10, 5);
    let start = local(2026, 11, 30, 10, 10);
    let end = local(2026, 11, 30, 11, 10);
    let store = store_with_event("evt1", start, end, &[5]);

    let mut engine = Engine::default();
    // 180s gap > 60s threshold → suspend detected. since = 10:02.
    engine.set_last_checked(Some(now - Duration::seconds(180)));

    let due = engine.due(&store, now);
    assert_eq!(due.len(), 1, "one reminder must be due");
    assert!(
        due[0].missed_due_to_sleep,
        "BL3312: reminder fired during suspend must be marked missed_due_to_sleep"
    );
}

/// BL3312: a reminder with a normal gap (<60s) is NOT marked missed_due_to_sleep.
/// Event starts at 10:10 with 5-min reminder → fire_at = 10:05.
/// last_checked = 10:04:30 (30s before now=10:05), since = 10:04:30. fire_at (10:05) > since ✓.
#[test]
fn bl3312_normal_gap_not_marked_missed() {
    let now = local(2026, 11, 30, 10, 5);
    let start = local(2026, 11, 30, 10, 10);
    let end = local(2026, 11, 30, 11, 10);
    let store = store_with_event("evt2", start, end, &[5]);

    let mut engine = Engine::default();
    // 30s gap < 60s threshold → no suspend.
    engine.set_last_checked(Some(now - Duration::seconds(30)));

    let due = engine.due(&store, now);
    assert_eq!(due.len(), 1);
    assert!(
        !due[0].missed_due_to_sleep,
        "BL3312: normal gap must not mark missed_due_to_sleep"
    );
}

/// BL3312: missed-due-to-sleep notification includes "Alarm missed due to sleep"
/// and the original alarm time.
#[test]
fn bl3312_missed_notification_body_contains_text() {
    let r = Reminder {
        uid: "evt3".into(),
        title: "Morning Standup".into(),
        start: local(2026, 11, 30, 9, 0),
        end: local(2026, 11, 30, 9, 30),
        location: String::new(),
        instance: local(2026, 11, 30, 9, 0),
        offset: 5,
        fire_at: local(2026, 11, 30, 8, 55),
        snoozed: false,
        missed_due_to_sleep: true,
    };
    let n = r.notification();
    assert!(
        n.body.contains("Alarm missed due to sleep"),
        "BL3312: body must contain missed-alarm text: {}",
        n.body
    );
    assert!(
        n.body.contains("08:55"),
        "BL3312: body must contain original alarm time: {}",
        n.body
    );
}

/// BL3312: normal (non-missed) notification does NOT contain missed-alarm text.
#[test]
fn bl3312_normal_notification_no_missed_text() {
    let r = Reminder {
        uid: "evt4".into(),
        title: "Lunch".into(),
        start: local(2026, 11, 30, 12, 0),
        end: local(2026, 11, 30, 13, 0),
        location: String::new(),
        instance: local(2026, 11, 30, 12, 0),
        offset: 15,
        fire_at: local(2026, 11, 30, 11, 45),
        snoozed: false,
        missed_due_to_sleep: false,
    };
    let n = r.notification();
    assert!(
        !n.body.contains("Alarm missed due to sleep"),
        "BL3312: normal notification must not contain missed text: {}",
        n.body
    );
}

/// BL3312: first run (no last_checked) does not mark reminders as missed.
/// Event starts at 10:01 with 1-min reminder → fire_at = 10:00.
/// FIRST_LOOK = 90s, since = now - 90s = 10:03:30. fire_at (10:00) is NOT > since → won't fire.
/// Use event starting at 10:06 with 1-min reminder → fire_at = 10:05 = now. since = 10:03:30.
/// fire_at (10:05) > since (10:03:30) ✓, fire_at <= now ✓.
#[test]
fn bl3312_first_run_not_marked_missed() {
    let now = local(2026, 11, 30, 10, 5);
    let start = local(2026, 11, 30, 10, 6);
    let end = local(2026, 11, 30, 11, 6);
    let store = store_with_event("evt5", start, end, &[1]);

    let mut engine = Engine::default();
    // No last_checked → first run, since = now - 90s.

    let due = engine.due(&store, now);
    for r in &due {
        assert!(
            !r.missed_due_to_sleep,
            "BL3312: first run must not mark missed_due_to_sleep"
        );
    }
}

/// BL3312: exactly 60-second gap is NOT treated as suspend (threshold is >60, not >=60).
/// Event starts at 10:10 with 5-min reminder → fire_at = 10:05.
/// last_checked = 10:04 (60s before now=10:05). since = 10:04. fire_at (10:05) > since ✓.
#[test]
fn bl3312_exactly_60_seconds_not_suspend() {
    let now = local(2026, 11, 30, 10, 5);
    let start = local(2026, 11, 30, 10, 10);
    let end = local(2026, 11, 30, 11, 10);
    let store = store_with_event("evt6", start, end, &[5]);

    let mut engine = Engine::default();
    // Exactly 60 seconds → not above threshold.
    engine.set_last_checked(Some(now - Duration::seconds(60)));

    let due = engine.due(&store, now);
    for r in &due {
        assert!(
            !r.missed_due_to_sleep,
            "BL3312: exactly 60s gap must not trigger suspend detection"
        );
    }
}

/// BL3312: 61-second gap IS treated as suspend.
/// Event starts at 10:10 with 5-min reminder → fire_at = 10:05.
/// last_checked = 10:03:59 (61s before now=10:05). since = 10:03:59. fire_at (10:05) > since ✓.
#[test]
fn bl3312_61_seconds_is_suspend() {
    let now = local(2026, 11, 30, 10, 5);
    let start = local(2026, 11, 30, 10, 10);
    let end = local(2026, 11, 30, 11, 10);
    let store = store_with_event("evt7", start, end, &[5]);

    let mut engine = Engine::default();
    engine.set_last_checked(Some(now - Duration::seconds(61)));

    let due = engine.due(&store, now);
    assert!(!due.is_empty(), "reminder must be due");
    assert!(
        due[0].missed_due_to_sleep,
        "BL3312: 61s gap must trigger suspend detection"
    );
}

/// BL3312: missed_due_to_sleep defaults to false via serde default.
#[test]
fn bl3312_missed_due_to_sleep_defaults_false() {
    let json = r#"{"uid":"x","title":"t","start":"2026-11-30T10:00:00","end":"2026-11-30T11:00:00","location":"","instance":"2026-11-30T10:00:00","offset":5,"fire_at":"2026-11-30T09:55:00","snoozed":false}"#;
    let r: Reminder =
        serde_json::from_str(json).expect("must deserialize without missed_due_to_sleep field");
    assert!(!r.missed_due_to_sleep, "BL3312: must default to false");
}