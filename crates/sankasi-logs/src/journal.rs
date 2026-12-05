//! BL2838/BL2839: reading the journal. `journalctl -o json` is the reader (the journal's own format, no libsystemd link): one JSON object
//! per line, parsed into [`LogEntry`]s; a per-app query matches the app's unit and its own processes (`SYSLOG_IDENTIFIER` and `_COMM`), the
//! way journald records what an app and its children write. The reader is a trait so the Logs Viewer is tested with a scripted source.

use crate::{LogEntry, Priority};

/// What is asked of the journal: the newest `lines` entries, optionally of one app and not older than `since_us`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalQuery {
    /// at most this many entries, the newest (journalctl -n)
    pub lines: usize,
    /// one app: its unit and its processes
    pub app: Option<AppMatch>,
    /// not before this time (microseconds since the epoch)
    pub since_us: Option<u64>,
    /// BL3540: not after this time (the end of a custom date range)
    pub until_us: Option<u64>,
}

/// How an app's entries are recognised in the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppMatch {
    /// `sankasi-text.service`: `_SYSTEMD_USER_UNIT` or `_SYSTEMD_UNIT`
    pub unit: String,
    /// `sankasi-text`: the program's `SYSLOG_IDENTIFIER` and `_COMM` (what its own processes log under, with or without a unit)
    pub program: String,
}

impl AppMatch {
    pub fn from_unit(unit: &str) -> AppMatch {
        AppMatch { unit: unit.to_string(), program: unit.strip_suffix(".service").unwrap_or(unit).to_string() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalError {
    /// journalctl is not there or failed (the message is its own)
    Unavailable(String),
    /// the person did not authenticate (polkit's prompt dismissed or refused)
    Denied,
}

impl std::fmt::Display for JournalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JournalError::Unavailable(m) => write!(f, "{m}"),
            JournalError::Denied => write!(f, "Authentication was not completed"),
        }
    }
}

/// How much of the journal this person may read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalAccess {
    /// root, or in `adm` / `systemd-journal`: the system's entries and every user's
    Full,
    /// anyone else: journald shows only the entries of their own session (a hint, not an error)
    OwnOnly,
}

/// Whether the groups of `id -Gn` (or the uid) let this person read the whole journal.
pub fn access_from(uid: u32, groups: &[&str]) -> JournalAccess {
    if uid == 0 || groups.iter().any(|g| *g == "adm" || *g == "systemd-journal") {
        JournalAccess::Full
    } else {
        JournalAccess::OwnOnly
    }
}

/// The access of the running process.
pub fn access() -> JournalAccess {
    let uid = unsafe { libc_geteuid() };
    let groups = std::process::Command::new("id").arg("-Gn").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let list: Vec<&str> = groups.split_whitespace().collect();
    access_from(uid, &list)
}

extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}

/// The arguments of the `journalctl` call for `q`.
pub fn journalctl_args(q: &JournalQuery) -> Vec<String> {
    let mut a: Vec<String> = ["-o", "json", "--no-pager", "-n"].iter().map(|s| s.to_string()).collect();
    a.push(q.lines.max(1).to_string());
    if let Some(us) = q.since_us {
        a.push(format!("--since=@{}", us / 1_000_000));
    }
    if let Some(us) = q.until_us {
        a.push(format!("--until=@{}", us / 1_000_000));
    }
    if let Some(app) = &q.app {
        // journalctl joins matches of different fields with AND and groups separated by `+` with OR
        a.push(format!("_SYSTEMD_USER_UNIT={}", app.unit));
        a.push("+".into());
        a.push(format!("_SYSTEMD_UNIT={}", app.unit));
        a.push("+".into());
        a.push(format!("SYSLOG_IDENTIFIER={}", app.program));
        a.push("+".into());
        a.push(format!("_COMM={}", app.program));
    }
    a
}

/// A source of journal entries; the window reads it on a thread of its own.
pub trait JournalSource: Send + Sync {
    /// The entries for `q`, oldest first.
    fn read(&self, q: &JournalQuery) -> Result<Vec<LogEntry>, JournalError>;
}

/// The journal through `journalctl`.
pub struct Journalctl;

/// The journal through `pkexec journalctl`: the whole system's entries after the person authenticated (polkit's own prompt).
pub struct PkexecJournalctl;

fn run_journalctl(program: &str, lead: &[&str], q: &JournalQuery) -> Result<Vec<LogEntry>, JournalError> {
    let out = std::process::Command::new(program)
        .args(lead)
        .args(journalctl_args(q))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| JournalError::Unavailable(format!("{program}: {e}")))?;
    // pkexec: 126 = the person dismissed the prompt, 127 = not authorised
    if matches!(out.status.code(), Some(126) | Some(127)) && !lead.is_empty() {
        return Err(JournalError::Denied);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let entries: Vec<LogEntry> = text.lines().filter_map(parse_line).collect();
    if entries.is_empty() && !out.status.success() {
        return Err(JournalError::Unavailable(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(entries)
}

impl JournalSource for Journalctl {
    fn read(&self, q: &JournalQuery) -> Result<Vec<LogEntry>, JournalError> {
        run_journalctl("journalctl", &[], q)
    }
}

impl JournalSource for PkexecJournalctl {
    fn read(&self, q: &JournalQuery) -> Result<Vec<LogEntry>, JournalError> {
        run_journalctl("pkexec", &["journalctl"], q)
    }
}

/// `2026-11-30T14:05:09Z` from microseconds since the epoch (UTC; the civil-from-days arithmetic, no time zone database).
pub fn iso8601(us: u64) -> String {
    let secs = (us / 1_000_000) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem / 60) % 60, rem % 60)
}

fn text_of(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        // journald writes a message that is not valid UTF-8 as an array of bytes
        serde_json::Value::Array(a) => {
            let bytes: Vec<u8> = a.iter().filter_map(|b| b.as_u64().map(|n| n as u8)).collect();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    }
}

/// One line of `journalctl -o json` as an entry (None for a line that is not a journal record).
pub fn parse_line(line: &str) -> Option<LogEntry> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let us: u64 = text_of(&v["__REALTIME_TIMESTAMP"])?.parse().ok()?;
    let priority = v.get("PRIORITY").and_then(text_of).and_then(|p| p.parse::<u8>().ok()).map(Priority::from_syslog).unwrap_or(Priority::Info);
    let field = |k: &str| v.get(k).and_then(text_of).filter(|s| !s.is_empty());
    // the Source column is the unit name (docs/design/logs-viewer.md 3.2); an entry with no unit says which program wrote it
    let unit = field("_SYSTEMD_USER_UNIT").or_else(|| field("_SYSTEMD_UNIT")).unwrap_or_default();
    let source = if !unit.is_empty() { unit.clone() } else { ["SYSLOG_IDENTIFIER", "_COMM"].iter().find_map(|k| field(k)).unwrap_or_else(|| "unknown".to_string()) };
    let message = v.get("MESSAGE").and_then(text_of).unwrap_or_default();
    let mut e = LogEntry::new(iso8601(us), us, priority, source, message);
    e.unit = unit;
    e.pid = field("_PID").unwrap_or_default();
    e.comm = field("_COMM").unwrap_or_default();
    e.transport = field("_TRANSPORT").unwrap_or_default();
    Some(e)
}

#[cfg(test)]
mod bl2838_journal_tests {
    use super::*;

    #[test]
    fn a_journal_line_becomes_an_entry_with_iso_time_priority_source_and_message() {
        let l = r#"{"__REALTIME_TIMESTAMP":"1764511509000000","PRIORITY":"3","SYSLOG_IDENTIFIER":"sankasi-text","_SYSTEMD_USER_UNIT":"sankasi-text.service","_PID":"412","_COMM":"text","_TRANSPORT":"journal","MESSAGE":"could not save"}"#;
        let e = parse_line(l).unwrap();
        assert_eq!(e.timestamp, "2025-11-30T14:05:09Z");
        assert_eq!((e.priority, e.source.as_str(), e.message.as_str()), (Priority::Err, "sankasi-text.service", "could not save"), "the Source column is the unit");
        assert_eq!((e.unit.as_str(), e.pid.as_str(), e.comm.as_str(), e.transport.as_str()), ("sankasi-text.service", "412", "text", "journal"), "the detail pane's metadata");
        assert_eq!(e.timestamp_us, 1_764_511_509_000_000);
    }

    #[test]
    fn the_source_falls_back_from_identifier_to_comm_to_unit_and_a_byte_message_is_text() {
        let l = r#"{"__REALTIME_TIMESTAMP":"1000000","_COMM":"cron","MESSAGE":[104,105]}"#;
        assert_eq!(parse_line(l).map(|e| (e.source, e.message)), Some(("cron".into(), "hi".into())));
        let l = r#"{"__REALTIME_TIMESTAMP":"1000000","SYSLOG_IDENTIFIER":"sudo","_COMM":"sudo","MESSAGE":"x"}"#;
        assert_eq!(parse_line(l).unwrap().source, "sudo", "no unit: the identifier");
        let l = r#"{"__REALTIME_TIMESTAMP":"1000000","_SYSTEMD_UNIT":"a.service","MESSAGE":"x"}"#;
        assert_eq!(parse_line(l).unwrap().source, "a.service");
        let l = r#"{"__REALTIME_TIMESTAMP":"1000000","MESSAGE":"x"}"#;
        assert_eq!(parse_line(l).unwrap().source, "unknown");
        assert_eq!(parse_line(l).unwrap().priority, Priority::Info, "no PRIORITY: info");
    }

    #[test]
    fn lines_that_are_not_records_are_skipped() {
        assert!(parse_line("-- No entries --").is_none());
        assert!(parse_line(r#"{"MESSAGE":"no time"}"#).is_none());
    }

    #[test]
    fn iso8601_is_utc_civil_time() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(951_782_400_000_000), "2000-02-29T00:00:00Z", "a leap day");
        assert_eq!(iso8601(1_798_761_599_000_000), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn the_journalctl_call_asks_for_json_the_newest_n_and_an_app_by_unit_and_program() {
        let q = JournalQuery { lines: 500, app: Some(AppMatch::from_unit("sankasi-text.service")), since_us: Some(86_400_000_000), until_us: Some(172_800_000_000) };
        let a = journalctl_args(&q);
        assert_eq!(&a[..5], ["-o", "json", "--no-pager", "-n", "500"]);
        assert!(a.contains(&"--since=@86400".to_string()));
        assert!(a.contains(&"--until=@172800".to_string()), "BL3540: the end of a custom range");
        assert!(a.contains(&"_SYSTEMD_USER_UNIT=sankasi-text.service".to_string()));
        assert!(a.contains(&"SYSLOG_IDENTIFIER=sankasi-text".to_string()) && a.contains(&"_COMM=sankasi-text".to_string()));
        assert_eq!(a.iter().filter(|s| *s == "+").count(), 3, "the four matches are alternatives");
        assert_eq!(journalctl_args(&JournalQuery { lines: 10, ..Default::default() }), ["-o", "json", "--no-pager", "-n", "10"]);
    }

    #[test]
    fn only_root_adm_and_systemd_journal_read_the_whole_journal() {
        assert_eq!(access_from(0, &[]), JournalAccess::Full);
        assert_eq!(access_from(1000, &["robin", "adm"]), JournalAccess::Full);
        assert_eq!(access_from(1000, &["systemd-journal"]), JournalAccess::Full);
        assert_eq!(access_from(1000, &["robin", "users"]), JournalAccess::OwnOnly);
    }
    /// The real journal of the machine the test runs on, when there is one this process may read: the entries parse (a time, a priority, a source).
    #[test]
    fn the_real_journal_when_readable_parses_into_entries() {
        let q = JournalQuery { lines: 50, ..Default::default() };
        let Ok(v) = Journalctl.read(&q) else { return };
        for e in &v {
            assert!(e.timestamp_us > 1_000_000_000_000_000, "a time: {e:?}");
            assert_eq!(e.timestamp.len(), 20);
            assert!(!e.source.is_empty());
        }
        assert!(v.windows(2).all(|w| w[0].timestamp_us <= w[1].timestamp_us), "oldest first");
    }
}
