//! BL2888 to BL2892: world clocks, alarms, timers, the stopwatch, the time zone picker.

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use sankasi_clock::alarms::{self, Alarm, Alarms, Ring, Ringer, DEFAULT_SNOOZE};
use sankasi_clock::stopwatch::{self, Stopwatch};
use sankasi_clock::timers::{self, Timers};
use sankasi_clock::tz_search::{select, Database, Recents};
use sankasi_clock::worldclock::{offset_text, WorldClocks};

fn utc(y: i32, m: u32, d: u32, h: u32, mi: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap()
}
fn at(y: i32, m: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, mi, 0).unwrap()
}
fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("sk-clock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

// ---- BL2888 world clocks ----

#[test]
fn bl2888_offsets_tokyo_new_york_london() {
    let mut w = WorldClocks::default();
    for z in ["Asia/Tokyo", "America/New_York", "Europe/London"] {
        w.add(z, "UTC").unwrap();
    }
    // January: New York is on standard time, London on GMT
    let e = w.entries(utc(2026, 1, 15, 12, 0), "UTC");
    let by = |tz: &str| e.iter().find(|x| x.tz == tz).unwrap().clone();
    assert_eq!(by("Asia/Tokyo").offset, "UTC+9");
    assert_eq!(by("Asia/Tokyo").time, "21:00");
    assert_eq!(by("America/New_York").offset, "UTC-5");
    assert_eq!(by("America/New_York").time, "07:00");
    assert_eq!(by("Europe/London").offset, "UTC");
    assert_eq!(by("Europe/London").name, "London");
    assert_eq!(by("America/New_York").name, "New York");
    // July: daylight saving moves both
    let e = w.entries(utc(2026, 7, 15, 12, 0), "UTC");
    let by = |tz: &str| e.iter().find(|x| x.tz == tz).unwrap().clone();
    assert_eq!(by("America/New_York").offset, "UTC-4");
    assert_eq!(by("Europe/London").offset, "UTC+1");
    assert_eq!(by("Asia/Tokyo").offset, "UTC+9");
}

#[test]
fn bl2888_local_first_and_day_marker() {
    let mut w = WorldClocks::default();
    w.add("Asia/Tokyo", "America/New_York").unwrap();
    let e = w.entries(utc(2026, 1, 15, 20, 0), "America/New_York");
    assert!(e[0].local && e[0].tz == "America/New_York");
    assert_eq!(e[0].day, "Today");
    assert_eq!(e[1].day, "Tomorrow"); // 15:00 in New York is 05:00 the next day in Tokyo
}

#[test]
fn bl2888_offset_text_with_half_hours() {
    assert_eq!(offset_text(19800), "UTC+5:30");
    assert_eq!(offset_text(-12600), "UTC-3:30");
    assert_eq!(offset_text(0), "UTC");
}

#[test]
fn bl2888_local_zone_is_not_added_twice_and_unknown_is_refused() {
    let mut w = WorldClocks::default();
    assert!(w.add("Europe/London", "Europe/London").is_err());
    assert!(w.add("Mars/Olympus", "UTC").is_err());
    w.add("Asia/Tokyo", "UTC").unwrap();
    assert!(w.add("Asia/Tokyo", "UTC").is_err());
}

#[test]
fn bl2888_drag_order_persists() {
    let dir = tmp("drag");
    let path = dir.join("clock.json");
    let mut w = WorldClocks::default();
    for z in ["Asia/Tokyo", "America/New_York", "Europe/London"] {
        w.add(z, "UTC").unwrap();
    }
    w.move_to("Europe/London", 0).unwrap();
    w.save(&path).unwrap();
    let back = WorldClocks::load(&path);
    assert_eq!(back.zones, ["Europe/London", "Asia/Tokyo", "America/New_York"]);
    // the local time stays first however the rest are dragged
    assert!(back.entries(utc(2026, 1, 1, 0, 0), "UTC")[0].local);
    w.remove("Asia/Tokyo").unwrap();
    assert!(w.remove("Asia/Tokyo").is_err());
}

#[test]
fn bl2888_hands() {
    let (h, m) = sankasi_clock::worldclock::hand_angles(3, 0);
    assert!((h - 90.0).abs() < 0.01 && m.abs() < 0.01);
    let (h, m) = sankasi_clock::worldclock::hand_angles(6, 30);
    assert!((h - 195.0).abs() < 0.01 && (m - 180.0).abs() < 0.01);
}

// ---- BL2892 picker ----

fn db() -> Database {
    Database::system()
}

#[test]
fn bl2892_zur_finds_zurich_first_and_search_is_case_and_accent_blind() {
    let hits = db().search("zur", utc(2026, 1, 15, 12, 0));
    assert_eq!(hits[0].zone.city, "Z\u{fc}rich");
    assert_eq!(hits[0].zone.id, "Europe/Zurich");
    assert_eq!(db().search("TOKYO", utc(2026, 1, 15, 12, 0))[0].zone.id, "Asia/Tokyo");
    assert_eq!(db().search("tokyo", utc(2026, 1, 15, 12, 0))[0].zone.id, "Asia/Tokyo");
    assert_eq!(db().search("zurich", utc(2026, 1, 15, 12, 0))[0].zone.id, "Europe/Zurich");
}

#[test]
fn bl2892_hit_shows_current_time_and_offset() {
    let h = &db().search("tokyo", utc(2026, 1, 15, 12, 0))[0];
    assert_eq!(h.time, "21:00");
    assert_eq!(h.offset, "UTC+9");
}

#[test]
fn bl2892_search_by_country_region_and_offset() {
    let tables = "JP\t+3541+13946\tAsia/Tokyo\nCH\t+4723+00832\tEurope/Zurich\n";
    let iso = "JP\tJapan\nCH\tSwitzerland\n";
    let d = Database::from_tables(tables, iso);
    let now = utc(2026, 1, 15, 12, 0);
    assert!(d.search("japan", now).iter().any(|h| h.zone.id == "Asia/Tokyo"));
    assert!(d.search("switz", now).iter().any(|h| h.zone.id == "Europe/Zurich"));
    assert!(d.search("+9", now).iter().any(|h| h.zone.id == "Asia/Tokyo"));
    assert!(d.search("zzzzqq", now).is_empty());
    assert!(d.search("", now).is_empty());
}

#[test]
fn bl2892_select_adds_the_clock_and_a_chip() {
    let mut w = WorldClocks::default();
    let mut r = Recents::default();
    select(&mut w, &mut r, "Europe/Zurich", "UTC").unwrap();
    assert_eq!(w.zones, ["Europe/Zurich"]);
    assert_eq!(r.0, ["Europe/Zurich"]);
    // already there: neither changes
    assert!(select(&mut w, &mut r, "Europe/Zurich", "UTC").is_err());
    assert_eq!(r.0.len(), 1);
}

#[test]
fn bl2892_recents_newest_first_five_no_repeats() {
    let mut r = Recents::default();
    for z in ["A/1", "A/2", "A/3", "A/4", "A/5", "A/6"] {
        r.push(z);
    }
    assert_eq!(r.0, ["A/6", "A/5", "A/4", "A/3", "A/2"]);
    r.push("A/3");
    assert_eq!(r.0[0], "A/3");
    assert_eq!(r.0.len(), 5);
}

// ---- BL2889 alarms ----

const WEEKDAYS: [bool; 7] = [true, true, true, true, true, false, false];

#[test]
fn bl2889_time_must_be_24_hour_hh_mm() {
    assert_eq!(alarms::parse_time("07:30").unwrap(), (7, 30));
    assert_eq!(alarms::parse_time("23:59").unwrap(), (23, 59));
    for bad in ["24:00", "7:60", "0730", "", "ab:cd", "7:30 pm", "-1:00"] {
        assert!(alarms::parse_time(bad).is_err(), "{bad}");
    }
}

#[test]
fn bl2889_repeat_days_and_next_fire() {
    let a = Alarm::new(1, "Work", "07:30", WEEKDAYS).unwrap();
    assert_eq!(a.repeat_text(), "Weekdays");
    // Friday 2026-01-09 08:00: the next one is Monday the 12th
    assert_eq!(a.next_fire(at(2026, 1, 9, 8, 0)), Some(at(2026, 1, 12, 7, 30)));
    // Friday 07:00: the same morning
    assert_eq!(a.next_fire(at(2026, 1, 9, 7, 0)), Some(at(2026, 1, 9, 7, 30)));
    // strictly after: at 07:30 exactly it has rung
    assert_eq!(a.next_fire(at(2026, 1, 9, 7, 30)), Some(at(2026, 1, 12, 7, 30)));
    assert_eq!(Alarm::new(2, "", "06:00", [true; 7]).unwrap().repeat_text(), "Every day");
    assert_eq!(Alarm::new(3, "", "06:00", [false; 7]).unwrap().repeat_text(), "Once");
    assert_eq!(Alarm::new(4, "", "06:00", [false, false, false, false, false, true, true]).unwrap().repeat_text(), "Weekends");
    assert_eq!(Alarm::new(5, "", "06:00", [true, false, true, false, false, false, false]).unwrap().repeat_text(), "Mon, Wed");
}

#[test]
fn bl2889_one_shot_switches_itself_off_after_ringing() {
    let mut s = Alarms::default();
    let id = s.add("Dentist", "09:00", [false; 7]).unwrap();
    let rings = s.due(at(2026, 1, 9, 8, 59), at(2026, 1, 9, 9, 0));
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].id, id);
    assert!(!s.get(id).unwrap().enabled);
    // it does not ring again
    assert!(s.due(at(2026, 1, 9, 9, 0), at(2026, 1, 10, 9, 5)).is_empty());
}

#[test]
fn bl2889_repeating_alarm_stays_on_and_disabled_one_is_silent() {
    let mut s = Alarms::default();
    let a = s.add("Work", "07:30", WEEKDAYS).unwrap();
    let b = s.add("Gym", "07:30", WEEKDAYS).unwrap();
    s.set_enabled(b, false).unwrap();
    let rings = s.due(at(2026, 1, 12, 7, 29), at(2026, 1, 12, 7, 30));
    assert_eq!(rings.iter().map(|r| r.id).collect::<Vec<_>>(), [a]);
    assert!(s.get(a).unwrap().enabled);
    // the weekend is quiet
    assert!(s.due(at(2026, 1, 10, 7, 29), at(2026, 1, 10, 7, 31)).is_empty());
}

#[test]
fn bl2889_snooze_default_ten_and_choices() {
    let mut s = Alarms::default();
    assert_eq!(s.snooze_minutes, DEFAULT_SNOOZE);
    assert_eq!(DEFAULT_SNOOZE, 10);
    for m in [5, 10, 15, 30] {
        s.set_snooze(m).unwrap();
    }
    assert!(s.set_snooze(7).is_err());
    s.set_snooze(5).unwrap();
    let id = s.add("Up", "07:00", WEEKDAYS).unwrap();
    let until = s.snooze(id, at(2026, 1, 12, 7, 0)).unwrap();
    assert_eq!(until, at(2026, 1, 12, 7, 5));
    assert!(s.due(at(2026, 1, 12, 7, 0), at(2026, 1, 12, 7, 4)).is_empty());
    let rings = s.due(at(2026, 1, 12, 7, 4), at(2026, 1, 12, 7, 5));
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].at, until);
    // dismissing a snoozed alarm cancels the re-ring
    s.snooze(id, at(2026, 1, 12, 8, 0)).unwrap();
    s.dismiss(id, at(2026, 1, 12, 7, 0));
    assert!(s.due(at(2026, 1, 12, 8, 0), at(2026, 1, 12, 8, 30)).is_empty());
}

#[test]
fn bl2889_persists() {
    let dir = tmp("alarms");
    let p = dir.join("a.json");
    let mut s = Alarms::default();
    s.add("Work", "07:30", WEEKDAYS).unwrap();
    s.set_snooze(15).unwrap();
    s.save(&p).unwrap();
    let back = Alarms::load(&p);
    assert_eq!(back, s);
    assert_eq!(Alarms::load(&dir.join("nope.json")), Alarms::default());
}

#[test]
fn bl2889_timer_unit_wakes_the_system() {
    let a = Alarm::new(7, "Work", "07:30", WEEKDAYS).unwrap();
    let (name, timer, service) = alarms::timer_units(&a, "/usr/bin/sankasi-clock", at(2026, 1, 9, 8, 0));
    assert_eq!(name, "sankasi-clock-alarm-7");
    assert!(timer.contains("WakeSystem=true"));
    assert!(timer.contains("OnCalendar=Mon,Tue,Wed,Thu,Fri 07:30:00"));
    assert!(service.contains("ExecStart=/usr/bin/sankasi-clock --fire-alarm 7"));
    let once = Alarm::new(8, "", "09:00", [false; 7]).unwrap();
    let (_, t, _) = alarms::timer_units(&once, "x", at(2026, 1, 9, 10, 0));
    assert!(t.contains("OnCalendar=2026-01-10 09:00:00"));
    let every = Alarm::new(9, "", "06:00", [true; 7]).unwrap();
    assert!(alarms::timer_units(&every, "x", at(2026, 1, 9, 10, 0)).1.contains("OnCalendar=*-*-* 06:00:00"));
    assert!(alarms::snooze_timer_args(7, 10, "/x").contains(&"--timer-property=WakeSystem=true".to_string()));
    assert!(alarms::snooze_timer_args(7, 10, "/x").contains(&"--on-active=10m".to_string()));
}

#[derive(Default)]
struct Rec {
    calls: Vec<String>,
    fail_wake: bool,
}
impl Ringer for Rec {
    fn wake_screen(&mut self) -> Result<(), String> {
        self.calls.push("wake".into());
        if self.fail_wake { Err("no compositor".into()) } else { Ok(()) }
    }
    fn play_tone(&mut self, tone: &str) -> Result<(), String> {
        self.calls.push(format!("tone:{tone}"));
        Ok(())
    }
    fn show(&mut self, r: &Ring) -> Result<(), String> {
        self.calls.push(format!("show:{}", r.label));
        Ok(())
    }
}

#[test]
fn bl2889_ringing_wakes_the_screen_first_then_tone_then_buttons() {
    let r = Ring { id: 1, label: "Work".into(), tone: "Bell".into(), at: at(2026, 1, 12, 7, 30) };
    let mut rec = Rec::default();
    assert!(alarms::fire(&r, &mut rec).is_empty());
    assert_eq!(rec.calls, ["wake", "tone:Bell", "show:Work"]);
    // a failing screen wake does not silence the tone
    let mut rec = Rec { fail_wake: true, ..Default::default() };
    let problems = alarms::fire(&r, &mut rec);
    assert_eq!(problems, ["no compositor"]);
    assert_eq!(rec.calls, ["wake", "tone:Bell", "show:Work"]);
}

#[test]
fn bl2889_install_with_fake_systemctl() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp("install");
    let log = dir.join("log");
    let fake = dir.join("systemctl");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$@\" >> {}\n", log.display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    // the fake must be fully written before it runs (ETXTBSY); a fresh file written and closed above is.
    let units = dir.join("units");
    let mut s = Alarms::default();
    let a = s.add("Work", "07:30", WEEKDAYS).unwrap();
    let b = s.add("Off", "08:00", WEEKDAYS).unwrap();
    s.set_enabled(b, false).unwrap();
    std::env::set_var("SANKASI_SYSTEMCTL", &fake);
    let res = (|| {
        for _ in 0..5 {
            match alarms::install(&s, &units, "/bin/clock", at(2026, 1, 9, 8, 0)) {
                Err(e) if e.contains("busy") || e.contains("os error 26") => std::thread::sleep(std::time::Duration::from_millis(50)),
                other => return other,
            }
        }
        alarms::install(&s, &units, "/bin/clock", at(2026, 1, 9, 8, 0))
    })();
    std::env::remove_var("SANKASI_SYSTEMCTL");
    res.unwrap();
    assert!(units.join(format!("sankasi-clock-alarm-{a}.timer")).exists());
    assert!(!units.join(format!("sankasi-clock-alarm-{b}.timer")).exists());
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.contains("--user daemon-reload"));
    assert!(calls.contains(&format!("--user enable --now sankasi-clock-alarm-{a}.timer")));
    // turning it off removes the timer and disables it
    s.set_enabled(a, false).unwrap();
    std::env::set_var("SANKASI_SYSTEMCTL", &fake);
    alarms::install(&s, &units, "/bin/clock", at(2026, 1, 9, 8, 0)).unwrap();
    std::env::remove_var("SANKASI_SYSTEMCTL");
    assert!(!units.join(format!("sankasi-clock-alarm-{a}.timer")).exists());
    assert!(std::fs::read_to_string(&log).unwrap().contains(&format!("--user disable --now sankasi-clock-alarm-{a}.timer")));
}

// ---- BL2890 timers ----

#[test]
fn bl2890_presets() {
    assert_eq!(timers::PRESET_MINUTES, [1, 3, 5, 10, 30]);
}

#[test]
fn bl2890_countdown_and_format() {
    let mut t = Timers::new();
    let id = t.start(3, "Tea", 1_000);
    assert_eq!(t.remaining(id, 1_000), 180_000);
    assert_eq!(timers::format_remaining(t.remaining(id, 1_000)), "03:00");
    assert_eq!(timers::format_remaining(t.remaining(id, 1_000 + 173_000)), "00:07");
    assert_eq!(timers::format_remaining(3_725_000), "1:02:05");
    assert_eq!(timers::format_remaining(2_500), "00:03");
    assert_eq!(timers::format_remaining(0), "00:00");
}

#[test]
fn bl2890_progress_for_the_ring() {
    let mut t = Timers::new();
    let id = t.start(10, "", 0);
    assert!(t.progress(id, 0).abs() < 1e-6);
    assert!((t.progress(id, 300_000) - 0.5).abs() < 1e-6);
    assert!((t.progress(id, 600_000) - 1.0).abs() < 1e-6);
}

#[test]
fn bl2890_several_at_once_finish_in_order_into_history() {
    let mut t = Timers::new();
    let a = t.start(5, "Pasta", 0);
    let b = t.start(1, "Egg", 0);
    let c = t.start(30, "Bread", 0);
    assert_eq!(t.next_end(), Some(60_000));
    assert!(t.tick(59_999).is_empty());
    let d = t.tick(60_000);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].id, b);
    assert_eq!(d[0].label, "Egg");
    let d = t.tick(300_000);
    assert_eq!(d[0].id, a);
    assert_eq!(t.list.len(), 1);
    assert_eq!(t.list[0].id, c);
    // newest first
    assert_eq!(t.history.iter().map(|f| f.id).collect::<Vec<_>>(), [a, b]);
}

#[test]
fn bl2890_pause_resume_keeps_the_time_left() {
    let mut t = Timers::new();
    let id = t.start(5, "", 0);
    assert!(t.pause(id, 100_000));
    assert!(!t.pause(id, 100_000)); // already paused
    assert_eq!(t.remaining(id, 900_000), 200_000);
    assert!(t.tick(900_000).is_empty()); // a paused timer does not run out
    assert!(t.resume(id, 1_000_000));
    assert_eq!(t.remaining(id, 1_050_000), 150_000);
    assert_eq!(t.tick(1_200_000).len(), 1);
}

#[test]
fn bl2890_default_label_and_remove() {
    let mut t = Timers::new();
    let id = t.start(5, "", 0);
    assert_eq!(t.get(id).unwrap().label, "5:00 timer");
    assert!(t.remove(id));
    assert!(!t.remove(id));
}

// ---- BL2891 stopwatch ----

#[test]
fn bl2891_format_to_ten_ms() {
    assert_eq!(stopwatch::format(0), "00:00.00");
    assert_eq!(stopwatch::format(1_234), "00:01.23");
    assert_eq!(stopwatch::format(65_050), "01:05.05");
    assert_eq!(stopwatch::format(3_661_990), "61:01.99");
}

#[test]
fn bl2891_start_stop_resume_laps_reset() {
    let mut s = Stopwatch::new();
    assert!(s.lap(0).is_none()); // no lap while stopped
    s.start(1_000);
    assert_eq!(s.elapsed(1_000), 0);
    assert_eq!(s.elapsed(3_457), 2_450); // 10 ms steps
    let l1 = s.lap(3_000).unwrap();
    assert_eq!((l1.index, l1.split, l1.total), (1, 2_000, 2_000));
    let l2 = s.lap(6_500).unwrap();
    assert_eq!((l2.index, l2.split, l2.total), (2, 3_500, 5_500));
    s.stop(7_000);
    assert!(!s.running());
    assert_eq!(s.elapsed(99_000), 6_000); // stopped: time stands still
    s.start(10_000);
    assert_eq!(s.elapsed(11_000), 7_000); // resumes where it left off
    s.reset();
    assert_eq!(s.elapsed(20_000), 0);
    assert!(s.laps.is_empty());
    assert!(!s.running());
}

#[test]
fn bl2891_csv() {
    let mut s = Stopwatch::new();
    s.start(0);
    s.lap(1_500);
    s.lap(4_000);
    assert_eq!(s.laps_csv(), "Lap,Split,Total\n1,00:01.50,00:01.50\n2,00:02.50,00:04.00\n");
}

/// BL3152: 3 laps export to CSV with header + 3 data rows; split and cumulative
/// times match the UI display to centisecond precision.
#[test]
fn bl3152_export_three_laps_csv_has_header_and_correct_times() {
    let mut s = Stopwatch::new();
    s.start(0);
    // Lap 1: 2.30 s elapsed → split 00:02.30, total 00:02.30
    s.lap(2_300);
    // Lap 2: 5.70 s elapsed → split 00:03.40 (5.70 - 2.30), total 00:05.70
    s.lap(5_700);
    // Lap 3: 12.05 s elapsed → split 00:06.35 (12.05 - 5.70), total 00:12.05
    s.lap(12_050);

    let csv = s.laps_csv();
    let lines: Vec<&str> = csv.lines().collect();

    // Header row
    assert_eq!(lines[0], "Lap,Split,Total", "BL3152: CSV must start with header row");
    // Exactly 3 data rows
    assert_eq!(lines.len(), 4, "BL3152: CSV must have header + 3 data rows, got {}", lines.len());
    // Lap 1: split 00:02.30, total 00:02.30
    assert_eq!(lines[1], "1,00:02.30,00:02.30", "BL3152: lap 1 split and total");
    // Lap 2: split 00:03.40, total 00:05.70
    assert_eq!(lines[2], "2,00:03.40,00:05.70", "BL3152: lap 2 split and total");
    // Lap 3: split 00:06.35, total 00:12.05
    assert_eq!(lines[3], "3,00:06.35,00:12.05", "BL3152: lap 3 split and total");
}

#[test]
fn bl2891_tracks_the_wall_clock_within_20_ms() {
    let t0 = std::time::Instant::now();
    let mut s = Stopwatch::new();
    s.start(0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let wall = t0.elapsed().as_millis() as u64;
    let shown = s.elapsed(wall);
    assert!(wall.abs_diff(shown) <= 20, "wall {wall} ms shown {shown} ms");
}
