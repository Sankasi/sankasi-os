//! The event store: add, conflicts, the three kinds of edit of a series, CalDAV etags and persistence (BL2884, BL2887).

use crate::event::*;
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// the event cannot be saved: what is wrong with it
    Invalid(Vec<String>),
    NotFound,
    /// the server's (or the editor's) copy is not the one this change was made from: reload and try again
    EtagMismatch { have: u64, given: u64 },
    Io(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Invalid(p) => write!(f, "{}", p.join("; ")),
            StoreError::NotFound => write!(f, "No such event"),
            StoreError::EtagMismatch { have, given } => write!(f, "The event changed elsewhere (version {have}, edited from {given})"),
            StoreError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Which occurrences an edit of a series reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    ThisOccurrence,
    AllFuture,
    AllOccurrences,
}

/// What an edit changes; None leaves the field as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub title: Option<String>,
    pub start: Option<Local>,
    pub end: Option<Local>,
    pub location: Option<String>,
    pub description: Option<String>,
}

/// What `add` found out: the events it overlaps (the editor shows them in a banner; saving anyway is the person's call).
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub uid: String,
    pub conflicts: Vec<Occurrence>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    pub events: Vec<Event>,
    next_uid: u64,
}

/// How far ahead a new series is looked at for conflicts.
const CONFLICT_HORIZON_DAYS: i64 = 365;

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(|| PathBuf::from("."));
        base.join("sankasi/calendar/events.json")
    }

    pub fn load(path: &Path) -> Store {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(|e| StoreError::Io(e.to_string()))?).map_err(|e| StoreError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| StoreError::Io(e.to_string()))
    }

    pub fn get(&self, uid: &str) -> Option<&Event> {
        self.events.iter().find(|e| e.uid == uid)
    }

    fn fresh_uid(&mut self) -> String {
        self.next_uid += 1;
        format!("sankasi-{}-{}@sankasi", self.next_uid, std::process::id())
    }

    /// Every occurrence overlapping `[from, to)`, all calendars, in time order.
    pub fn occurrences(&self, from: Local, to: Local) -> Vec<Occurrence> {
        let mut v: Vec<Occurrence> = self.events.iter().flat_map(|e| e.occurrences(from, to)).collect();
        v.sort_by_key(|o| (o.start, o.end, o.uid.clone()));
        v
    }

    /// The existing occurrences `candidate` would overlap (a series: over the next year), the earliest first. A candidate with a uid
    /// of an event already in the store does not conflict with itself.
    pub fn conflicts(&self, candidate: &Event) -> Vec<Occurrence> {
        let horizon = candidate.start + Duration::days(CONFLICT_HORIZON_DAYS);
        let mine = candidate.occurrences(candidate.start - Duration::days(1), horizon);
        let mut out: Vec<Occurrence> = Vec::new();
        for m in &mine {
            for o in self.occurrences(m.start, m.end) {
                if !candidate.uid.is_empty() && o.uid == candidate.uid {
                    continue;
                }
                if o.start < m.end && o.end > m.start && !out.iter().any(|x| x.uid == o.uid && x.instance == o.instance) {
                    out.push(o);
                }
            }
        }
        out.sort_by_key(|o| (o.start, o.uid.clone()));
        out
    }

    /// Save a new event. Refused with what is wrong when it cannot be saved; otherwise stored, with the conflicts it has reported.
    pub fn add(&mut self, mut e: Event) -> Result<Added, StoreError> {
        let p = e.problems();
        if !p.is_empty() {
            return Err(StoreError::Invalid(p));
        }
        let conflicts = self.conflicts(&e);
        if e.uid.is_empty() {
            e.uid = self.fresh_uid();
        }
        e.etag = 1;
        let uid = e.uid.clone();
        self.events.push(e);
        Ok(Added { uid, conflicts })
    }

    pub fn remove(&mut self, uid: &str) -> Result<(), StoreError> {
        let n = self.events.len();
        self.events.retain(|e| e.uid != uid);
        if self.events.len() == n { Err(StoreError::NotFound) } else { Ok(()) }
    }

    /// Replace the whole event of `uid` with `new`, if its etag is still `etag` (CalDAV's If-Match); the etag goes up.
    pub fn replace(&mut self, uid: &str, mut new: Event, etag: u64) -> Result<u64, StoreError> {
        let p = new.problems();
        if !p.is_empty() {
            return Err(StoreError::Invalid(p));
        }
        let cur = self.events.iter_mut().find(|e| e.uid == uid).ok_or(StoreError::NotFound)?;
        if cur.etag != etag {
            return Err(StoreError::EtagMismatch { have: cur.etag, given: etag });
        }
        new.uid = uid.to_string();
        new.etag = etag + 1;
        *cur = new;
        Ok(etag + 1)
    }

    /// Edit one occurrence, the occurrence and all after it, or the whole series (`instance` is the occurrence's original start, its
    /// RECURRENCE-ID). Returns the uid of the series that now carries the changed future: the same one, except for "all future" which
    /// starts a new series (the old one ends the day before). `etag` is the version the editor was showing.
    pub fn edit(&mut self, uid: &str, instance: Local, change: &Change, scope: Scope, etag: u64) -> Result<String, StoreError> {
        let idx = self.events.iter().position(|e| e.uid == uid).ok_or(StoreError::NotFound)?;
        if self.events[idx].etag != etag {
            return Err(StoreError::EtagMismatch { have: self.events[idx].etag, given: etag });
        }
        let master = self.events[idx].clone();
        // a one-off event has only the one occurrence: every scope is the same edit
        let scope = if master.recurrence.is_none() { Scope::AllOccurrences } else { scope };
        // the first occurrence: "all future" from there is "all"
        let first = master.recurrence.as_ref().and_then(|r| r.starts(master.start).next()).unwrap_or(master.start);
        let scope = if scope == Scope::AllFuture && instance <= first { Scope::AllOccurrences } else { scope };
        match scope {
            Scope::ThisOccurrence => {
                let mut m = master;
                let mut ex = m.exceptions.iter().position(|e| e.instance == instance).map(|i| m.exceptions.remove(i)).unwrap_or_else(|| Exception::at(instance));
                ex.title = change.title.clone().or(ex.title);
                ex.location = change.location.clone().or(ex.location);
                ex.description = change.description.clone().or(ex.description);
                ex.start = change.start.or(ex.start);
                ex.end = change.end.or(ex.end);
                // a new start with no end keeps the length
                if change.start.is_some() && change.end.is_none() && ex.end.is_none() {
                    ex.end = Some(change.start.unwrap() + m.duration());
                }
                m.exceptions.push(ex);
                m.etag += 1;
                self.events[idx] = m;
                Ok(uid.to_string())
            }
            Scope::AllOccurrences => {
                let mut m = master;
                let shift = change.start.map(|s| s - m.start);
                if let Some(t) = &change.title { m.title = t.clone(); }
                if let Some(l) = &change.location { m.location = l.clone(); }
                if let Some(d) = &change.description { m.description = d.clone(); }
                let old_dur = m.duration();
                if let Some(s) = change.start { m.start = s; }
                m.end = change.end.unwrap_or(m.start + old_dur);
                // the exceptions of a series that moved move with it
                if let Some(d) = shift {
                    for e in &mut m.exceptions {
                        e.instance += d;
                        e.start = e.start.map(|s| s + d);
                        e.end = e.end.map(|s| s + d);
                    }
                }
                let p = m.problems();
                if !p.is_empty() {
                    return Err(StoreError::Invalid(p));
                }
                m.etag += 1;
                self.events[idx] = m;
                Ok(uid.to_string())
            }
            Scope::AllFuture => {
                let mut old = master.clone();
                let rec = old.recurrence.expect("a series");
                // before: the occurrences before `instance`
                let before = rec.starts(old.start).take_while(|s| *s < instance).count() as u32;
                // the old series ends the day before the split (RRULE UNTIL)
                old.recurrence = Some(Recurrence { end: End::Until(day_before(instance)), ..rec });
                // the old series keeps only the exceptions before the split
                let (kept, moved): (Vec<_>, Vec<_>) = old.exceptions.iter().cloned().partition(|e| e.instance < instance);
                old.exceptions = kept;
                old.etag += 1;
                // after: the series from `instance`, with the change
                let remaining_end = match rec.end {
                    End::Never => End::Never,
                    End::Until(d) => End::Until(d),
                    End::Count(n) => End::Count(n.saturating_sub(before)),
                };
                let mut next = master;
                next.uid = self.fresh_uid();
                let dur = next.duration();
                next.start = change.start.unwrap_or(instance);
                next.end = change.end.unwrap_or(next.start + dur);
                if let Some(t) = &change.title { next.title = t.clone(); }
                if let Some(l) = &change.location { next.location = l.clone(); }
                if let Some(d) = &change.description { next.description = d.clone(); }
                next.recurrence = Some(Recurrence { end: remaining_end, ..rec });
                // the moved exceptions follow the shift of the new series
                let shift = next.start - instance;
                next.exceptions = moved.into_iter().map(|mut e| { e.instance += shift; e.start = e.start.map(|s| s + shift); e.end = e.end.map(|s| s + shift); e }).collect();
                next.etag = 1;
                let p = next.problems();
                if !p.is_empty() {
                    return Err(StoreError::Invalid(p));
                }
                let new_uid = next.uid.clone();
                self.events[idx] = old;
                self.events.push(next);
                Ok(new_uid)
            }
        }
    }

    /// Delete one occurrence of a series (a cancelled exception), or the whole event of a one-off.
    pub fn cancel_occurrence(&mut self, uid: &str, instance: Local) -> Result<(), StoreError> {
        let e = self.events.iter_mut().find(|e| e.uid == uid).ok_or(StoreError::NotFound)?;
        if e.recurrence.is_none() {
            return self.remove(uid);
        }
        let mut ex = e.exceptions.iter().position(|x| x.instance == instance).map(|i| e.exceptions.remove(i)).unwrap_or_else(|| Exception::at(instance));
        ex.cancelled = true;
        e.exceptions.push(ex);
        e.etag += 1;
        Ok(())
    }
}

/// The text of the conflict warning of the editor: the first event it overlaps, then the rest ("2 more").
pub fn conflict_banner(conflicts: &[Occurrence]) -> Option<String> {
    let first = conflicts.first()?;
    let mut s = format!("Overlaps {} ({}, {})", first.title, first.start.format("%a %-d %b"), first.time_range());
    if conflicts.len() > 1 {
        s.push_str(&format!(" and {} more", conflicts.len() - 1));
    }
    Some(s)
}

/// A CalDAV server's side of a change: put the event if the server's etag is still `if_match`.
pub trait Remote {
    fn put(&mut self, event: &Event, if_match: Option<u64>) -> Result<u64, RemoteError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteError {
    /// 412 Precondition Failed: the server has a newer version
    PreconditionFailed,
    Unreachable(String),
}

/// Send the event to every synced calendar's server with `If-Match`; the result per server.
pub fn propagate(event: &Event, previous_etag: Option<u64>, remotes: &mut [&mut dyn Remote]) -> Vec<Result<u64, RemoteError>> {
    remotes.iter_mut().map(|r| r.put(event, previous_etag)).collect()
}

/// The day an `Until` should name for a split before `instance`: the day before (for tests and the .ics writer).
pub fn day_before(instance: Local) -> NaiveDate {
    instance.date() - Duration::days(1)
}
