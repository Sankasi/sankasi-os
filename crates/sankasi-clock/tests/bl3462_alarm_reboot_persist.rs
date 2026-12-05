//! BL3462: Clock alarms survive a reboot and a power-off. The alarm's systemd user timer is `Persistent=true` and `WakeSystem=true` (a
//! timer that came due while the machine was off runs at the next start; one due while it sleeps wakes it), the timer starts
//! `sankasi-clock --fire-alarm ID` itself (so killing the Clock window changes nothing), and a dismissal is of one occurrence and is
//! saved with the alarms, so a catch-up after a reboot does not ring what was dismissed while the next day's alarm still rings.
use chrono::{NaiveDate, NaiveDateTime};
use sankasi_clock::alarms::{timer_units, Alarms};

fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
}

const EVERY_DAY: [bool; 7] = [true; 7];

#[test]
fn the_timer_wakes_the_machine_catches_up_after_a_power_off_and_starts_the_ring_without_the_clock_window() {
    let mut a = Alarms::default();
    let id = a.add("Wake", "07:30", EVERY_DAY).unwrap();
    let (name, timer, service) = timer_units(a.get(id).unwrap(), "/usr/bin/sankasi-clock", at(1, 12, 0));
    assert!(timer.contains("WakeSystem=true"), "a sleeping machine is woken for it: {timer}");
    assert!(timer.contains("Persistent=true"), "one that came due while it was off runs at the next start: {timer}");
    assert!(timer.contains("OnCalendar=*-*-* 07:30:00"), "{timer}");
    assert!(timer.contains(&format!("Unit={name}.service")));
    assert!(service.contains("--fire-alarm") && service.contains(&id.to_string()), "the timer itself starts the ring: {service}");
}

#[test]
fn a_dismissed_alarm_does_not_ring_again_after_a_reboot_but_tomorrows_does() {
    let dir = std::env::temp_dir().join(format!("sankasi-bl3462-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("alarms.json");
    let mut a = Alarms::default();
    let id = a.add("Wake", "07:30", EVERY_DAY).unwrap();
    // it rings at 07:30 on the 2nd and is dismissed
    let rings = a.due(at(2, 7, 0), at(2, 7, 31));
    assert_eq!(rings.len(), 1);
    a.dismiss(id, rings[0].at);
    a.save(&path).unwrap();
    // the machine reboots: the alarms come back from disk
    let mut b = Alarms::load(&path);
    assert!(b.is_dismissed(id, at(2, 7, 30)), "the dismissal was saved");
    assert!(b.due(at(2, 7, 0), at(2, 7, 45)).is_empty(), "a catch-up of the same occurrence does not ring it again");
    assert!(b.missed_during_suspend(at(2, 7, 0), at(2, 9, 0)).is_empty(), "nor does the missed-alarm check at login");
    // the next day's occurrence is not dismissed: a daily alarm is not switched off by dismissing today's
    let next = b.due(at(3, 7, 0), at(3, 7, 31));
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].at, at(3, 7, 30));
    // an alarm that was NOT dismissed and came due while the machine was off rings at the next start
    let mut c = Alarms::default();
    c.add("Other", "06:00", EVERY_DAY).unwrap();
    assert_eq!(c.due(at(2, 5, 0), at(2, 6, 30)).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enabling_again_or_removing_forgets_the_dismissal() {
    let mut a = Alarms::default();
    let id = a.add("Wake", "07:30", EVERY_DAY).unwrap();
    a.dismiss(id, at(2, 7, 30));
    assert!(a.is_dismissed(id, at(2, 7, 30)));
    a.set_enabled(id, false).unwrap();
    a.set_enabled(id, true).unwrap();
    assert!(!a.is_dismissed(id, at(2, 7, 30)), "switching it on again is a new start");
    a.dismiss(id, at(2, 7, 30));
    a.remove(id).unwrap();
    let again = a.add("New", "07:30", EVERY_DAY).unwrap();
    assert!(!a.is_dismissed(again, at(2, 7, 30)), "a new alarm does not inherit a dismissal by id");
}

#[test]
fn a_dismissal_older_than_a_week_is_dropped_and_the_last_occurrence_is_found() {
    let mut a = Alarms::default();
    let id = a.add("Wake", "07:30", EVERY_DAY).unwrap();
    a.dismiss(id, at(1, 7, 30));
    a.dismiss(id, at(10, 7, 30));
    assert!(!a.is_dismissed(id, at(1, 7, 30)), "a week old: dropped");
    assert!(a.is_dismissed(id, at(10, 7, 30)));
    // the timer starts a moment late: what it rings for is the 07:30 that just came due
    assert_eq!(a.get(id).unwrap().last_fire_at_or_before(at(10, 7, 30)), Some(at(10, 7, 30)));
    assert_eq!(a.get(id).unwrap().last_fire_at_or_before(at(10, 7, 31)), Some(at(10, 7, 30)));
    assert_eq!(a.get(id).unwrap().last_fire_at_or_before(at(10, 7, 29)), Some(at(9, 7, 30)));
}

#[test]
fn the_alarm_card_enters_over_the_slow_token() {
    assert_eq!(sankasi_clock::alarms::ALARM_NOTIFICATION_ENTER_MS, 360);
}
