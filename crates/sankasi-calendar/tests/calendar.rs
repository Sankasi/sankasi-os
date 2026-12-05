//! BL2884 to BL2887: the Calendar's logic through its public API.
use chrono::{Duration, NaiveDate, NaiveDateTime};
use sankasi_calendar::event::*;
use sankasi_calendar::ics::{self, Answer, DuplicatePolicy};
use sankasi_calendar::reminders::{self, Engine, Notification, Notifier, Reminder};
use sankasi_calendar::store::{conflict_banner, propagate, Change, Remote, RemoteError, Scope, Store, StoreError};

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
}

fn ev(title: &str, start: NaiveDateTime, end: NaiveDateTime) -> Event {
    Event::new(title, start, end)
}

// ---- BL2884: create, validate, conflicts, recurrence ------------------------------------------------------------------------

#[test]
fn bl2884_an_overlapping_event_reports_the_first_event_in_the_banner() {
    let mut s = Store::new();
    let first = s.add(ev("Design review", at(2026, 12, 1, 14, 0), at(2026, 12, 1, 15, 0))).unwrap();
    assert!(first.conflicts.is_empty());
    let second = s.add(ev("Standup", at(2026, 12, 1, 14, 30), at(2026, 12, 1, 15, 30))).unwrap();
    assert_eq!(second.conflicts.len(), 1);
    assert_eq!(second.conflicts[0].title, "Design review");
    let banner = conflict_banner(&second.conflicts).unwrap();
    assert!(banner.contains("Design review") && banner.contains("14:00\u{2013}15:00"), "{banner}");
    // touching is not overlapping
    let third = s.add(ev("Lunch", at(2026, 12, 1, 15, 30), at(2026, 12, 1, 16, 0))).unwrap();
    assert!(third.conflicts.is_empty());
    // two overlaps: the first and a count
    let wide = ev("All afternoon", at(2026, 12, 1, 13, 0), at(2026, 12, 1, 17, 0));
    let c = s.conflicts(&wide);
    assert_eq!(c.len(), 4 - 1, "review, standup and lunch");
    assert!(conflict_banner(&c).unwrap().ends_with("and 2 more"));
    assert!(conflict_banner(&[]).is_none());
    // an event never conflicts with itself
    let stored = s.get(&first.uid).unwrap().clone();
    assert!(!s.conflicts(&stored).iter().any(|o| o.uid == stored.uid));
}

#[test]
fn bl2884_a_title_is_required_and_the_event_cannot_last_zero_minutes() {
    let mut s = Store::new();
    let e = s.add(ev("", at(2026, 12, 1, 14, 0), at(2026, 12, 1, 15, 0))).unwrap_err();
    assert_eq!(e, StoreError::Invalid(vec!["A title is required".into()]));
    let e = s.add(ev("Zero", at(2026, 12, 1, 14, 0), at(2026, 12, 1, 14, 0))).unwrap_err();
    assert!(e.to_string().contains("zero minutes"), "{e}");
    let e = s.add(ev("Backwards", at(2026, 12, 1, 15, 0), at(2026, 12, 1, 14, 0))).unwrap_err();
    assert!(e.to_string().contains("ends before it starts"), "{e}");
    let mut bad = ev("Odd", at(2026, 12, 1, 14, 0), at(2026, 12, 1, 15, 0));
    bad.reminders = vec![7];
    assert!(s.add(bad).unwrap_err().to_string().contains("7 minutes"));
    assert!(s.events.is_empty(), "nothing was stored");
}

#[test]
fn bl2884_a_weekly_event_four_times_makes_four_instances_in_the_following_weeks() {
    let mut s = Store::new();
    let mut e = ev("Weekly sync", at(2026, 12, 7, 10, 0), at(2026, 12, 7, 10, 30));
    e.recurrence = Some(Recurrence::new(Freq::Weekly, End::Count(4)));
    s.add(e).unwrap();
    let all = s.occurrences(at(2026, 12, 1, 0, 0), at(2027, 3, 1, 0, 0));
    assert_eq!(all.iter().map(|o| o.start).collect::<Vec<_>>(), [at(2026, 12, 7, 10, 0), at(2026, 12, 14, 10, 0), at(2026, 12, 21, 10, 0), at(2026, 12, 28, 10, 0)]);
    // a window sees only its own
    let one_week = s.occurrences(at(2026, 12, 14, 0, 0), at(2026, 12, 15, 0, 0));
    assert_eq!(one_week.len(), 1);
    assert_eq!(one_week[0].time_range(), "10:00\u{2013}10:30");
}

#[test]
fn bl2884_every_repeat_and_its_end_rule() {
    let base = at(2026, 1, 31, 9, 0);
    let take = |r: Recurrence, n: usize| r.starts(base).take(n).map(|t| t.date().to_string()).collect::<Vec<_>>();
    assert_eq!(take(Recurrence::new(Freq::Daily, End::Count(3)), 9), ["2026-01-31", "2026-02-01", "2026-02-02"]);
    assert_eq!(take(Recurrence { freq: Freq::Daily, interval: 2, end: End::Never }, 3), ["2026-01-31", "2026-02-02", "2026-02-04"]);
    // monthly on the 31st: months without one are skipped (RFC 5545)
    assert_eq!(take(Recurrence::new(Freq::Monthly, End::Never), 4), ["2026-01-31", "2026-03-31", "2026-05-31", "2026-07-31"]);
    // yearly on 29 February: common years are skipped
    let leap = at(2024, 2, 29, 9, 0);
    let y: Vec<_> = Recurrence::new(Freq::Yearly, End::Never).starts(leap).take(3).map(|t| t.date().to_string()).collect();
    assert_eq!(y, ["2024-02-29", "2028-02-29", "2032-02-29"]);
    // end by a date: the last day an occurrence may start on
    let u: Vec<_> = Recurrence::new(Freq::Weekly, End::Until(NaiveDate::from_ymd_opt(2026, 2, 14).unwrap())).starts(base).map(|t| t.date().to_string()).collect();
    assert_eq!(u, ["2026-01-31", "2026-02-07", "2026-02-14"]);
    assert_eq!(Freq::ALL.map(|f| f.label()), ["Daily", "Weekly", "Monthly", "Yearly"]);
    // every 100 years from a leap day: 2124 is a leap year, 2224 too (the skip never loops without end)
    let far: Vec<_> = Recurrence { freq: Freq::Yearly, interval: 100, end: End::Never }.starts(leap).take(3).map(|t| t.date().to_string()).collect();
    assert_eq!(far, ["2024-02-29", "2124-02-29", "2224-02-29"]);
}

#[test]
fn bl2884_events_persist() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("cal/events.json");
    let mut s = Store::new();
    let mut e = ev("Persisted", at(2026, 12, 1, 9, 0), at(2026, 12, 1, 10, 0));
    e.reminders = vec![15];
    e.recurrence = Some(Recurrence::new(Freq::Monthly, End::Count(3)));
    let uid = s.add(e).unwrap().uid;
    s.save(&path).unwrap();
    let back = Store::load(&path);
    assert_eq!(back, s);
    assert_eq!(back.get(&uid).unwrap().reminders, [15]);
    assert!(Store::load(&d.path().join("missing.json")).events.is_empty());
}

// ---- BL2885: reminders ------------------------------------------------------------------------------------------------------

struct Recorder(Vec<(Notification, Reminder)>, bool);

impl Notifier for Recorder {
    fn notify(&mut self, n: &Notification, r: &Reminder) -> Result<(), String> {
        if self.1 {
            return Err("no notification service".into());
        }
        self.0.push((n.clone(), r.clone()));
        Ok(())
    }
}

fn with_reminder() -> (Store, String) {
    let mut s = Store::new();
    let mut e = ev("Dentist", at(2026, 12, 1, 10, 7), at(2026, 12, 1, 10, 37));
    e.location = "Bahnhofstrasse 4".into();
    e.reminders = vec![5];
    let uid = s.add(e).unwrap().uid;
    (s, uid)
}

#[test]
fn bl2885_a_reminder_fires_once_at_its_offset_with_title_time_location_and_a_snooze_action() {
    let (s, _) = with_reminder();
    let mut eng = Engine::default();
    assert!(eng.due(&s, at(2026, 12, 1, 10, 1)).is_empty());
    let due = eng.due(&s, at(2026, 12, 1, 10, 2));
    assert_eq!(due.len(), 1, "5 minutes before 10:07");
    let n = due[0].notification();
    assert_eq!(n.summary, "Dentist");
    assert!(n.body.contains("10:07\u{2013}10:37") && n.body.contains("Bahnhofstrasse 4"), "{}", n.body);
    assert_eq!(n.actions, [("snooze".to_string(), "Snooze 15 min".to_string())]);
    assert!(eng.due(&s, at(2026, 12, 1, 10, 3)).is_empty(), "only once");
}

#[test]
fn bl2885_snooze_brings_it_back_in_15_minutes_and_does_not_touch_the_event() {
    let (s, uid) = with_reminder();
    let before = s.get(&uid).unwrap().clone();
    let mut eng = Engine::default();
    let r = eng.due(&s, at(2026, 12, 1, 10, 2)).remove(0);
    eng.snooze(&r, at(2026, 12, 1, 10, 2));
    assert_eq!(eng.waiting(), 1);
    assert!(eng.due(&s, at(2026, 12, 1, 10, 16)).is_empty(), "14 minutes in: not yet");
    let again = eng.due(&s, at(2026, 12, 1, 10, 17));
    assert_eq!(again.len(), 1, "15 minutes after the snooze");
    assert!(again[0].snoozed && again[0].title == "Dentist");
    assert_eq!(eng.waiting(), 0);
    assert_eq!(s.get(&uid).unwrap(), &before, "the event is as it was");
}

#[test]
fn bl2885_a_reminder_missed_while_off_fires_at_the_next_run_if_the_event_is_still_to_come() {
    let (s, _) = with_reminder();
    let mut eng = Engine::default();
    // checked at 09:00, then the computer was off; the first run after login is at 10:04 (the reminder was due at 10:02)
    eng.due(&s, at(2026, 12, 1, 9, 0));
    let due = eng.due(&s, at(2026, 12, 1, 10, 4));
    assert_eq!(due.len(), 1, "fires within the first run: {due:?}");
    assert_eq!(due[0].fire_at, at(2026, 12, 1, 10, 2));
    // an event that is over is not news
    let mut eng = Engine::default();
    eng.due(&s, at(2026, 12, 1, 9, 0));
    assert!(eng.due(&s, at(2026, 12, 1, 12, 0)).is_empty());
}

#[test]
fn bl2885_the_engine_survives_a_restart_and_a_failed_notification_is_tried_again() {
    let d = tempfile::tempdir().unwrap();
    let state = d.path().join("reminders.json");
    let (s, _) = with_reminder();
    let mut eng = Engine::default();
    let mut down = Recorder(vec![], true);
    let sent = reminders::run(&mut eng, &s, at(2026, 12, 1, 10, 2), &mut down, &state);
    assert!(sent.is_empty(), "no service: nothing was delivered");
    // a minute later it is tried again
    let mut ok = Recorder(vec![], false);
    let mut eng = Engine::load(&state);
    let sent = reminders::run(&mut eng, &s, at(2026, 12, 1, 10, 3), &mut ok, &state);
    assert_eq!(sent.len(), 1);
    assert_eq!(ok.0[0].0.summary, "Dentist");
    // a restart (a reboot) does not fire it again
    let mut eng = Engine::load(&state);
    assert!(reminders::run(&mut eng, &s, at(2026, 12, 1, 10, 4), &mut ok, &state).is_empty());
    assert_eq!(ok.0.len(), 1);
}

#[test]
fn bl2885_the_offsets_and_the_next_wake() {
    assert_eq!(sankasi_calendar::REMINDER_OFFSETS, [5, 15, 30, 60]);
    let (s, _) = with_reminder();
    let mut eng = Engine::default();
    assert_eq!(eng.next_wake(&s, at(2026, 12, 1, 9, 0)), Some(at(2026, 12, 1, 10, 2)));
    let r = eng.due(&s, at(2026, 12, 1, 10, 2)).remove(0);
    eng.snooze(&r, at(2026, 12, 1, 10, 2));
    assert_eq!(eng.next_wake(&s, at(2026, 12, 1, 10, 3)), Some(at(2026, 12, 1, 10, 17)));
    // a series reminds for each occurrence
    let mut s = Store::new();
    let mut e = ev("Daily", at(2026, 12, 1, 8, 0), at(2026, 12, 1, 8, 15));
    e.reminders = vec![15];
    e.recurrence = Some(Recurrence::new(Freq::Daily, End::Never));
    s.add(e).unwrap();
    let mut eng = Engine::default();
    eng.due(&s, at(2026, 12, 1, 0, 0));
    assert_eq!(eng.due(&s, at(2026, 12, 1, 7, 45)).len(), 1);
    eng.due(&s, at(2026, 12, 1, 23, 0));
    assert_eq!(eng.due(&s, at(2026, 12, 2, 7, 45)).len(), 1, "and the next day's");
}

// ---- BL2886: .ics ------------------------------------------------------------------------------------------------------------

fn ics_of(n: usize) -> String {
    let mut t = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\n");
    for i in 0..n {
        let day = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap() + Duration::days(i as i64 * 5);
        t.push_str(&format!("BEGIN:VEVENT\r\nUID:ev-{i}@example.org\r\nDTSTAMP:20260101T000000Z\r\nDTSTART:{}T090000\r\nDTEND:{}T100000\r\nSUMMARY:Event {i}\r\nEND:VEVENT\r\n", day.format("%Y%m%d"), day.format("%Y%m%d")));
    }
    t.push_str("END:VCALENDAR\r\n");
    t
}

#[test]
fn bl2886_fifty_events_preview_import_and_land_on_their_dates() {
    let parsed = ics::parse(&ics_of(50));
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.events.len(), 50);
    let p = ics::preview(&parsed);
    assert_eq!(p.count, 50);
    assert_eq!(p.text(), "50 events, 1 Mar 2026 to 1 Nov 2026");
    let mut s = Store::new();
    let mut progress = Vec::new();
    let (sum, failures) = ics::import(&mut s, &parsed, DuplicatePolicy::Skip, &mut |_| Answer::Skip, &mut |d, t| progress.push((d, t)));
    assert_eq!((sum.added, sum.skipped, sum.updated, sum.failed), (50, 0, 0, 0));
    assert!(failures.is_empty());
    assert_eq!(progress.first(), Some(&(1, 50)));
    assert_eq!(progress.last(), Some(&(50, 50)), "progress for the status bar");
    // each on its date
    for i in [0usize, 17, 49] {
        let day = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap() + Duration::days(i as i64 * 5);
        let got = s.occurrences(day.and_hms_opt(0, 0, 0).unwrap(), day.and_hms_opt(23, 59, 0).unwrap());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].title, format!("Event {i}"));
        assert_eq!(got[0].time_range(), "09:00\u{2013}10:00");
    }
}

#[test]
fn bl2886_importing_the_same_file_again_with_skip_adds_nothing_and_update_and_ask_do_what_they_say() {
    let mut text = ics_of(5);
    let parsed = ics::parse(&text);
    let mut s = Store::new();
    ics::import(&mut s, &parsed, DuplicatePolicy::Skip, &mut |_| Answer::Skip, &mut |_, _| {});
    let (sum, _) = ics::import(&mut s, &parsed, DuplicatePolicy::Skip, &mut |_| Answer::Skip, &mut |_, _| {});
    assert_eq!((sum.added, sum.skipped), (0, 5));
    assert_eq!(s.events.len(), 5, "no duplicates");
    // the file changed: Update takes the new title, bumping the etag
    text = text.replace("SUMMARY:Event 2", "SUMMARY:Renamed");
    let changed = ics::parse(&text);
    let etag = s.get("ev-2@example.org").unwrap().etag;
    let (sum, _) = ics::import(&mut s, &changed, DuplicatePolicy::Update, &mut |_| Answer::Skip, &mut |_, _| {});
    assert_eq!(sum.updated, 5);
    assert_eq!(s.get("ev-2@example.org").unwrap().title, "Renamed");
    assert_eq!(s.get("ev-2@example.org").unwrap().etag, etag + 1);
    // Ask: asked for each, the answer decides
    let mut asked = Vec::new();
    let again = ics::parse(&text.replace("SUMMARY:Renamed", "SUMMARY:Asked").replace("SUMMARY:Event 4", "SUMMARY:Four again"));
    let (sum, _) = ics::import(&mut s, &again, DuplicatePolicy::Ask, &mut |e| { asked.push(e.title.clone()); if e.title == "Asked" { Answer::Update } else { Answer::Skip } }, &mut |_, _| {});
    assert_eq!(asked.len(), 5, "once per duplicate");
    assert_eq!((sum.updated, sum.skipped), (1, 4));
    assert_eq!(s.get("ev-2@example.org").unwrap().title, "Asked");
    assert_eq!(s.get("ev-4@example.org").unwrap().title, "Event 4");
}

#[test]
fn bl2886_a_corrupt_event_is_logged_with_its_line_and_the_other_49_import() {
    let text = ics_of(50);
    // corrupt event 10: its DTSTART loses its value's date
    let corrupt = text.replace("UID:ev-10@example.org\r\nDTSTAMP:20260101T000000Z\r\nDTSTART:20260420T090000", "UID:ev-10@example.org\r\nDTSTAMP:20260101T000000Z\r\nDTSTART:not-a-date");
    assert_ne!(corrupt, text);
    let parsed = ics::parse(&corrupt);
    assert_eq!(parsed.events.len(), 49);
    assert_eq!(parsed.errors.len(), 1);
    // header 3 lines, 7 lines per event: event 10's DTSTART is the 4th line of its block
    let expected_line = 3 + 10 * 7 + 4;
    assert_eq!(parsed.errors[0].line, expected_line);
    assert!(parsed.errors[0].message.contains("DTSTART"), "{}", parsed.errors[0].message);
    let mut s = Store::new();
    let (sum, failures) = ics::import(&mut s, &parsed, DuplicatePolicy::Skip, &mut |_| Answer::Skip, &mut |_, _| {});
    assert_eq!((sum.added, sum.failed), (49, 1));
    let d = tempfile::tempdir().unwrap();
    let log = d.path().join("Documents/sankasi-calendar-import.log");
    ics::write_log(&log, "corrupt.ics", &failures).unwrap();
    let written = std::fs::read_to_string(&log).unwrap();
    assert!(written.contains(&format!("line {expected_line}:")) && written.contains("corrupt.ics"), "{written}");
    assert_eq!(ics::log_path().file_name().unwrap(), "sankasi-calendar-import.log");
    // an entry without its DTSTART line is reported at the line it begins on
    let no_start = text.replace("DTSTART:20260420T090000\r\n", "");
    let p = ics::parse(&no_start);
    assert_eq!(p.errors[0].line, 3 + 10 * 7 + 1, "the BEGIN:VEVENT line");
    assert!(p.errors[0].message.contains("no DTSTART"));
    // nothing logged when nothing failed
    let quiet = d.path().join("none.log");
    ics::write_log(&quiet, "ok.ics", &[]).unwrap();
    assert!(!quiet.exists());
}

#[test]
fn bl2886_what_the_parser_understands() {
    let text = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:a\nSUMMARY:Lunch\\, with\\nnotes\nDTSTART;TZID=Europe/Zurich:20261201T120000\nDURATION:PT1H30M\nLOCATION:Caf\u{e9}\nRRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=4\nBEGIN:VALARM\nTRIGGER:-PT15M\nACTION:DISPLAY\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Holiday\nDTSTART;VALUE=DATE:20261224\nEND:VEVENT\nBEGIN:VEVENT\nUID:c\nSUMMARY:Folded long\n title\nDTSTART:20261201T080000\nDTEND:20261201T090000\nEND:VEVENT\nEND:VCALENDAR\n";
    let p = ics::parse(text);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let a = &p.events[0];
    assert_eq!(a.title, "Lunch, with\nnotes");
    assert_eq!(a.duration(), Duration::minutes(90));
    assert_eq!(a.reminders, [15], "the alarm's trigger");
    assert_eq!(a.recurrence, Some(Recurrence { freq: Freq::Weekly, interval: 2, end: End::Count(4) }));
    assert_eq!(a.location, "Caf\u{e9}");
    let b = &p.events[1];
    assert_eq!((b.start, b.end), (at(2026, 12, 24, 0, 0), at(2026, 12, 25, 0, 0)), "a date is an all-day event");
    assert_eq!(p.events[2].title, "Folded longtitle", "a folded line is one line");
    // the preview of a series counts to its last occurrence; an endless one has no last day
    assert!(ics::preview(&p).last.unwrap() >= NaiveDate::from_ymd_opt(2027, 1, 12).unwrap());
    let endless = ics::parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:x\nSUMMARY:Always\nDTSTART:20260101T090000\nDTEND:20260101T100000\nRRULE:FREQ=DAILY\nEND:VEVENT\nEND:VCALENDAR\n");
    assert!(ics::preview(&endless).open_ended);
    assert!(ics::preview(&endless).text().contains("from 1 Jan 2026"));
    // RECURRENCE-ID: a changed occurrence of a series
    let series = ics::parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:s\nSUMMARY:Sync\nDTSTART:20261201T100000\nDTEND:20261201T103000\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:s\nRECURRENCE-ID:20261202T100000\nSUMMARY:Sync moved\nDTSTART:20261202T150000\nDTEND:20261202T153000\nEND:VEVENT\nEND:VCALENDAR\n");
    assert_eq!(series.events.len(), 1);
    let occ = series.events[0].occurrences(at(2026, 12, 1, 0, 0), at(2026, 12, 5, 0, 0));
    assert_eq!(occ.iter().map(|o| (o.title.as_str(), o.start.format("%d %H:%M").to_string())).collect::<Vec<_>>(), [("Sync", "01 10:00".to_string()), ("Sync moved", "02 15:00".to_string()), ("Sync", "03 10:00".to_string())]);
    // not a calendar
    let bad = ics::parse("hello\nworld\n");
    assert_eq!(bad.errors.len(), 1);
    assert!(bad.errors[0].message.contains("Not a calendar"));
    assert!(ics::parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:q\nDTSTART:20260101T090000\n").errors.iter().any(|e| e.message.contains("not closed")), "an open VEVENT");
}

// ---- BL2887: editing a series ---------------------------------------------------------------------------------------------

fn weekly(count: u32) -> (Store, String) {
    let mut s = Store::new();
    let mut e = ev("Weekly", at(2026, 12, 7, 10, 0), at(2026, 12, 7, 11, 0));
    e.recurrence = Some(Recurrence::new(Freq::Weekly, End::Count(count)));
    let uid = s.add(e).unwrap().uid;
    (s, uid)
}

fn all(s: &Store) -> Vec<(String, String)> {
    s.occurrences(at(2026, 12, 1, 0, 0), at(2027, 6, 1, 0, 0)).into_iter().map(|o| (o.title, o.start.format("%m-%d %H:%M").to_string())).collect()
}

#[test]
fn bl2887_this_occurrence_changes_only_that_instance_with_a_recurrence_id() {
    let (mut s, uid) = weekly(6);
    let third = at(2026, 12, 21, 10, 0);
    let etag = s.get(&uid).unwrap().etag;
    s.edit(&uid, third, &Change { start: Some(at(2026, 12, 21, 14, 0)), ..Default::default() }, Scope::ThisOccurrence, etag).unwrap();
    let got = all(&s);
    assert_eq!(got.len(), 6);
    assert_eq!(got[2].1, "12-21 14:00", "the third moved");
    assert_eq!(got[2].0, "Weekly");
    for (i, o) in got.iter().enumerate().filter(|(i, _)| *i != 2) {
        assert!(o.1.ends_with("10:00"), "{i}: {o:?}");
    }
    let ex = &s.get(&uid).unwrap().exceptions;
    assert_eq!(ex.len(), 1);
    assert_eq!(ex[0].instance, third, "the RECURRENCE-ID is where it was");
    assert_eq!(ex[0].end, Some(at(2026, 12, 21, 15, 0)), "the length is kept");
    // the changed one is marked
    let occ = s.occurrences(at(2026, 12, 21, 0, 0), at(2026, 12, 22, 0, 0));
    assert!(occ[0].changed);
    // editing it again changes the same exception
    let etag = s.get(&uid).unwrap().etag;
    s.edit(&uid, third, &Change { title: Some("Moved".into()), ..Default::default() }, Scope::ThisOccurrence, etag).unwrap();
    assert_eq!(s.get(&uid).unwrap().exceptions.len(), 1);
    assert!(all(&s).iter().any(|o| o.0 == "Moved" && o.1 == "12-21 14:00"));
    // cancelling one leaves the rest
    let etag = s.get(&uid).unwrap().etag;
    s.cancel_occurrence(&uid, at(2026, 12, 14, 10, 0)).unwrap();
    assert_eq!(all(&s).len(), 5);
    let _ = etag;
}

#[test]
fn bl2887_all_future_ends_the_old_series_the_day_before_and_starts_a_new_one() {
    let (mut s, uid) = weekly(6);
    let third = at(2026, 12, 21, 10, 0);
    let etag = s.get(&uid).unwrap().etag;
    let new_uid = s.edit(&uid, third, &Change { title: Some("Renamed".into()), start: Some(at(2026, 12, 21, 16, 0)), ..Default::default() }, Scope::AllFuture, etag).unwrap();
    assert_ne!(new_uid, uid, "a new series");
    let got = all(&s);
    assert_eq!(got.len(), 6, "still six in all");
    assert_eq!(got[0], ("Weekly".to_string(), "12-07 10:00".to_string()), "the earlier ones are as they were");
    assert_eq!(got[1], ("Weekly".to_string(), "12-14 10:00".to_string()));
    assert_eq!(got[2], ("Renamed".to_string(), "12-21 16:00".to_string()), "the future ones are changed");
    assert_eq!(got[5], ("Renamed".to_string(), "01-11 16:00".to_string()));
    match s.get(&uid).unwrap().recurrence.unwrap().end {
        End::Until(d) => assert_eq!(d, NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(), "UNTIL the day before"),
        e => panic!("{e:?}"),
    }
    assert_eq!(s.get(&new_uid).unwrap().recurrence.unwrap().end, End::Count(4), "the count that was left");
    // "all future" from the first occurrence is the whole series
    let (mut s, uid) = weekly(3);
    let etag = s.get(&uid).unwrap().etag;
    let same = s.edit(&uid, at(2026, 12, 7, 10, 0), &Change { title: Some("All".into()), ..Default::default() }, Scope::AllFuture, etag).unwrap();
    assert_eq!(same, uid);
    assert!(all(&s).iter().all(|o| o.0 == "All"));
}

#[test]
fn bl2887_all_occurrences_changes_the_series_and_a_one_off_takes_any_scope() {
    let (mut s, uid) = weekly(3);
    let etag = s.get(&uid).unwrap().etag;
    s.edit(&uid, at(2026, 12, 14, 10, 0), &Change { start: Some(at(2026, 12, 7, 12, 0)), ..Default::default() }, Scope::AllOccurrences, etag).unwrap();
    assert_eq!(all(&s).iter().map(|o| o.1.clone()).collect::<Vec<_>>(), ["12-07 12:00", "12-14 12:00", "12-21 12:00"]);
    assert_eq!(s.get(&uid).unwrap().duration(), Duration::hours(1));
    let mut s = Store::new();
    let uid = s.add(ev("Once", at(2026, 12, 1, 9, 0), at(2026, 12, 1, 10, 0))).unwrap().uid;
    s.edit(&uid, at(2026, 12, 1, 9, 0), &Change { title: Some("Once more".into()), ..Default::default() }, Scope::ThisOccurrence, 1).unwrap();
    assert_eq!(s.get(&uid).unwrap().title, "Once more");
    s.cancel_occurrence(&uid, at(2026, 12, 1, 9, 0)).unwrap();
    assert!(s.events.is_empty());
}

struct Server {
    etag: u64,
}

impl Remote for Server {
    fn put(&mut self, _e: &Event, if_match: Option<u64>) -> Result<u64, RemoteError> {
        if if_match.is_some_and(|m| m != self.etag) {
            return Err(RemoteError::PreconditionFailed);
        }
        self.etag += 1;
        Ok(self.etag)
    }
}

#[test]
fn bl2887_a_stale_etag_is_refused_and_the_change_goes_to_every_synced_calendar_with_if_match() {
    let (mut s, uid) = weekly(3);
    let etag = s.get(&uid).unwrap().etag;
    s.edit(&uid, at(2026, 12, 7, 10, 0), &Change { title: Some("A".into()), ..Default::default() }, Scope::AllOccurrences, etag).unwrap();
    // someone else's edit, made from the old version, is refused and changes nothing
    let e = s.edit(&uid, at(2026, 12, 7, 10, 0), &Change { title: Some("B".into()), ..Default::default() }, Scope::AllOccurrences, etag).unwrap_err();
    assert_eq!(e, StoreError::EtagMismatch { have: etag + 1, given: etag });
    assert_eq!(s.get(&uid).unwrap().title, "A");
    let e = s.replace(&uid, ev("C", at(2026, 12, 7, 10, 0), at(2026, 12, 7, 11, 0)), etag).unwrap_err();
    assert!(matches!(e, StoreError::EtagMismatch { .. }));
    // two servers: one in step, one that has moved on
    let event = s.get(&uid).unwrap().clone();
    let (mut a, mut b) = (Server { etag: 3 }, Server { etag: 9 });
    let r = propagate(&event, Some(3), &mut [&mut a, &mut b]);
    assert_eq!(r, [Ok(4), Err(RemoteError::PreconditionFailed)], "If-Match decides");
}
