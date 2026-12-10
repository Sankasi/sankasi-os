//! Sankasi OS clock: command line entry points of the app (the window comes with the design team's design).
//!   --world                 print the world clocks now
//!   --alarms-install        make the user's systemd timers match the alarms
//!   --fire-alarm ID         ring alarm ID (a timer starts this): wake the screen, play the tone, offer Dismiss and Snooze
//!   --snooze-alarm ID       snooze alarm ID by the snooze length (a one-shot timer that wakes the computer)
use chrono::{Local, Utc};
use sankasi_clock::alarms::{self, Alarms, Ring, Ringer};
use sankasi_clock::worldclock::{local_zone_id, WorldClocks};
use std::path::{Path, PathBuf};

mod a11y;
mod app;
mod ringer;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod bl4150_tests;
#[cfg(test)]
mod bl4149_tests;

pub(crate) fn units_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("."));
    base.join("systemd/user")
}

pub(crate) fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "sankasi-clock".into())
}

/// `--world`: one line a clock.
pub fn world_text(w: &WorldClocks, now: chrono::DateTime<Utc>, local: &str) -> String {
    w.entries(now, local).iter().map(|e| format!("{:<20} {}  {}  {}\n", e.name, e.time, e.offset, e.day)).collect()
}

/// `--fire-alarm`: the alarm's ring through `ringer`; Err when there is no such alarm.
pub fn fire_alarm(state: &Path, id: u32, ringer: &mut dyn Ringer) -> Result<Vec<String>, String> {
    let mut alarms = Alarms::load(state);
    let a = alarms.get(id).ok_or_else(|| format!("no alarm {id}"))?.clone();
    // a one-off switches itself off once it has rung (and its timer goes at the next install)
    if !a.days.iter().any(|d| *d) {
        let _ = alarms.set_enabled(id, false);
        alarms.save(state).map_err(|e| e.to_string())?;
    }
    let ring = Ring { id, label: a.label.clone(), tone: a.tone.clone(), at: Local::now().naive_local() };
    Ok(alarms::fire(&ring, ringer))
}

/// `--snooze-alarm`: when it will ring again, and the systemd-run arguments that make it so.
pub(crate) fn snooze_alarm(state: &Path, id: u32, now: chrono::NaiveDateTime) -> Result<(chrono::NaiveDateTime, Vec<String>), String> {
    let mut alarms = Alarms::load(state);
    let until = alarms.snooze(id, now).map_err(|e| e.to_string())?;
    alarms.save(state).map_err(|e| e.to_string())?;
    Ok((until, alarms::snooze_timer_args(id, alarms.snooze_minutes, &exe())))
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = Alarms::default_path();
    let id = |i: usize| args.get(i).and_then(|s| s.parse::<u32>().ok());
    let code = match args.first().map(String::as_str) {
        Some("--world") => {
            print!("{}", world_text(&WorldClocks::load(&WorldClocks::default_path()), Utc::now(), &local_zone_id()));
            0
        }
        Some("--alarms-install") => match alarms::install(&Alarms::load(&state), &units_dir(), &exe(), Local::now().naive_local()) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("sankasi-clock: {e}");
                1
            }
        },
        Some("--fire-alarm") => match id(1) {
            Some(i) => match fire_alarm(&state, i, &mut ringer::System::new(i)) {
                Ok(problems) => {
                    for p in &problems {
                        eprintln!("sankasi-clock: {p}");
                    }
                    // BL3462: the occurrence this ring is for (a dismissal is of that one, not of the alarm)
                    let now = Local::now().naive_local();
                    let at = Alarms::load(&state).get(i).and_then(|a| a.last_fire_at_or_before(now)).unwrap_or(now);
                    ringer::wait_for_answer(i, at, &state)
                }
                Err(e) => {
                    eprintln!("sankasi-clock: {e}");
                    1
                }
            },
            None => usage(),
        },
        Some("--snooze-alarm") => match id(1) {
            Some(i) => match snooze_alarm(&state, i, Local::now().naive_local()) {
                Ok((until, run)) => {
                    let ok = std::process::Command::new("systemd-run").args(&run).status().map(|s| s.success()).unwrap_or(false);
                    println!("snoozed until {}", until.format("%H:%M"));
                    if ok { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("sankasi-clock: {e}");
                    1
                }
            },
            None => usage(),
        },
        // BL3314: check for alarms missed during suspend and fire them with a summary notification.
        // The compositor calls this on resume; `since` is the suspend timestamp (epoch seconds).
        Some("--check-missed") => match id(1) {
            Some(since_epoch) => {
                #[allow(deprecated)] // BL4845 warnings sweep
                let since = chrono::NaiveDateTime::from_timestamp_opt(since_epoch as i64, 0)
                    .unwrap_or_else(|| Local::now().naive_local());
                let now = Local::now().naive_local();
                match check_missed(&state, since, now, &mut ringer::System::new(0)) {
                    Ok(n) => {
                        if n > 0 {
                            log::info!("BL3314: fired {n} missed alarm(s) after suspend");
                        }
                        0
                    }
                    Err(e) => {
                        eprintln!("sankasi-clock: {e}");
                        1
                    }
                }
            }
            None => usage(),
        },
        Some("--version") => {
            println!("sankasi-clock {}", env!("CARGO_PKG_VERSION"));
            0
        }
        _ => {
            app::run();
            0
        }
    };
    std::process::exit(code);
}

/// BL3314: detect and fire alarms missed during suspend, then send a summary notification.
pub fn check_missed(state: &Path, since: chrono::NaiveDateTime, now: chrono::NaiveDateTime, ringer: &mut dyn Ringer) -> Result<usize, String> {
    let mut alarms = Alarms::load(state);
    let missed = alarms.missed_during_suspend(since, now);
    if missed.is_empty() {
        return Ok(0);
    }
    // Fire each missed alarm (wake screen, play tone, show notification).
    for ring in &missed {
        let problems = alarms::fire(ring, ringer);
        for p in &problems {
            eprintln!("sankasi-clock: missed alarm {}: {p}", ring.id);
        }
        // Disable one-off alarms that were missed (they've now been surfaced).
        if !alarms.get(ring.id).map(|a| a.days.iter().any(|d| *d)).unwrap_or(false) {
            let _ = alarms.set_enabled(ring.id, false);
        }
    }
    alarms.save(state).map_err(|e| e.to_string())?;
    // Send a summary notification listing all missed alarms.
    let summary = Alarms::missed_summary(&missed);
    let _ = send_missed_summary(&summary, missed.len());
    Ok(missed.len())
}

/// BL3314: send a missed-alarm summary notification via D-Bus.
fn send_missed_summary(body: &str, count: usize) -> Result<(), String> {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::Value;
    use std::collections::HashMap;

    let conn = Connection::session().map_err(|e| e.to_string())?;
    let proxy = Proxy::new(&conn, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications").map_err(|e| e.to_string())?;
    let title = format!("{} missed alarm{}", count, if count == 1 { "" } else { "s" });
    let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", Value::from("sankasi-clock"))]);
    let actions: Vec<&str> = Vec::new();
    let _: u32 = proxy.call("Notify", &("Clock", 0u32, "alarm-clock", title.as_str(), body, actions, hints, 0i32)).map_err(|e| e.to_string())?;
    Ok(())
}

fn usage() -> i32 {
    eprintln!("usage: sankasi-clock [--world | --alarms-install | --fire-alarm ID | --snooze-alarm ID | --check-missed SINCE_EPOCH]");
    2
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[derive(Default)]
    struct Rec(Vec<String>);
    impl Ringer for Rec {
        fn wake_screen(&mut self) -> Result<(), String> { self.0.push("wake".into()); Ok(()) }
        fn play_tone(&mut self, t: &str) -> Result<(), String> { self.0.push(format!("tone:{t}")); Ok(()) }
        fn show(&mut self, r: &Ring) -> Result<(), String> { self.0.push(format!("show:{}", r.label)); Ok(()) }
    }

    #[test]
    fn bl2889_fire_alarm_rings_and_a_one_off_switches_off() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        let mut s = Alarms::default();
        let once = s.add("Dentist", "09:00", [false; 7]).unwrap();
        let rep = s.add("Work", "07:30", [true; 7]).unwrap();
        s.save(&p).unwrap();
        let mut r = Rec::default();
        assert!(fire_alarm(&p, once, &mut r).unwrap().is_empty());
        assert_eq!(r.0, ["wake", "tone:Bell", "show:Dentist"]);
        assert!(!Alarms::load(&p).get(once).unwrap().enabled);
        fire_alarm(&p, rep, &mut Rec::default()).unwrap();
        assert!(Alarms::load(&p).get(rep).unwrap().enabled);
        assert!(fire_alarm(&p, 99, &mut Rec::default()).is_err());
    }

    #[test]
    fn bl2889_snooze_alarm_names_the_timer() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        let mut s = Alarms::default();
        let id = s.add("Up", "07:00", [true; 7]).unwrap();
        s.save(&p).unwrap();
        let now = chrono::NaiveDate::from_ymd_opt(2026, 1, 12).unwrap().and_hms_opt(7, 0, 0).unwrap();
        let (until, args) = snooze_alarm(&p, id, now).unwrap();
        assert_eq!(until.format("%H:%M").to_string(), "07:10");
        assert!(args.contains(&"--on-active=10m".to_string()) && args.contains(&"--timer-property=WakeSystem=true".to_string()));
    }

    #[test]
    fn bl2888_world_text_lists_local_first() {
        let mut w = WorldClocks::default();
        w.add("Asia/Tokyo", "UTC").unwrap();
        let t = world_text(&w, Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap(), "UTC");
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].contains("12:00") && lines[1].contains("Tokyo") && lines[1].contains("21:00") && lines[1].contains("UTC+9"));
    }
}
