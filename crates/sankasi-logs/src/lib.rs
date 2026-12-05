//! BL2838: Logs Viewer data model — journald entries in a filterable table.

use serde::{Deserialize, Serialize};

/// BL2838: reading the journal (journalctl -o json), the per-app query and the access check.
pub mod journal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Priority {
    Emerg = 0,
    Alert = 1,
    Crit = 2,
    Err = 3,
    Warning = 4,
    Notice = 5,
    Info = 6,
    Debug = 7,
}

impl Priority {
    pub fn from_syslog(n: u8) -> Self {
        match n {
            0 => Priority::Emerg,
            1 => Priority::Alert,
            2 => Priority::Crit,
            3 => Priority::Err,
            4 => Priority::Warning,
            5 => Priority::Notice,
            6 => Priority::Info,
            _ => Priority::Debug,
        }
    }

    pub fn colour_token(self) -> &'static str {
        match self {
            Priority::Emerg | Priority::Alert | Priority::Crit => "danger",
            Priority::Err | Priority::Warning => "warning",
            Priority::Notice | Priority::Info => "success",
            Priority::Debug => "text_muted",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::Emerg => "emerg",
            Priority::Alert => "alert",
            Priority::Crit => "crit",
            Priority::Err => "err",
            Priority::Warning => "warn",
            Priority::Notice => "notice",
            Priority::Info => "info",
            Priority::Debug => "debug",
        }
    }

    pub const ALL: [Priority; 8] = [
        Priority::Emerg, Priority::Alert, Priority::Crit, Priority::Err,
        Priority::Warning, Priority::Notice, Priority::Info, Priority::Debug,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub timestamp_us: u64,
    pub priority: Priority,
    /// the unit that logged it (`text-editor.service`), else the program's syslog identifier (docs/design/logs-viewer.md 3.2)
    pub source: String,
    pub message: String,
    /// the detail pane's metadata (docs/design/logs-viewer.md 3.3): the systemd unit, the process id and name, the transport
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub pid: String,
    #[serde(default)]
    pub comm: String,
    #[serde(default)]
    pub transport: String,
}

impl LogEntry {
    /// An entry with the five fields the table shows; the detail's metadata empty.
    pub fn new(timestamp: impl Into<String>, timestamp_us: u64, priority: Priority, source: impl Into<String>, message: impl Into<String>) -> LogEntry {
        LogEntry { timestamp: timestamp.into(), timestamp_us, priority, source: source.into(), message: message.into(), unit: String::new(), pid: String::new(), comm: String::new(), transport: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogFilter {
    pub priority: Option<Priority>,
    /// this level and every more severe one (docs/design/logs-viewer.md 2: the segmented control shows "the selected level and above")
    pub at_or_above: Option<Priority>,
    pub source: Option<String>,
    pub start_us: Option<u64>,
    pub end_us: Option<u64>,
    pub search: Option<String>,
}

impl LogFilter {
    pub fn matches(&self, entry: &LogEntry) -> bool {
        if let Some(p) = self.priority {
            if entry.priority != p { return false; }
        }
        if let Some(p) = self.at_or_above {
            if (entry.priority as u8) > (p as u8) { return false; }
        }
        if let Some(ref src) = self.source {
            if !entry.source.to_lowercase().contains(&src.to_lowercase()) { return false; }
        }
        if let Some(start) = self.start_us {
            if entry.timestamp_us < start { return false; }
        }
        if let Some(end) = self.end_us {
            if entry.timestamp_us > end { return false; }
        }
        if let Some(ref q) = self.search {
            if !entry.message.to_lowercase().contains(&q.to_lowercase()) { return false; }
        }
        true
    }
}

pub fn apply_filter(entries: &[LogEntry], filter: &LogFilter) -> Vec<LogEntry> {
    entries.iter().filter(|e| filter.matches(e)).cloned().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat { Text, Json }

pub fn export(entries: &[LogEntry], format: ExportFormat) -> Result<String, String> {
    match format {
        ExportFormat::Text => {
            let mut out = String::new();
            for e in entries {
                out.push_str(&format!("{} {} {} {}\n", e.timestamp, e.priority.label(), e.source, e.message));
            }
            Ok(out)
        }
        ExportFormat::Json => serde_json::to_string_pretty(entries).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod bl2838_tests {
    use super::*;

    fn entry(ts_us: u64, prio: Priority, source: &str, msg: &str) -> LogEntry {
        LogEntry::new(
            format!("2026-11-30T{:02}:{:02}:{:02}Z",
                (ts_us / 3_600_000_000) % 24, (ts_us / 60_000_000) % 60, (ts_us / 1_000_000) % 60),
            ts_us, prio, source, msg,
        )
    }

    #[test]
    fn bl2838_at_or_above_shows_the_level_and_every_more_severe_one() {
        let f = LogFilter { at_or_above: Some(Priority::Err), ..Default::default() };
        let all: Vec<LogEntry> = Priority::ALL.iter().map(|p| entry(1_000_000, *p, "s", "m")).collect();
        let kept: Vec<Priority> = apply_filter(&all, &f).iter().map(|e| e.priority).collect();
        assert_eq!(kept, [Priority::Emerg, Priority::Alert, Priority::Crit, Priority::Err]);
    }

    #[test]
    fn bl2838_priority_colour_tokens() {
        assert_eq!(Priority::Emerg.colour_token(), "danger");
        assert_eq!(Priority::Alert.colour_token(), "danger");
        assert_eq!(Priority::Crit.colour_token(), "danger");
        assert_eq!(Priority::Err.colour_token(), "warning");
        assert_eq!(Priority::Warning.colour_token(), "warning");
        assert_eq!(Priority::Notice.colour_token(), "success");
        assert_eq!(Priority::Info.colour_token(), "success");
        assert_eq!(Priority::Debug.colour_token(), "text_muted");
    }

    #[test]
    fn bl2838_priority_labels() {
        assert_eq!(Priority::Emerg.label(), "emerg");
        assert_eq!(Priority::Err.label(), "err");
        assert_eq!(Priority::Warning.label(), "warn");
        assert_eq!(Priority::Info.label(), "info");
        assert_eq!(Priority::Debug.label(), "debug");
    }

    #[test]
    fn bl2838_from_syslog_mapping() {
        assert_eq!(Priority::from_syslog(0), Priority::Emerg);
        assert_eq!(Priority::from_syslog(3), Priority::Err);
        assert_eq!(Priority::from_syslog(6), Priority::Info);
        assert_eq!(Priority::from_syslog(7), Priority::Debug);
        assert_eq!(Priority::from_syslog(99), Priority::Debug);
    }

    #[test]
    fn bl2838_filter_by_priority() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "svc-a", "error happened"),
            entry(2_000_000, Priority::Info, "svc-b", "info message"),
            entry(3_000_000, Priority::Err, "svc-c", "another error"),
        ];
        let filter = LogFilter { priority: Some(Priority::Err), ..Default::default() };
        let result = apply_filter(&entries, &filter);
        assert_eq!(result.len(), 2);
        assert!(result.iter().all(|e| e.priority == Priority::Err));
    }

    #[test]
    fn bl2838_filter_by_source_case_insensitive() {
        let entries = vec![
            entry(1_000_000, Priority::Info, "Sankasi-Compositor", "frame drawn"),
            entry(2_000_000, Priority::Info, "sankasi-store", "catalog refreshed"),
            entry(3_000_000, Priority::Info, "kernel", "usb connected"),
        ];
        let filter = LogFilter { source: Some("sankasi".into()), ..Default::default() };
        assert_eq!(apply_filter(&entries, &filter).len(), 2);
    }

    #[test]
    fn bl2838_filter_by_time_range() {
        let entries = vec![
            entry(1_000_000, Priority::Info, "a", "early"),
            entry(5_000_000, Priority::Info, "b", "middle"),
            entry(10_000_000, Priority::Info, "c", "late"),
        ];
        let filter = LogFilter { start_us: Some(3_000_000), end_us: Some(7_000_000), ..Default::default() };
        let result = apply_filter(&entries, &filter);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].message, "middle");
    }

    #[test]
    fn bl2838_free_text_search_case_insensitive() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "svc", "Connection FAILED"),
            entry(2_000_000, Priority::Info, "svc", "connection established"),
            entry(3_000_000, Priority::Info, "svc", "no match here"),
        ];
        let filter = LogFilter { search: Some("connection".into()), ..Default::default() };
        assert_eq!(apply_filter(&entries, &filter).len(), 2);
    }

    #[test]
    fn bl2838_combined_filters_anded() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "svc-a", "disk error"),
            entry(2_000_000, Priority::Err, "svc-b", "network error"),
            entry(3_000_000, Priority::Info, "svc-a", "disk ok"),
        ];
        let filter = LogFilter { priority: Some(Priority::Err), source: Some("svc-a".into()), ..Default::default() };
        let result = apply_filter(&entries, &filter);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].message, "disk error");
    }

    #[test]
    fn bl2838_empty_filter_returns_all() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "a", "x"),
            entry(2_000_000, Priority::Info, "b", "y"),
        ];
        assert_eq!(apply_filter(&entries, &LogFilter::default()).len(), 2);
    }

    #[test]
    fn bl2838_export_json_valid() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "svc", "error msg"),
            entry(2_000_000, Priority::Info, "svc", "info msg"),
        ];
        let json = export(&entries, ExportFormat::Json).unwrap();
        let parsed: Vec<LogEntry> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].priority, Priority::Err);
    }

    #[test]
    fn bl2838_export_text_format() {
        let entries = vec![entry(1_000_000, Priority::Err, "svc-a", "something broke")];
        let text = export(&entries, ExportFormat::Text).unwrap();
        let lines: Vec<&str> = text.trim().lines().collect();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("err"));
        assert!(lines[0].contains("svc-a"));
    }

    #[test]
    fn bl2838_export_filtered_count_matches() {
        let entries = vec![
            entry(1_000_000, Priority::Err, "a", "e1"),
            entry(2_000_000, Priority::Info, "b", "e2"),
            entry(3_000_000, Priority::Err, "c", "e3"),
        ];
        let filter = LogFilter { priority: Some(Priority::Err), ..Default::default() };
        let filtered = apply_filter(&entries, &filter);
        let json = export(&filtered, ExportFormat::Json).unwrap();
        let parsed: Vec<LogEntry> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), filtered.len());
    }

    #[test]
    fn bl2838_all_priorities_present() {
        assert_eq!(Priority::ALL.len(), 8);
        assert_eq!(Priority::ALL[0], Priority::Emerg);
        assert_eq!(Priority::ALL[7], Priority::Debug);
    }

    #[test]
    fn bl2838_entry_serde_roundtrip() {
        let e = entry(1_700_000_000_000_000, Priority::Warning, "test-svc", "test message");
        let json = serde_json::to_string(&e).unwrap();
        let back: LogEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back, e);
    }
}
