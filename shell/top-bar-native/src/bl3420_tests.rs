//! BL3420: Launcher search returns Calendar events by title and attendee.
//! Typing "standup" returns next occurrence of "Daily Standup" event; typing
//! "alice@example.com" returns events with that attendee; event results show
//! calendar icon, title, date/time in caption.

use super::*;
use crate::dbus::CalendarEvent;

/// Helper: create a minimal CalendarEvent for testing.
fn cal_event(title: &str, time: &str, attendees: &[&str]) -> CalendarEvent {
    CalendarEvent {
        time: time.to_string(),
        title: title.to_string(),
        attendees: attendees.iter().map(|s| s.to_string()).collect(),
        date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
    }
}

/// BL3420: searching by event title returns the matching calendar event row
/// with kind Calendar, correct icon, and time as subtitle.
#[test]
fn bl3420_search_by_title_returns_calendar_event_row() {
    let events = vec![
        cal_event("Daily Standup", "Mon 09:00", &["alice@example.com"]),
        cal_event("Sprint Review", "Fri 14:00", &["bob@test.com"]),
    ];
    let rows = build_rows_with_events(&[], "standup", &[], &[], &[], &events, 0);

    // Must have a "Calendar" header and one matching event row.
    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert_eq!(
        cal_rows.len(),
        1,
        "BL3420: searching 'standup' must return exactly one calendar event"
    );
    let row = cal_rows[0];
    assert_eq!(row.title, "Daily Standup");
    assert_eq!(row.sub, "Mon 09:00", "BL3420: subtitle must be the event time");
    assert_eq!(
        row.icon, "x-office-calendar-symbolic",
        "BL3420: calendar events must use the calendar icon"
    );
}

/// BL3420: searching by attendee email returns events where that attendee
/// appears in the attendees list.
#[test]
fn bl3420_search_by_attendee_email_returns_matching_events() {
    let events = vec![
        cal_event("Daily Standup", "Mon 09:00", &["alice@example.com"]),
        cal_event("Sprint Review", "Fri 14:00", &["bob@test.com", "carol@corp.net"]),
        cal_event("Team Lunch", "Wed 12:00", &["alice@example.com", "dave@corp.net"]),
    ];
    let rows = build_rows_with_events(&[], "bob@test.com", &[], &[], &[], &events, 0);

    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert_eq!(
        cal_rows.len(),
        1,
        "BL3420: searching 'bob@test.com' must return exactly one event (Sprint Review)"
    );
    assert_eq!(cal_rows[0].title, "Sprint Review");
}

/// BL3420: searching by a substring of an attendee email also matches
/// (case-insensitive partial match).
#[test]
fn bl3420_partial_attendee_match_is_case_insensitive() {
    let events = vec![
        cal_event("Design Sync", "Tue 10:00", &["Alice@Example.COM"]),
    ];
    let rows = build_rows_with_events(&[], "alice@example", &[], &[], &[], &events, 0);

    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert_eq!(
        cal_rows.len(),
        1,
        "BL3420: case-insensitive partial attendee match must work"
    );
    assert_eq!(cal_rows[0].title, "Design Sync");
}

/// BL3420: when no events match the query, no Calendar section appears.
#[test]
fn bl3420_no_match_produces_no_calendar_section() {
    let events = vec![
        cal_event("Daily Standup", "Mon 09:00", &["alice@example.com"]),
    ];
    let rows = build_rows_with_events(&[], "nonexistent-query-xyz", &[], &[], &[], &events, 0);

    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert!(
        cal_rows.is_empty(),
        "BL3420: non-matching query must produce no calendar results"
    );
    let headers: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::Header && r.title == "Calendar").collect();
    assert!(
        headers.is_empty(),
        "BL3420: no Calendar header when no events match"
    );
}

/// BL3420: at most MAX_CALENDAR_EVENTS results are returned even when more
/// events match the query.
#[test]
fn bl3420_results_are_capped_at_max_calendar_events() {
    let events: Vec<CalendarEvent> = (0..10)
        .map(|i| cal_event(&format!("Meeting {}", i), &format!("{}:00", 9 + i), &[]))
        .collect();
    let rows = build_rows_with_events(&[], "meeting", &[], &[], &[], &events, 0);

    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert_eq!(
        cal_rows.len(),
        MAX_CALENDAR_EVENTS,
        "BL3420: must cap calendar results at MAX_CALENDAR_EVENTS ({})",
        MAX_CALENDAR_EVENTS
    );
}

/// BL3420: calendar events appear before application results in the row order.
#[test]
fn bl3420_calendar_section_appears_before_apps() {
    use sankasi_app_discovery::DiscoveredApp;
    let events = vec![cal_event("Standup Notes", "Mon 09:00", &[])];
    let apps = vec![DiscoveredApp {
        app_id: "org.test.StandupApp".into(),
        name: "Standup App".into(),
        generic_name: None,
        exec: "standup-app".into(),
        icon: "standup".into(),
        categories: vec![],
        actions: vec![],
    }];
    let rows = build_rows_with_events(&apps, "standup", &[], &[], &[], &events, 0);

    let cal_idx = rows.iter().position(|r| r.kind == RowKind::CalendarEvent);
    let app_idx = rows.iter().position(|r| r.kind == RowKind::App);
    assert!(
        cal_idx.is_some() && app_idx.is_some(),
        "BL3420: both calendar and app results must be present"
    );
    assert!(
        cal_idx.unwrap() < app_idx.unwrap(),
        "BL3420: calendar results must appear before app results"
    );
}

/// BL3420: empty attendee list does not prevent title-based matching.
#[test]
fn bl3420_event_with_no_attendees_still_matches_by_title() {
    let events = vec![cal_event("All Hands", "Thu 15:00", &[])];
    let rows = build_rows_with_events(&[], "all hands", &[], &[], &[], &events, 0);

    let cal_rows: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::CalendarEvent).collect();
    assert_eq!(
        cal_rows.len(),
        1,
        "BL3420: event with no attendees must still match by title"
    );
}