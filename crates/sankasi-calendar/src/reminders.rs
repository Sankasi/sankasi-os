//! Reminders as notifications (BL2885): 5, 15, 30 or 60 minutes before an event, with a Snooze 15 min action; a snooze moves the
//! reminder, never the event; reminders missed while the computer was off fire on the next login. The engine takes the time as an
//! argument and keeps what it has fired in a file, so it is the same whether a timer runs it every minute or the login does.

use crate::event::*;
use crate::store::Store;
use chrono::{Duration, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Minutes a snooze moves a reminder.
pub const SNOOZE_MINUTES: i64 = 15;

/// A reminder that is due now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    pub uid: String,
    pub title: String,
    pub start: Local,
    pub end: Local,
    pub location: String,
    /// the occurrence it is for (its RECURRENCE-ID)
    pub instance: Local,
    /// minutes before the start
    pub offset: u32,
    pub fire_at: Local,
    /// came back from a snooze
    pub snoozed: bool,
    /// BL3312: true when this reminder fired because the system resumed from suspend
    /// and the alarm time passed during sleep (wall-clock delta > 60 s).
    #[serde(default)]
    pub missed_due_to_sleep: bool,
}

/// What a notification says and offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub summary: String,
    pub body: String,
    /// (action key, label)
    pub actions: Vec<(String, String)>,
}

/// BL3312: wall-clock delta threshold (seconds) above which a gap between checks
/// is treated as a suspend/resume rather than normal clock drift.
pub const SUSPEND_DELTA_SECS: i64 = 60;

impl Reminder {
    pub fn notification(&self) -> Notification {
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
 let when = if self.start.date() == self.end.date() {
 format!("{}\u{2013}{}",
 sankasi_ui::time_format::format_time_from_parts(self.start.hour(), self.start.minute()),
 sankasi_ui::time_format::format_time_from_parts(self.end.hour(), self.end.minute()))
 } else {
 format!("{} {}",
 self.start.format("%a %-d %b"),
 sankasi_ui::time_format::format_time_from_parts(self.start.hour(), self.start.minute()))
 };
        let mut body = when;
        if !self.location.trim().is_empty() {
            body.push_str(&format!(" \u{b7} {}", self.location.trim()));
        }
        // BL3312: append missed-alarm notice when the alarm fired after suspend.
        if self.missed_due_to_sleep {
            body.push_str(&format!(
                "\n\nAlarm missed due to sleep (scheduled for {}).",
                // BL5175: shared 12/24-hour formatter.
 sankasi_ui::time_format::format_time_from_parts(self.fire_at.hour(), self.fire_at.minute())
            ));
        }
        Notification { summary: self.title.clone(), body, actions: vec![("snooze".into(), format!("Snooze {SNOOZE_MINUTES} min"))] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Snooze {
    reminder: Reminder,
    until: Local,
}

/// Where the engine got to: it survives a restart and a reboot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Engine {
    last_checked: Option<Local>,
    snoozed: Vec<Snooze>,
    /// (uid, instance, offset) already fired
    fired: BTreeSet<(String, Local, u32)>,
}

/// How far back a first look reaches when nothing was checked before (a reminder this old is not news).
const FIRST_LOOK: Duration = Duration::seconds(90);

impl Engine {
    /// BL3312: set `last_checked` for testing suspend detection without exposing the field.
    #[cfg(test)]
    pub fn set_last_checked(&mut self, t: Option<Local>) {
        self.last_checked = t;
    }

    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state"))).unwrap_or_else(|| PathBuf::from("."));
        base.join("sankasi/calendar/reminders.json")
    }

    pub fn load(path: &Path) -> Engine {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec(self).map_err(std::io::Error::other)?)
    }

    /// The reminders due at `now`: those whose time came since the last look (all of them, after a long gap: the missed ones fire at
    /// once on the next login), as long as the event has not ended, and the snoozes whose time came. Each fires once.
    pub fn due(&mut self, store: &Store, now: Local) -> Vec<Reminder> {
        let since = self.last_checked.unwrap_or(now - FIRST_LOOK);
        // BL3312: detect suspend/resume via wall-clock delta; gaps above the
        // threshold mean alarms that fired during sleep are missed-due-to-sleep.
        let suspended = self
            .last_checked
            .map(|lc| (now - lc).num_seconds() > SUSPEND_DELTA_SECS)
            .unwrap_or(false);
        let mut out = Vec::new();
        // the events that can have a reminder in (since, now]: an event starts at most 60 minutes after its reminder fires, and a
        // missed one may still be running: look from `since` to an hour past `now`
        for o in store.occurrences(since, now + Duration::minutes(61)) {
            for off in &o.reminders {
                let fire_at = o.start - Duration::minutes(*off as i64);
                if fire_at > since && fire_at <= now && o.end > now {
                    let key = (o.uid.clone(), o.instance, *off);
                    if self.fired.insert(key) {
                        // BL3312: mark as missed-due-to-sleep when the system was
                        // suspended (wall-clock gap > 60 s) and this reminder fired
                        // during that gap.
                        let missed = suspended;
                        out.push(Reminder { uid: o.uid.clone(), title: o.title.clone(), start: o.start, end: o.end, location: o.location.clone(), instance: o.instance, offset: *off, fire_at, snoozed: false, missed_due_to_sleep: missed });
                    }
                }
            }
        }
        let (ready, waiting): (Vec<Snooze>, Vec<Snooze>) = std::mem::take(&mut self.snoozed).into_iter().partition(|s| s.until <= now);
        self.snoozed = waiting;
        out.extend(ready.into_iter().map(|s| Reminder { snoozed: true, fire_at: s.until, ..s.reminder }));
        out.sort_by_key(|r| (r.fire_at, r.uid.clone()));
        self.last_checked = Some(now);
        // what fired long ago is forgotten
        let horizon = now - Duration::days(2);
        self.fired.retain(|(_, inst, _)| *inst > horizon);
        out
    }

    /// Snooze: the reminder comes back in 15 minutes. The event is not touched.
    pub fn snooze(&mut self, r: &Reminder, now: Local) {
        self.snoozed.push(Snooze { reminder: r.clone(), until: now + Duration::minutes(SNOOZE_MINUTES) });
    }

    /// The snoozes waiting (for tests and the status line).
    pub fn waiting(&self) -> usize {
        self.snoozed.len()
    }

    /// The next time the engine has something to do (a reminder or a snooze): when the timer should wake it.
    pub fn next_wake(&self, store: &Store, now: Local) -> Option<Local> {
        let mut best: Option<Local> = self.snoozed.iter().map(|s| s.until).min();
        for o in store.occurrences(now, now + Duration::days(2)) {
            for off in &o.reminders {
                let at = o.start - Duration::minutes(*off as i64);
                if at > now && best.is_none_or(|b| at < b) {
                    best = Some(at);
                }
            }
        }
        best
    }
}

/// Where a notification goes: the session's notification service (the app's implementation), or a test's recorder.
pub trait Notifier {
    fn notify(&mut self, n: &Notification, reminder: &Reminder) -> Result<(), String>;
}

/// One run of the reminder service: what is due is notified (a failure leaves the reminder to the next run), the engine's state is
/// saved. Returns the reminders notified.
pub fn run(engine: &mut Engine, store: &Store, now: Local, notifier: &mut dyn Notifier, state_path: &Path) -> Vec<Reminder> {
    let due = engine.due(store, now);
    let mut sent = Vec::new();
    for r in due {
        match notifier.notify(&r.notification(), &r) {
            Ok(()) => sent.push(r),
            Err(_) => {
                // not delivered: it is tried again at the next run, a minute from now
                engine.snoozed.push(Snooze { until: now + Duration::minutes(1), reminder: r });
            }
        }
    }
    let _ = engine.save(state_path);
    sent
}
