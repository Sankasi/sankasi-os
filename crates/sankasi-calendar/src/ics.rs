//! .ics import (BL2886): an RFC 5545 reader for the parts a calendar uses (VEVENT with UID, DTSTART, DTEND or DURATION, SUMMARY,
//! LOCATION, DESCRIPTION, RRULE, RECURRENCE-ID and the TRIGGER of a VALARM), a preview before anything is committed, the three ways to
//! treat an event already there, and a log of the entries that failed, with the line they failed on.

use crate::event::*;
use crate::store::Store;
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use std::path::{Path, PathBuf};

/// Why an entry (or the file) was refused, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError {
    /// 1-based line of the file
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub events: Vec<Event>,
    pub errors: Vec<ImportError>,
}

struct Line {
    no: usize,
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

/// Unfold (a line that starts with a space or tab continues the one before) and split into name, parameters and value.
fn lines(text: &str) -> Vec<Line> {
    let mut raw: Vec<(usize, String)> = Vec::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !raw.is_empty() {
            raw.last_mut().unwrap().1.push_str(&l[1..]);
        } else if !l.is_empty() {
            raw.push((i + 1, l.to_string()));
        }
    }
    raw.into_iter()
        .filter_map(|(no, l)| {
            let colon = l.find(':')?;
            let (head, value) = (&l[..colon], &l[colon + 1..]);
            let mut parts = head.split(';');
            let name = parts.next()?.to_ascii_uppercase();
            let params = parts.filter_map(|p| p.split_once('=').map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))).collect();
            Some(Line { no, name, params, value: value.to_string() })
        })
        .collect()
}

fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A DTSTART or DTEND value as a local wall time, plus whether it was a date only (an all-day event).
fn when(l: &Line) -> Result<(Local, bool), String> {
    let v = l.value.trim();
    let tzid = l.params.iter().find(|(k, _)| k == "TZID").map(|(_, v)| v.as_str());
    let date_only = l.params.iter().any(|(k, v)| k == "VALUE" && v == "DATE") || v.len() == 8;
    if date_only {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").map_err(|_| format!("{} is not a date: {v}", l.name))?;
        return Ok((d.and_time(NaiveTime::MIN), true));
    }
    let utc = v.ends_with('Z');
    let naive = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").map_err(|_| format!("{} is not a date and time: {v}", l.name))?;
    if utc {
        let local = chrono::Local.from_utc_datetime(&naive).naive_local();
        return Ok((local, false));
    }
    if let Some(id) = tzid {
        if let Ok(tz) = id.parse::<chrono_tz::Tz>() {
            if let Some(t) = tz.from_local_datetime(&naive).earliest() {
                return Ok((t.with_timezone(&chrono::Local).naive_local(), false));
            }
        }
    }
    Ok((naive, false))
}

/// "PT1H30M", "P1D", "-PT15M" as a duration.
fn duration(v: &str) -> Option<Duration> {
    let (neg, rest) = match v.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, v.strip_prefix('+').unwrap_or(v)),
    };
    let rest = rest.strip_prefix('P')?;
    let (mut total, mut num, mut in_time) = (0i64, String::new(), false);
    for c in rest.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match (c, in_time) {
                    ('W', _) => n * 7 * 86400,
                    ('D', _) => n * 86400,
                    ('H', true) => n * 3600,
                    ('M', true) => n * 60,
                    ('S', true) => n,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    Some(Duration::seconds(if neg { -total } else { total }))
}

fn rrule(v: &str) -> Result<Recurrence, String> {
    let (mut freq, mut interval, mut end) = (None, 1u32, End::Never);
    for part in v.split(';') {
        let Some((k, val)) = part.split_once('=') else { continue };
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match val.to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    other => return Err(format!("RRULE FREQ={other} is not supported")),
                })
            }
            "INTERVAL" => interval = val.parse().map_err(|_| format!("RRULE INTERVAL={val} is not a number"))?,
            "COUNT" => end = End::Count(val.parse().map_err(|_| format!("RRULE COUNT={val} is not a number"))?),
            "UNTIL" => {
                let d = NaiveDate::parse_from_str(&val[..val.len().min(8)], "%Y%m%d").map_err(|_| format!("RRULE UNTIL={val} is not a date"))?;
                end = End::Until(d);
            }
            _ => {}
        }
    }
    Ok(Recurrence { freq: freq.ok_or("RRULE has no FREQ")?, interval: interval.max(1), end })
}

/// Read a calendar file. A file that is not a calendar at all is one error at line 1; a broken VEVENT is one error at the line it broke
/// on and the rest are still read.
pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let ls = lines(text);
    if !ls.first().is_some_and(|l| l.name == "BEGIN" && l.value.eq_ignore_ascii_case("VCALENDAR")) {
        out.errors.push(ImportError { line: ls.first().map(|l| l.no).unwrap_or(1), message: "Not a calendar: the file does not start with BEGIN:VCALENDAR".into() });
        return out;
    }
    if !ls.iter().any(|l| l.name == "END" && l.value.eq_ignore_ascii_case("VCALENDAR")) {
        out.errors.push(ImportError { line: ls.last().map(|l| l.no).unwrap_or(1), message: "The calendar is not closed with END:VCALENDAR".into() });
    }
    let mut i = 0;
    let mut overrides: Vec<(String, Exception)> = Vec::new();
    while i < ls.len() {
        if !(ls[i].name == "BEGIN" && ls[i].value.eq_ignore_ascii_case("VEVENT")) {
            i += 1;
            continue;
        }
        let begin = ls[i].no;
        // the entry: up to its END:VEVENT (alarms nested inside)
        let mut j = i + 1;
        while j < ls.len() && !(ls[j].name == "END" && ls[j].value.eq_ignore_ascii_case("VEVENT")) && !(ls[j].name == "BEGIN" && ls[j].value.eq_ignore_ascii_case("VEVENT")) {
            j += 1;
        }
        if j >= ls.len() || ls[j].name == "BEGIN" {
            out.errors.push(ImportError { line: begin, message: "VEVENT is not closed with END:VEVENT".into() });
            i = j.max(i + 1);
            continue;
        }
        match event_of(&ls[i + 1..j], begin) {
            Ok((e, recurrence_id)) => match recurrence_id {
                Some(id) => overrides.push((e.uid.clone(), Exception { instance: id, cancelled: false, title: Some(e.title.clone()), start: Some(e.start), end: Some(e.end), location: Some(e.location.clone()), description: Some(e.description.clone()) })),
                None => out.events.push(e),
            },
            Err((line, message)) => out.errors.push(ImportError { line: line.unwrap_or(begin), message }),
        }
        i = j + 1;
    }
    // changed occurrences belong to their series
    for (uid, ex) in overrides {
        if let Some(m) = out.events.iter_mut().find(|e| e.uid == uid) {
            m.exceptions.push(ex);
        }
    }
    out
}

/// One VEVENT's lines as an event; Err is the line it went wrong on (if known) and why.
fn event_of(ls: &[Line], begin: usize) -> Result<(Event, Option<Local>), (Option<usize>, String)> {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap().and_time(NaiveTime::MIN);
    let mut e = Event::new("", epoch, epoch);
    let (mut start, mut end, mut dur, mut all_day) = (None, None, None, false);
    let mut recurrence_id = None;
    let mut depth = 0;
    for l in ls {
        if l.name == "BEGIN" {
            depth += 1;
            continue;
        }
        if l.name == "END" {
            depth -= 1;
            continue;
        }
        match (l.name.as_str(), depth) {
            ("UID", 0) => e.uid = l.value.trim().to_string(),
            ("SUMMARY", 0) => e.title = unescape(&l.value),
            ("LOCATION", 0) => e.location = unescape(&l.value),
            ("DESCRIPTION", 0) => e.description = unescape(&l.value),
            ("DTSTART", 0) => {
                let (t, d) = when(l).map_err(|m| (Some(l.no), m))?;
                start = Some(t);
                all_day = d;
            }
            ("DTEND", 0) => end = Some(when(l).map_err(|m| (Some(l.no), m))?.0),
            ("DURATION", 0) => dur = Some(duration(l.value.trim()).ok_or((Some(l.no), format!("DURATION {} is not a duration", l.value)))?),
            ("RRULE", 0) => e.recurrence = Some(rrule(&l.value).map_err(|m| (Some(l.no), m))?),
            ("RECURRENCE-ID", 0) => recurrence_id = Some(when(l).map_err(|m| (Some(l.no), m))?.0),
            ("TRIGGER", d) if d > 0 => {
                if let Some(mins) = duration(l.value.trim()).filter(|d| *d <= Duration::zero()).map(|d| (-d.num_minutes()) as u32) {
                    if crate::REMINDER_OFFSETS.contains(&mins) && !e.reminders.contains(&mins) {
                        e.reminders.push(mins);
                    }
                }
            }
            _ => {}
        }
    }
    if e.uid.is_empty() {
        return Err((Some(begin), "The event has no UID".into()));
    }
    let start = start.ok_or((Some(begin), "The event has no DTSTART".to_string()))?;
    e.start = start;
    e.end = match (end, dur) {
        (Some(t), _) => t,
        (None, Some(d)) => start + d,
        (None, None) if all_day => start + Duration::days(1),
        (None, None) => start,
    };
    if e.title.trim().is_empty() {
        e.title = "(no title)".into();
    }
    if e.end < e.start {
        return Err((Some(begin), "The event ends before it starts".into()));
    }
    e.reminders.sort_unstable();
    Ok((e, recurrence_id))
}

/// What the preview dialog says before the import is committed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub count: usize,
    pub first: Option<NaiveDate>,
    pub last: Option<NaiveDate>,
    /// a series with no end: the range has no last day
    pub open_ended: bool,
    pub failed: usize,
}

impl Preview {
    /// "50 events, 1 Mar 2026 to 28 Dec 2026".
    pub fn text(&self) -> String {
        let n = if self.count == 1 { "1 event".to_string() } else { format!("{} events", self.count) };
        match (self.first, self.last) {
            (Some(a), Some(b)) if !self.open_ended => format!("{n}, {} to {}", a.format("%-d %b %Y"), b.format("%-d %b %Y")),
            (Some(a), _) => format!("{n}, from {}", a.format("%-d %b %Y")),
            _ => n,
        }
    }
}

pub fn preview(p: &Parsed) -> Preview {
    let first = p.events.iter().map(|e| e.start.date()).min();
    let mut open_ended = false;
    let last = p
        .events
        .iter()
        .filter_map(|e| match &e.recurrence {
            None => Some(e.end.date()),
            Some(r) => match r.end {
                End::Never => {
                    open_ended = true;
                    None
                }
                End::Until(d) => Some(d.max(e.end.date())),
                End::Count(_) => r.starts(e.start).last().map(|s| (s + e.duration()).date()),
            },
        })
        .max();
    Preview { count: p.events.len(), first, last, open_ended, failed: p.errors.len() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicatePolicy {
    Skip,
    Update,
    /// ask the person for each (the closure of `import`)
    Ask,
}

/// The answer to one question under `Ask`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Skip,
    Update,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub added: usize,
    pub skipped: usize,
    pub updated: usize,
    pub failed: usize,
}

/// Commit what was parsed. `progress(done, total)` is called after each entry (the status bar). Entries that cannot be stored (they have
/// a problem the editor would refuse) count as failed and come back in the failures with the ones that did not parse.
pub fn import(store: &mut Store, parsed: &Parsed, policy: DuplicatePolicy, ask: &mut dyn FnMut(&Event) -> Answer, progress: &mut dyn FnMut(usize, usize)) -> (Summary, Vec<ImportError>) {
    let mut s = Summary::default();
    let mut failures: Vec<ImportError> = parsed.errors.clone();
    let total = parsed.events.len();
    for (n, e) in parsed.events.iter().enumerate() {
        match store.events.iter().position(|x| x.uid == e.uid) {
            Some(i) => {
                let answer = match policy {
                    DuplicatePolicy::Skip => Answer::Skip,
                    DuplicatePolicy::Update => Answer::Update,
                    DuplicatePolicy::Ask => ask(e),
                };
                match answer {
                    Answer::Skip => s.skipped += 1,
                    Answer::Update => {
                        let etag = store.events[i].etag;
                        let mut new = e.clone();
                        new.calendar = store.events[i].calendar.clone();
                        match store.replace(&e.uid, new, etag) {
                            Ok(_) => s.updated += 1,
                            Err(err) => {
                                s.failed += 1;
                                failures.push(ImportError { line: 0, message: format!("{}: {err}", e.uid) });
                            }
                        }
                    }
                }
            }
            None => match store.add(e.clone()) {
                Ok(_) => s.added += 1,
                Err(err) => {
                    s.failed += 1;
                    failures.push(ImportError { line: 0, message: format!("{}: {err}", e.uid) });
                }
            },
        }
        progress(n + 1, total);
    }
    s.failed += parsed.errors.len();
    (s, failures)
}

/// `~/Documents/sankasi-calendar-import.log`.
pub fn log_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents/sankasi-calendar-import.log")
}

/// Append the failures to the log, one per line: "line 12: The event has no DTSTART".
pub fn write_log(path: &Path, source: &str, errors: &[ImportError]) -> std::io::Result<()> {
    if errors.is_empty() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = std::fs::read_to_string(path).unwrap_or_default();
    text.push_str(&format!("{} {source}\n", chrono::Local::now().format("%Y-%m-%d %H:%M")));
    for e in errors {
        if e.line > 0 {
            text.push_str(&format!("  line {}: {}\n", e.line, e.message));
        } else {
            text.push_str(&format!("  {}\n", e.message));
        }
    }
    std::fs::write(path, text)
}
