//! Events, recurrence and their occurrences (BL2884, BL2887). Times are local, the wall clock of the person (a floating time in
//! RFC 5545 terms): an event at 14:00 is at 14:00 whatever the zone it was made in.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

pub type Local = NaiveDateTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Freq {
    pub const ALL: [Freq; 4] = [Freq::Daily, Freq::Weekly, Freq::Monthly, Freq::Yearly];

    pub fn label(self) -> &'static str {
        match self {
            Freq::Daily => "Daily",
            Freq::Weekly => "Weekly",
            Freq::Monthly => "Monthly",
            Freq::Yearly => "Yearly",
        }
    }
}

/// How a series ends: never, after N occurrences, or by a date (the last day an occurrence may start on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    Never,
    Count(u32),
    Until(NaiveDate),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    pub freq: Freq,
    pub interval: u32,
    pub end: End,
}

impl Recurrence {
    pub fn new(freq: Freq, end: End) -> Self {
        Recurrence { freq, interval: 1, end }
    }

    /// The start of occurrence `k` (0 is `base` itself) before the end rule is applied; None when the date does not exist (a monthly
    /// event on the 31st has no occurrence in a 30 day month, a yearly one on 29 February none in a common year: RFC 5545 skips them).
    fn raw(&self, base: Local, k: u32) -> Option<Local> {
        let step = self.interval.max(1) as i64 * k as i64;
        match self.freq {
            Freq::Daily => base.checked_add_signed(Duration::days(step)),
            Freq::Weekly => base.checked_add_signed(Duration::days(7 * step)),
            Freq::Monthly => {
                let months = base.year() as i64 * 12 + base.month0() as i64 + step;
                let (y, m) = (months.div_euclid(12) as i32, months.rem_euclid(12) as u32 + 1);
                NaiveDate::from_ymd_opt(y, m, base.day()).map(|d| d.and_time(base.time()))
            }
            Freq::Yearly => NaiveDate::from_ymd_opt(base.year() + step as i32, base.month(), base.day()).map(|d| d.and_time(base.time())),
        }
    }

    /// The occurrence starts of a series that begins at `base`, in order, up to the end rule (an endless series is an endless
    /// iterator: take what is needed).
    pub fn starts(&self, base: Local) -> impl Iterator<Item = Local> + '_ {
        let mut k = 0u32;
        let mut given = 0u32;
        let mut skipped = 0u32;
        std::iter::from_fn(move || loop {
            if let End::Count(n) = self.end {
                if given >= n {
                    return None;
                }
            }
            let at = self.raw(base, k);
            k += 1;
            match at {
                Some(t) => {
                    if let End::Until(d) = self.end {
                        if t.date() > d {
                            return None;
                        }
                    }
                    given += 1;
                    skipped = 0;
                    return Some(t);
                }
                None => {
                    skipped += 1;
                    // a rule that never yields (29 February every 100 years) must not spin: stop after a long run of misses
                    if skipped > 400 {
                        return None;
                    }
                }
            }
        })
    }
}

/// One changed occurrence of a series (RECURRENCE-ID): its original start, and what differs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exception {
    pub instance: Local,
    pub cancelled: bool,
    pub title: Option<String>,
    pub start: Option<Local>,
    pub end: Option<Local>,
    pub location: Option<String>,
    pub description: Option<String>,
}

impl Exception {
    pub fn at(instance: Local) -> Self {
        Exception { instance, cancelled: false, title: None, start: None, end: None, location: None, description: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub start: Local,
    pub end: Local,
    pub location: String,
    pub description: String,
    /// the calendar it belongs to ("Personal", "Work", ...)
    pub calendar: String,
    pub recurrence: Option<Recurrence>,
    /// minutes before the start a reminder fires (5, 15, 30 or 60)
    pub reminders: Vec<u32>,
    pub exceptions: Vec<Exception>,
    /// bumped by every change: what a CalDAV server compares (If-Match)
    pub etag: u64,
    /// BL3420: attendee email addresses for launcher search by participant.
    #[serde(default)]
    pub attendees: Vec<String>,
}

impl Event {
    pub fn new(title: &str, start: Local, end: Local) -> Self {
        Event { uid: String::new(), title: title.into(), start, end, location: String::new(), description: String::new(), calendar: "Personal".into(), recurrence: None, reminders: Vec::new(), exceptions: Vec::new(), etag: 0, attendees: Vec::new() }
    }

    pub fn duration(&self) -> Duration {
        self.end - self.start
    }

    /// What is wrong with the event, in the words the editor shows (empty when it can be saved).
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.title.trim().is_empty() {
            p.push("A title is required".to_string());
        }
        if self.end <= self.start {
            p.push(if self.end == self.start { "The event cannot last zero minutes".to_string() } else { "The event ends before it starts".to_string() });
        }
        if let Some(Recurrence { interval: 0, .. }) = self.recurrence {
            p.push("Repeat every 0 is not a repeat".to_string());
        }
        for r in &self.reminders {
            if !crate::REMINDER_OFFSETS.contains(r) {
                p.push(format!("{r} minutes is not a reminder choice"));
            }
        }
        p
    }

    /// Every occurrence that overlaps `[from, to)`, with the changed ones changed and the cancelled ones left out, in order.
    pub fn occurrences(&self, from: Local, to: Local) -> Vec<Occurrence> {
        let dur = self.duration();
        let mut out = Vec::new();
        let starts: Box<dyn Iterator<Item = Local>> = match &self.recurrence {
            Some(r) => Box::new(r.starts(self.start)),
            None => Box::new(std::iter::once(self.start)),
        };
        for s in starts {
            // a changed occurrence may have moved: look at where it is now, not at where it was
            let ex = self.exceptions.iter().find(|e| e.instance == s);
            if ex.is_some_and(|e| e.cancelled) {
                continue;
            }
            let (start, end) = match ex {
                Some(e) => {
                    let st = e.start.unwrap_or(s);
                    (st, e.end.unwrap_or(st + dur))
                }
                None => (s, s + dur),
            };
            if start >= to && s >= to {
                // a series is ordered by its original starts: nothing later can reach the window, unless an exception pulled it back
                if !self.exceptions.iter().any(|e| e.instance > s && e.start.is_some_and(|m| m < to)) {
                    break;
                }
            }
            if end > from && start < to {
                out.push(Occurrence {
                    uid: self.uid.clone(),
                    title: ex.and_then(|e| e.title.clone()).unwrap_or_else(|| self.title.clone()),
                    start,
                    end,
                    location: ex.and_then(|e| e.location.clone()).unwrap_or_else(|| self.location.clone()),
                    calendar: self.calendar.clone(),
                    instance: s,
                    changed: ex.is_some(),
                    reminders: self.reminders.clone(),
                });
            }
        }
        out.sort_by_key(|o| (o.start, o.uid.clone()));
        out
    }
}

/// One concrete time an event happens.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub uid: String,
    pub title: String,
    pub start: Local,
    pub end: Local,
    pub location: String,
    pub calendar: String,
    /// the start the series gave it (RECURRENCE-ID): where an edit of "this occurrence" finds it
    pub instance: Local,
    /// an exception: it differs from the series
    pub changed: bool,
    pub reminders: Vec<u32>,
}

impl Occurrence {
    /// BL5175: "5:00 PM\u{2013}6:00 PM" (12-hour default) or "14:00\u{2013}15:00" (24-hour).
    pub fn time_range(&self) -> String {
        format!("{}\u{2013}{}",
            sankasi_ui::time_format::format_time_from_parts(self.start.hour(), self.start.minute()),
            sankasi_ui::time_format::format_time_from_parts(self.end.hour(), self.end.minute()))
    }
}
