//! Alarms (BL2889): a time (24 hour), a label, the days it repeats, a tone and a switch. Each enabled alarm is a systemd user timer that
//! wakes the computer (`WakeSystem=true`) and starts `sankasi-clock --fire-alarm ID`, so it survives a reboot and rings with the screen
//! asleep or the system suspended. Ringing wakes the screen, plays the tone at the alert volume and offers Dismiss and Snooze (5, 10,
//! 15 or 30 minutes; 10 by default); a snooze is a one-shot timer.

use chrono::{Datelike, Duration, NaiveDateTime, NaiveTime, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SNOOZE_CHOICES: [u32; 4] = [5, 10, 15, 30];
pub const DEFAULT_SNOOZE: u32 = 10;
pub const TONES: [&str; 3] = ["Bell", "Chime", "Radar"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: u32,
    pub label: String,
    pub hour: u32,
    pub minute: u32,
    /// Monday first: the days it repeats on; none ticked is a one-off (the next time the clock reaches it)
    pub days: [bool; 7],
    pub tone: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlarmError {
    BadTime(String),
    NotFound,
    BadSnooze(u32),
}

impl std::fmt::Display for AlarmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AlarmError::BadTime(t) => write!(f, "\u{201c}{t}\u{201d} is not a time (HH:MM, 24 hour)"),
            AlarmError::NotFound => write!(f, "No such alarm"),
            AlarmError::BadSnooze(m) => write!(f, "{m} minutes is not a snooze choice (5, 10, 15 or 30)"),
        }
    }
}

/// "07:30" -> (7, 30): the time picker's text.
pub fn parse_time(s: &str) -> Result<(u32, u32), AlarmError> {
    let bad = || AlarmError::BadTime(s.into());
    let (h, m) = s.trim().split_once(':').ok_or_else(bad)?;
    let (h, m): (u32, u32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    if h > 23 || m > 59 || h.to_string().len() > 2 || m.to_string().len() > 2 {
        return Err(bad());
    }
    Ok((h, m))
}

const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

impl Alarm {
    pub fn new(id: u32, label: &str, time: &str, days: [bool; 7]) -> Result<Alarm, AlarmError> {
        let (hour, minute) = parse_time(time)?;
        Ok(Alarm { id, label: label.into(), hour, minute, days, tone: TONES[0].into(), enabled: true })
    }

    // BL9679: use shared 12/24-hour formatter so alarm times respect
    // the user's clock_format_24h preference instead of always 24-hour.
    pub fn time_text(&self) -> String {
        sankasi_ui::time_format::format_time_from_parts(self.hour, self.minute)
    }

    /// "Weekdays", "Every day", "Mon, Wed" or "Once".
    pub fn repeat_text(&self) -> String {
        let on: Vec<&str> = (0..7).filter(|i| self.days[*i]).map(|i| DAY_NAMES[i]).collect();
        match on.len() {
            0 => "Once".into(),
            7 => "Every day".into(),
            5 if self.days[..5].iter().all(|d| *d) => "Weekdays".into(),
            2 if self.days[5] && self.days[6] => "Weekends".into(),
            _ => on.join(", "),
        }
    }

    /// The first time after `after` (strictly) the alarm rings.
    pub fn next_fire(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        let t = NaiveTime::from_hms_opt(self.hour, self.minute, 0)?;
        for d in 0..8 {
            let day = after.date() + Duration::days(d);
            let at = day.and_time(t);
            let ok = !self.days.iter().any(|x| *x) || self.days[weekday_index(day.weekday())];
            if ok && at > after {
                return Some(at);
            }
        }
        None
    }

    /// The occurrence this alarm last came due at or before `now` (within the last 8 days): what a timer that starts a moment late is ringing
    /// for. None for a one-off that has not come due.
    pub fn last_fire_at_or_before(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let mut last = None;
        let mut cursor = now - Duration::days(8);
        while let Some(at) = self.next_fire(cursor) {
            if at > now {
                break;
            }
            last = Some(at);
            cursor = at;
        }
        last
    }

    /// The `OnCalendar=` of its timer: "Mon,Tue 07:30:00", or "*-*-* 07:30:00" every day; a one-off is an absolute time (`next_fire`).
    pub fn on_calendar(&self, after: NaiveDateTime) -> String {
        let t = format!("{:02}:{:02}:00", self.hour, self.minute);
        let on: Vec<&str> = (0..7).filter(|i| self.days[*i]).map(|i| DAY_NAMES[i]).collect();
        match on.len() {
            0 => self.next_fire(after).map(|a| a.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_else(|| format!("*-*-* {t}")),
            7 => format!("*-*-* {t}"),
            _ => format!("{} {t}", on.join(",")),
        }
    }
}

fn weekday_index(w: Weekday) -> usize {
    w.num_days_from_monday() as usize
}

/// The alarms, the snooze length and the snoozes waiting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarms {
    pub alarms: Vec<Alarm>,
    pub snooze_minutes: u32,
    snoozed: Vec<(u32, NaiveDateTime)>,
    /// BL3462: the occurrences (alarm id, the time it was due) the person dismissed. Persisted, so after a reboot or a power-off the alarm
    /// that was dismissed does not ring again (a catch-up of a timer that fired while the machine was off, or the missed-alarm check at
    /// login) while its next occurrence still does: a daily alarm dismissed today rings tomorrow. Cleared when the alarm is edited,
    /// re-enabled or removed; entries older than a week are dropped when one is added.
    #[serde(default)]
    dismissed_at: Vec<(u32, NaiveDateTime)>,
    next_id: u32,
}

impl Default for Alarms {
    fn default() -> Self {
        Alarms { alarms: Vec::new(), snooze_minutes: DEFAULT_SNOOZE, snoozed: Vec::new(), dismissed_at: Vec::new(), next_id: 1 }
    }
}

/// An alarm ringing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub id: u32,
    pub label: String,
    pub tone: String,
    pub at: NaiveDateTime,
}

impl Alarms {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("."));
        base.join("sankasi/clock-alarms.json")
    }

    pub fn load(path: &Path) -> Alarms {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)
    }

    pub fn add(&mut self, label: &str, time: &str, days: [bool; 7]) -> Result<u32, AlarmError> {
        let id = self.next_id;
        let a = Alarm::new(id, label, time, days)?;
        self.next_id += 1;
        self.alarms.push(a);
        Ok(id)
    }

    pub fn get(&self, id: u32) -> Option<&Alarm> {
        self.alarms.iter().find(|a| a.id == id)
    }

    pub fn set_enabled(&mut self, id: u32, on: bool) -> Result<(), AlarmError> {
        self.alarms.iter_mut().find(|a| a.id == id).ok_or(AlarmError::NotFound)?.enabled = on;
        // BL3462: clearing dismissed when re-enabled so the alarm can fire again after reboot.
        if on { self.dismissed_at.retain(|(i, _)| *i != id); }
        Ok(())
    }

    pub fn remove(&mut self, id: u32) -> Result<(), AlarmError> {
        let n = self.alarms.len();
        self.alarms.retain(|a| a.id != id);
        self.snoozed.retain(|(i, _)| *i != id);
        // BL3462: clear dismissed state for removed alarm so the ID can be reused cleanly.
        self.dismissed_at.retain(|(i, _)| *i != id);
        if self.alarms.len() == n { Err(AlarmError::NotFound) } else { Ok(()) }
    }

    pub fn set_snooze(&mut self, minutes: u32) -> Result<(), AlarmError> {
        if !SNOOZE_CHOICES.contains(&minutes) {
            return Err(AlarmError::BadSnooze(minutes));
        }
        self.snooze_minutes = minutes;
        Ok(())
    }

    /// The alarms ringing between `since` (exclusive) and `now` (inclusive): their timers started `--fire-alarm`, which asks this. A
    /// one-off switches itself off; the snoozes whose time came ring again. BL3462: dismissed
    /// alarms are skipped so a stale alarm does not fire after reboot or power-off.
    pub fn due(&mut self, since: NaiveDateTime, now: NaiveDateTime) -> Vec<Ring> {
        let mut out = Vec::new();
        for a in &mut self.alarms {
            if !a.enabled {
                continue;
            }
            if let Some(at) = a.next_fire(since).filter(|at| *at <= now && !dismissed(&self.dismissed_at, a.id, *at)) {
                out.push(Ring { id: a.id, label: a.label.clone(), tone: a.tone.clone(), at });
                if !a.days.iter().any(|d| *d) {
                    a.enabled = false;
                }
            }
        }
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.snoozed).into_iter().partition(|(_, until)| *until <= now);
        self.snoozed = waiting;
        for (id, until) in ready {
            if let Some(a) = self.alarms.iter().find(|a| a.id == id) {
                out.push(Ring { id, label: a.label.clone(), tone: a.tone.clone(), at: until });
            }
        }
        out.sort_by_key(|r| (r.at, r.id));
        out
    }

    /// Snooze a ringing alarm: it rings again `snooze_minutes` from `now`. Returns when.
    pub fn snooze(&mut self, id: u32, now: NaiveDateTime) -> Result<NaiveDateTime, AlarmError> {
        self.get(id).ok_or(AlarmError::NotFound)?;
        let until = now + Duration::minutes(self.snooze_minutes as i64);
        self.snoozed.retain(|(i, _)| *i != id);
        self.snoozed.push((id, until));
        Ok(until)
    }

    /// BL3462: dismiss a ringing alarm and persist the dismissed state so it does not fire
    /// again after reboot or power-off. The dismissed flag is cleared when the alarm is
    /// re-enabled or removed.
    pub fn dismiss(&mut self, id: u32, at: NaiveDateTime) {
        self.snoozed.retain(|(i, _)| *i != id);
        let week_ago = at - Duration::days(7);
        self.dismissed_at.retain(|(_, t)| *t > week_ago);
        if !dismissed(&self.dismissed_at, id, at) {
            self.dismissed_at.push((id, at));
        }
    }

    /// Whether the occurrence of `id` due at `at` was dismissed.
    pub fn is_dismissed(&self, id: u32, at: NaiveDateTime) -> bool {
        dismissed(&self.dismissed_at, id, at)
    }

    /// BL3314: alarms that should have fired between `suspend_at` and `resume_at`
    /// but were missed because the system was suspended. Unlike `due()`, this does
    /// not disable one-off alarms (they still need to ring when the user sees the
    /// summary). Returns rings sorted by time.
    pub fn missed_during_suspend(&self, suspend_at: NaiveDateTime, resume_at: NaiveDateTime) -> Vec<Ring> {
        let mut out = Vec::new();
        for a in &self.alarms {
            if !a.enabled {
                continue;
            }
            // Walk forward from suspend_at to find all fire times within the suspend window.
            let mut cursor = suspend_at;
            while let Some(at) = a.next_fire(cursor) {
                if at > resume_at {
                    break;
                }
                if at > suspend_at && !dismissed(&self.dismissed_at, a.id, at) {
                    out.push(Ring { id: a.id, label: a.label.clone(), tone: a.tone.clone(), at });
                }
                cursor = at;
            }
        }
        // Also check snoozed alarms that expired during suspend.
        for (id, until) in &self.snoozed {
            if *until > suspend_at && *until <= resume_at {
                if let Some(a) = self.alarms.iter().find(|a| a.id == *id) {
                    out.push(Ring { id: *id, label: a.label.clone(), tone: a.tone.clone(), at: *until });
                }
            }
        }
        out.sort_by_key(|r| (r.at, r.id));
        out
    }

    /// BL3314: format a missed-alarm summary for the notification body.
    /// Each line: "HH:MM — Label" (or just "HH:MM" when label is empty).
    pub fn missed_summary(missed: &[Ring]) -> String {
        missed
            .iter()
            .map(|r| {
                // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
                let time = sankasi_ui::time_format::format_time_from_parts(r.at.hour(), r.at.minute());
                if r.label.is_empty() {
                    time.to_string()
                } else {
                    format!("{} — {}", time, r.label)
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Whether the occurrence of `id` at `at` is in the dismissed list (the same minute: a timer starts the ring a moment after its due time).
fn dismissed(list: &[(u32, NaiveDateTime)], id: u32, at: NaiveDateTime) -> bool {
    let minute = |t: NaiveDateTime| t.and_utc().timestamp().div_euclid(60);
    list.iter().any(|(i, t)| *i == id && minute(*t) == minute(at))
}

/// BL3314: alarm sound fade-in duration per look-and-feel.md §9 (`fast` token).
pub const ALARM_FADE_IN_MS: u32 = 140;

/// BL3462: alarm notification enter animation duration per look-and-feel.md §9 (`slow` token, 360 ms).
/// The notification slides in over this duration when an alarm fires, matching the window-open
/// motion spec so alarm alerts feel consistent with other surface transitions.
pub const ALARM_NOTIFICATION_ENTER_MS: u32 = 360;

/// The two files of an alarm's systemd user timer: (name, timer unit, service unit).
pub fn timer_units(a: &Alarm, exe: &str, after: NaiveDateTime) -> (String, String, String) {
    let name = format!("sankasi-clock-alarm-{}", a.id);
    let timer = format!(
        "[Unit]\nDescription=Alarm {} ({})\n\n[Timer]\nOnCalendar={}\nWakeSystem=true\nPersistent=true\nAccuracySec=1s\nUnit={name}.service\n\n[Install]\nWantedBy=timers.target\n",
        a.time_text(),
        a.label.replace('\n', " "),
        a.on_calendar(after)
    );
    let service = format!("[Unit]\nDescription=Ring alarm {}\n\n[Service]\nType=oneshot\nExecStart={exe} --fire-alarm {}\n", a.id, a.id);
    (name, timer, service)
}

/// Where systemctl is (tests name a fake).
fn systemctl() -> String {
    std::env::var("SANKASI_SYSTEMCTL").unwrap_or_else(|_| "systemctl".into())
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new(program).args(args).output().map_err(|e| format!("could not run {program}: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("{program} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim())) }
}

/// Make the user's timers match the alarms: a timer for each enabled alarm (written, enabled, started), none for the others.
pub fn install(alarms: &Alarms, units_dir: &Path, exe: &str, now: NaiveDateTime) -> Result<(), String> {
    std::fs::create_dir_all(units_dir).map_err(|e| e.to_string())?;
    let sc = systemctl();
    // the units that exist and are no longer wanted
    let wanted: Vec<String> = alarms.alarms.iter().filter(|a| a.enabled).map(|a| format!("sankasi-clock-alarm-{}", a.id)).collect();
    for e in std::fs::read_dir(units_dir).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if let Some(base) = n.strip_prefix("sankasi-clock-alarm-").and_then(|r| r.strip_suffix(".timer")) {
            let name = format!("sankasi-clock-alarm-{base}");
            if !wanted.contains(&name) {
                let _ = run(&sc, &["--user", "disable", "--now", &format!("{name}.timer")]);
                let _ = std::fs::remove_file(e.path());
                let _ = std::fs::remove_file(units_dir.join(format!("{name}.service")));
            }
        }
    }
    for a in alarms.alarms.iter().filter(|a| a.enabled) {
        let (name, timer, service) = timer_units(a, exe, now);
        std::fs::write(units_dir.join(format!("{name}.timer")), timer).map_err(|e| e.to_string())?;
        std::fs::write(units_dir.join(format!("{name}.service")), service).map_err(|e| e.to_string())?;
    }
    run(&sc, &["--user", "daemon-reload"])?;
    for n in &wanted {
        run(&sc, &["--user", "enable", "--now", &format!("{n}.timer")])?;
    }
    Ok(())
}

/// A snooze is a one-shot timer that wakes the computer too: `systemd-run --user --on-active=10m`.
pub fn snooze_timer_args(id: u32, minutes: u32, exe: &str) -> Vec<String> {
    vec!["--user".into(), format!("--on-active={minutes}m"), "--timer-property=WakeSystem=true".into(), format!("--unit=sankasi-clock-snooze-{id}"), exe.into(), "--fire-alarm".into(), id.to_string()]
}

/// Where a ringing alarm goes: wake the screen, play the tone, show Dismiss and Snooze (the app's implementation, a test's recorder).
pub trait Ringer {
    fn wake_screen(&mut self) -> Result<(), String>;
    fn play_tone(&mut self, tone: &str) -> Result<(), String>;
    fn show(&mut self, ring: &Ring) -> Result<(), String>;
}

/// Ring: the screen first (an alarm that rings with the screen dark is no alarm), then the tone, then the buttons. A failing step does
/// not stop the others.
pub fn fire(r: &Ring, ringer: &mut dyn Ringer) -> Vec<String> {
    let mut problems = Vec::new();
    for res in [ringer.wake_screen(), ringer.play_tone(&r.tone), ringer.show(r)] {
        if let Err(e) = res {
            problems.push(e);
        }
    }
    problems
}

#[cfg(test)]
mod bl3314_tests {
    use super::*;
    use chrono::NaiveDate;

    fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
    }

    /// BL3314: missed_during_suspend finds a repeating alarm that fired during suspend.
    #[test]
    fn bl3314_missed_repeating_alarm_during_suspend() {
        let mut alarms = Alarms::default();
        // Daily 07:00 alarm.
        alarms.add("Morning", "07:00", [true; 7]).unwrap();
        // Suspend at 06:50, resume at 07:10 — the 07:00 fire was missed.
        let missed = alarms.missed_during_suspend(dt(2026, 11, 30, 6, 50), dt(2026, 11, 30, 7, 10));
        assert_eq!(missed.len(), 1, "BL3314: must find one missed alarm");
        assert_eq!(missed[0].label, "Morning");
        assert_eq!(missed[0].at, dt(2026, 11, 30, 7, 0));
    }

    /// BL3314: missed_during_suspend returns empty when no alarm fired during suspend.
    #[test]
    fn bl3314_no_missed_when_alarm_outside_window() {
        let mut alarms = Alarms::default();
        alarms.add("Evening", "20:00", [true; 7]).unwrap();
        // Suspend at 06:00, resume at 08:00 — 20:00 is outside.
        let missed = alarms.missed_during_suspend(dt(2026, 11, 30, 6, 0), dt(2026, 11, 30, 8, 0));
        assert!(missed.is_empty(), "BL3314: no missed alarms expected");
    }

    /// BL3314: missed_during_suspend finds multiple fires of a repeating alarm.
    #[test]
    fn bl3314_multiple_fires_during_long_suspend() {
        let mut alarms = Alarms::default();
        // Hourly alarm (every day, 07:00 — only fires once per day, so test with two days).
        alarms.add("Daily", "07:00", [true; 7]).unwrap();
        // Suspend for 25 hours spanning two 07:00 fires.
        let missed = alarms.missed_during_suspend(dt(2026, 11, 30, 6, 0), dt(2026, 12, 1, 7, 30));
        assert_eq!(missed.len(), 2, "BL3314: must find two missed daily alarms across 25h suspend");
    }

    /// BL3314: missed_during_suspend skips disabled alarms.
    #[test]
    fn bl3314_disabled_alarm_not_in_missed() {
        let mut alarms = Alarms::default();
        let id = alarms.add("Disabled", "07:00", [true; 7]).unwrap();
        alarms.set_enabled(id, false).unwrap();
        let missed = alarms.missed_during_suspend(dt(2026, 11, 30, 6, 50), dt(2026, 11, 30, 7, 10));
        assert!(missed.is_empty(), "BL3314: disabled alarm must not appear in missed list");
    }

    /// BL3314: missed_during_suspend includes snoozed alarms that expired during suspend.
    #[test]
    fn bl3314_snoozed_alarm_expired_during_suspend() {
        let mut alarms = Alarms::default();
        let id = alarms.add("Snoozed", "07:00", [true; 7]).unwrap();
        // Snooze until 07:15.
        alarms.snooze(id, dt(2026, 11, 30, 7, 5)).unwrap();
        // Suspend at 07:10, resume at 07:20 — snooze expired at 07:15.
        let missed = alarms.missed_during_suspend(dt(2026, 11, 30, 7, 10), dt(2026, 11, 30, 7, 20));
        assert_eq!(missed.len(), 1, "BL3314: snoozed alarm must appear in missed list");
        assert_eq!(missed[0].id, id);
    }

    /// BL3314: missed_summary formats times and labels correctly.
    #[test]
    fn bl3314_missed_summary_format() {
        let rings = vec![
            Ring { id: 1, label: "Morning".into(), tone: "Bell".into(), at: dt(2026, 11, 30, 7, 0) },
            Ring { id: 2, label: "".into(), tone: "Chime".into(), at: dt(2026, 11, 30, 7, 30) },
        ];
        let summary = Alarms::missed_summary(&rings);
        assert_eq!(summary, "07:00 — Morning\n07:30", "BL3314: summary must format labelled and unlabelled alarms");
    }

    /// BL3314: alarm fade-in constant is 140 ms per look-and-feel.md §9 fast token.
    #[test]
    fn bl3314_alarm_fade_in_is_140ms() {
        assert_eq!(ALARM_FADE_IN_MS, 140, "BL3314: alarm fade-in must be 140 ms (fast token)");
    }

    /// BL3314: missed_during_suspend does not disable one-off alarms (unlike due()).
    #[test]
    fn bl3314_missed_does_not_disable_one_off() {
        let mut alarms = Alarms::default();
        let id = alarms.add("Once", "07:00", [false; 7]).unwrap();
        let _ = alarms.missed_during_suspend(dt(2026, 11, 30, 6, 50), dt(2026, 11, 30, 7, 10));
        assert!(alarms.get(id).unwrap().enabled, "BL3314: missed_during_suspend must not disable one-off alarms");
    }
}
