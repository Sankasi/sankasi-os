//! Focus modes: Do Not Disturb plus named profiles (Work, Personal, Sleep, Presenting, and any the person adds), each with the
//! apps and people that may still get through, a schedule (time window and weekdays), and automatic triggers (screen sharing or
//! recording, a full-screen app). The profiles and the manual choice live in `~/.config/sankasi/desktop.json` under `focus_*`
//! (Settings writes them, the Control Center tile sets `focus_active`); the daemon enforces them and, when a Focus ends,
//! posts one summary of what it held back.
//!
//! desktop.json keys:
//! - `focus_active`: id of the mode turned on by hand (string) or null / absent for none.
//! - `focus_profiles`: array of profiles; absent means the built-in four (`default_profiles`).
//!   Profile: `{ "id", "name", "icon", "allowed_apps": [..], "allowed_people": [..], "allow_critical": true,
//!   "schedule": { "start": "22:00", "end": "07:00", "days": ["mon", ..] } | null,
//!   "on_screen_share": false, "on_fullscreen": false }`.
//! - `focus_auto_screen_share`, `focus_auto_fullscreen`: master switches for the automatic triggers (default true).
//! - `focus_summary`: post the summary when a Focus ends (default true).

use crate::prefs::app_key;
use serde::{Deserialize, Serialize};

/// Mon = 0 .. Sun = 6.
pub const DAY_IDS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    /// "HH:MM"
    pub start: String,
    pub end: String,
    /// day ids; empty means every day
    #[serde(default)]
    pub days: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// an icon name of the shared icon set (moon, briefcase, user, monitor ...)
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default)]
    pub allowed_apps: Vec<String>,
    #[serde(default)]
    pub allowed_people: Vec<String>,
    /// urgent (critical) notifications still get through
    #[serde(default = "yes")]
    pub allow_critical: bool,
    #[serde(default)]
    pub schedule: Option<Schedule>,
    /// turns on by itself while the screen is being shared or recorded
    #[serde(default)]
    pub on_screen_share: bool,
    /// turns on by itself while a full-screen app has focus
    #[serde(default)]
    pub on_fullscreen: bool,
}

fn default_icon() -> String {
    "bell-off".into()
}
fn yes() -> bool {
    true
}

/// A profile as the bar and the Control Center tile see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusInfo {
    pub id: String,
    pub name: String,
    pub icon: String,
}

impl Profile {
    pub fn info(&self) -> FocusInfo {
        FocusInfo { id: self.id.clone(), name: self.name.clone(), icon: self.icon.clone() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub active: Option<String>,
    pub profiles: Vec<Profile>,
    pub summary: bool,
    pub auto_screen_share: bool,
    pub auto_fullscreen: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { active: None, profiles: default_profiles(), summary: true, auto_screen_share: true, auto_fullscreen: true }
    }
}

/// What is going on that can turn a Focus on by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signals {
    pub screen_capture: bool,
    pub fullscreen_focused: bool,
}

fn profile(id: &str, name: &str, icon: &str) -> Profile {
    Profile { id: id.into(), name: name.into(), icon: icon.into(), allowed_apps: vec![], allowed_people: vec![], allow_critical: true, schedule: None, on_screen_share: false, on_fullscreen: false }
}

/// The built-in modes. Work lets the calendar and chat through on weekdays 09:00-17:00 only when turned on or scheduled by the
/// person (no schedule by default); Sleep is scheduled overnight; Presenting turns on by itself while sharing or full-screen.
pub fn default_profiles() -> Vec<Profile> {
    let mut work = profile("work", "Work", "briefcase");
    work.allowed_apps = vec!["calendar".into(), "mail".into(), "chat".into(), "terminal".into()];
    let personal = profile("personal", "Personal", "user");
    let mut sleep = profile("sleep", "Sleep", "moon");
    sleep.schedule = None;
    let mut presenting = profile("presenting", "Presenting", "monitor");
    presenting.on_screen_share = true;
    presenting.on_fullscreen = true;
    vec![work, personal, sleep, presenting]
}

/// Parse the `focus_*` keys of desktop.json text; anything unreadable gives the defaults (no Focus on).
pub fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return c };
    c.active = v.get("focus_active").and_then(|a| a.as_str()).filter(|s| !s.is_empty()).map(String::from);
    if let Some(arr) = v.get("focus_profiles").and_then(|p| p.as_array()) {
        let parsed: Vec<Profile> = arr.iter().filter_map(|p| serde_json::from_value::<Profile>(p.clone()).ok()).filter(|p| !p.id.is_empty()).collect();
        if !parsed.is_empty() {
            c.profiles = parsed;
        }
    }
    c.summary = v.get("focus_summary").and_then(|b| b.as_bool()).unwrap_or(true);
    c.auto_screen_share = v.get("focus_auto_screen_share").and_then(|b| b.as_bool()).unwrap_or(true);
    c.auto_fullscreen = v.get("focus_auto_fullscreen").and_then(|b| b.as_bool()).unwrap_or(true);
    c
}

fn parse_hm(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u16, u16) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Whether `s` is on at `weekday` (Mon = 0) and `minutes` since midnight. A window that crosses midnight (22:00-07:00)
/// belongs to the day it starts on: 01:00 Saturday is part of Friday's window.
pub fn schedule_active(s: &Schedule, weekday: u8, minutes: u16) -> bool {
    let (Some(start), Some(end)) = (parse_hm(&s.start), parse_hm(&s.end)) else { return false };
    if start == end {
        return false;
    }
    let on_day = |d: u8| s.days.is_empty() || s.days.iter().any(|x| x.eq_ignore_ascii_case(DAY_IDS[(d % 7) as usize]));
    if start < end {
        on_day(weekday) && minutes >= start && minutes < end
    } else if minutes >= start {
        on_day(weekday)
    } else if minutes < end {
        on_day((weekday + 6) % 7)
    } else {
        false
    }
}

/// The Focus in force: the one turned on by hand, else a scheduled one, else one an automatic trigger asks for.
pub fn evaluate<'a>(cfg: &'a Config, weekday: u8, minutes: u16, sig: &Signals) -> Option<&'a Profile> {
    if let Some(id) = &cfg.active {
        if let Some(p) = cfg.profiles.iter().find(|p| &p.id == id) {
            return Some(p);
        }
    }
    if let Some(p) = cfg.profiles.iter().find(|p| p.schedule.as_ref().is_some_and(|s| schedule_active(s, weekday, minutes))) {
        return Some(p);
    }
    if cfg.auto_screen_share && sig.screen_capture {
        if let Some(p) = cfg.profiles.iter().find(|p| p.on_screen_share) {
            return Some(p);
        }
    }
    if cfg.auto_fullscreen && sig.fullscreen_focused {
        if let Some(p) = cfg.profiles.iter().find(|p| p.on_fullscreen) {
            return Some(p);
        }
    }
    None
}

/// Whether a notification gets through `p`: its app or a person named in it is allowed, or it is urgent and the mode lets urgent
/// ones through.
pub fn allows(p: &Profile, app_name: &str, summary: &str, body: &str, critical: bool) -> bool {
    if critical && p.allow_critical {
        return true;
    }
    let key = app_key(app_name);
    if p.allowed_apps.iter().any(|a| app_key(a) == key) {
        return true;
    }
    let text = format!("{summary} {body}").to_lowercase();
    p.allowed_people.iter().any(|n| !n.trim().is_empty() && text.contains(&n.trim().to_lowercase()))
}

/// The summary of what a Focus held back: (title, body), apps by how many each sent, most first.
pub fn summary_text(profile_name: &str, held: &[(String, u32)]) -> Option<(String, String)> {
    let total: u32 = held.iter().map(|(_, n)| n).sum();
    if total == 0 {
        return None;
    }
    let mut v = held.to_vec();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let apps = v.len();
    let title = format!(
        "{} notification{} held back during {}",
        total,
        if total == 1 { "" } else { "s" },
        profile_name
    );
    let list: Vec<String> = v.iter().take(4).map(|(a, n)| if *n > 1 { format!("{a} ({n})") } else { a.clone() }).collect();
    let more = if apps > 4 { format!(" and {} more", apps - 4) } else { String::new() };
    Some((title, format!("{}{}", list.join(", "), more)))
}

/// Local weekday (Mon = 0) and minutes since midnight now.
pub fn local_now() -> (u8, u16) {
    // SAFETY: localtime_r writes into the tm we own.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (((tm.tm_wday + 6) % 7) as u8, (tm.tm_hour * 60 + tm.tm_min) as u16)
    }
}

/// Where the signals come from: the recording / sharing flag the compositor writes, and the focused window's full-screen flag
/// in its inspect report.
pub fn read_signals() -> Signals {
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let dir = std::path::PathBuf::from(rt).join("sankasi");
    let screen_capture = std::fs::read_to_string(dir.join("capture-state")).map(|s| s.trim() == "1").unwrap_or(false);
    Signals { screen_capture, fullscreen_focused: focused_window_fullscreen(&dir.join("compositor.sock")) }
}

fn focused_window_fullscreen(sock: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(sock) else { return false };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let mut buf = Vec::new();
    if s.read_to_end(&mut buf).is_err() {
        return false;
    }
    fullscreen_from_report(&buf)
}

/// Whether the focused window of an inspect report is full-screen.
pub fn fullscreen_from_report(report: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(report) else { return false };
    v.get("windows")
        .and_then(|w| w.as_array())
        .is_some_and(|ws| ws.iter().any(|w| w.get("focused").and_then(|f| f.as_bool()) == Some(true) && w.get("fullscreen").and_then(|f| f.as_bool()) == Some(true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched(start: &str, end: &str, days: &[&str]) -> Schedule {
        Schedule { start: start.into(), end: end.into(), days: days.iter().map(|d| d.to_string()).collect() }
    }

    #[test]
    fn a_daytime_schedule_needs_its_weekday_and_its_hours() {
        let s = sched("09:00", "17:00", &["mon", "tue", "wed", "thu", "fri"]);
        assert!(schedule_active(&s, 0, 9 * 60));
        assert!(schedule_active(&s, 4, 16 * 60 + 59));
        assert!(!schedule_active(&s, 4, 17 * 60), "the end is exclusive");
        assert!(!schedule_active(&s, 5, 12 * 60), "Saturday is not listed");
        assert!(!schedule_active(&s, 0, 8 * 60 + 59));
        assert!(schedule_active(&sched("09:00", "17:00", &[]), 6, 12 * 60), "no days means every day");
        assert!(!schedule_active(&sched("09:00", "09:00", &[]), 0, 9 * 60), "an empty window is never on");
        assert!(!schedule_active(&sched("bogus", "17:00", &[]), 0, 600));
    }

    #[test]
    fn an_overnight_window_belongs_to_the_day_it_starts_on() {
        let s = sched("22:00", "07:00", &["fri"]);
        assert!(schedule_active(&s, 4, 23 * 60), "Friday 23:00");
        assert!(schedule_active(&s, 5, 60), "Saturday 01:00 is still Friday's night");
        assert!(!schedule_active(&s, 4, 60), "Friday 01:00 belongs to Thursday's night");
        assert!(!schedule_active(&s, 5, 23 * 60), "Saturday night is not listed");
        assert!(!schedule_active(&s, 5, 7 * 60), "the end is exclusive");
    }

    #[test]
    fn the_manual_choice_beats_a_schedule_which_beats_the_automatic_triggers() {
        let mut cfg = Config::default();
        cfg.profiles[2].schedule = Some(sched("22:00", "07:00", &[])); // sleep
        let none = Signals::default();
        let share = Signals { screen_capture: true, fullscreen_focused: false };
        assert!(evaluate(&cfg, 2, 12 * 60, &none).is_none());
        assert_eq!(evaluate(&cfg, 2, 23 * 60, &none).unwrap().id, "sleep");
        assert_eq!(evaluate(&cfg, 2, 12 * 60, &share).unwrap().id, "presenting", "screen sharing turns it on");
        assert_eq!(evaluate(&cfg, 2, 23 * 60, &share).unwrap().id, "sleep", "a schedule beats the trigger");
        cfg.active = Some("work".into());
        assert_eq!(evaluate(&cfg, 2, 23 * 60, &share).unwrap().id, "work", "by hand beats everything");
        cfg.active = Some("gone".into());
        assert_eq!(evaluate(&cfg, 2, 23 * 60, &none).unwrap().id, "sleep", "an unknown id falls through");
        let fs = Signals { screen_capture: false, fullscreen_focused: true };
        cfg.active = None;
        assert_eq!(evaluate(&cfg, 2, 12 * 60, &fs).unwrap().id, "presenting");
        cfg.auto_fullscreen = false;
        assert!(evaluate(&cfg, 2, 12 * 60, &fs).is_none(), "the master switch turns the trigger off");
    }

    #[test]
    fn allowed_apps_people_and_critical_get_through() {
        let mut p = profile("work", "Work", "briefcase");
        p.allowed_apps = vec!["Calendar".into(), "Evolution Mail".into()];
        p.allowed_people = vec!["Alice".into(), "".into()];
        assert!(allows(&p, "calendar", "Meeting", "", false));
        assert!(allows(&p, "Evolution Mail", "x", "", false), "spaces and case match like Settings' app keys");
        assert!(!allows(&p, "slack", "Build finished", "", false));
        assert!(allows(&p, "slack", "alice: lunch?", "", false), "a named person gets through");
        assert!(allows(&p, "slack", "x", "Message from ALICE", false), "in the body too, any case");
        assert!(!allows(&p, "slack", "anything", "", false), "the empty name matches nothing");
        assert!(allows(&p, "slack", "Disk full", "", true), "critical passes");
        p.allow_critical = false;
        assert!(!allows(&p, "slack", "Disk full", "", true));
    }

    #[test]
    fn the_config_comes_from_desktop_json_with_defaults_for_what_is_missing() {
        let d = parse("{}");
        assert_eq!(d.profiles.len(), 4);
        assert!(d.active.is_none() && d.summary && d.auto_screen_share && d.auto_fullscreen);
        assert_eq!(parse("not json"), Config::default());
        let text = r#"{"focus_active":"deep","focus_summary":false,"focus_auto_screen_share":false,
          "focus_profiles":[{"id":"deep","name":"Deep work","icon":"moon","allowed_apps":["terminal"],
          "schedule":{"start":"09:00","end":"12:00","days":["mon"]},"on_fullscreen":true},{"name":"no id"}]}"#;
        let c = parse(text);
        assert_eq!(c.active.as_deref(), Some("deep"));
        assert!(!c.summary && !c.auto_screen_share && c.auto_fullscreen);
        assert_eq!(c.profiles.len(), 1, "a profile without an id is dropped");
        assert_eq!(c.profiles[0].allowed_apps, vec!["terminal".to_string()]);
        assert!(c.profiles[0].allow_critical, "critical passes by default");
        assert_eq!(c.profiles[0].icon, "moon");
        assert_eq!(parse(r#"{"focus_profiles":[]}"#).profiles.len(), 4, "an empty list means the built-in modes");
    }

    #[test]
    fn the_summary_names_the_busiest_apps_first() {
        assert!(summary_text("Work", &[]).is_none());
        let (t, b) = summary_text("Work", &[("Files".into(), 1), ("Mail".into(), 3)]).unwrap();
        assert_eq!(t, "4 notifications held back during Work");
        assert_eq!(b, "Mail (3), Files");
        assert_eq!(summary_text("Sleep", &[("Mail".into(), 1)]).unwrap().0, "1 notification held back during Sleep");
        let many: Vec<(String, u32)> = (0..6).map(|i| (format!("App{i}"), 1)).collect();
        assert!(summary_text("Work", &many).unwrap().1.ends_with("and 2 more"));
    }

    #[test]
    fn the_focused_windows_full_screen_flag_is_read_from_the_inspect_report() {
        let yes = br#"{"windows":[{"focused":false,"fullscreen":true},{"focused":true,"fullscreen":true}]}"#;
        let no = br#"{"windows":[{"focused":true,"fullscreen":false},{"focused":false,"fullscreen":true}]}"#;
        assert!(fullscreen_from_report(yes));
        assert!(!fullscreen_from_report(no));
        assert!(!fullscreen_from_report(b"{}"));
        assert!(!fullscreen_from_report(b"garbage"));
    }

    #[test]
    fn local_time_is_a_valid_weekday_and_minute() {
        let (d, m) = local_now();
        assert!(d < 7 && m < 24 * 60);
    }
}
