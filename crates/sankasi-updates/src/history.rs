//! BL2833: Update history pane data model.
//!
//! Provides a chronological list of past updates with date, version,
//! changelog summary, and status badge. The list is sorted newest-first
//! and paginated at 20 entries per page with a "Load More" mechanism.

use serde::{Deserialize, Serialize};

/// Maximum number of changelog summary lines shown before truncation.
pub const MAX_SUMMARY_LINES: usize = 3;

/// Number of history entries per page for pagination.
pub const PAGE_SIZE: usize = 20;

/// The outcome of an update operation, displayed as a status badge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStatus {
    /// Update was successfully installed.
    Installed,
    /// Update was rolled back after a failure or user action.
    RolledBack,
    /// Update failed to install; a log is available.
    Failed,
}

impl UpdateStatus {
    /// The display label for the status badge.
    pub fn label(&self) -> &'static str {
        match self {
            UpdateStatus::Installed => "Installed",
            UpdateStatus::RolledBack => "Rolled back",
            UpdateStatus::Failed => "Failed",
        }
    }

    /// The design token name for the badge colour.
    /// - Installed → success
    /// - RolledBack → warning
    /// - Failed → danger
    pub fn token(&self) -> &'static str {
        match self {
            UpdateStatus::Installed => "success",
            UpdateStatus::RolledBack => "warning",
            UpdateStatus::Failed => "danger",
        }
    }
}

/// One entry in the update history list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Unix epoch seconds (UTC) when the update was applied.
    pub timestamp: u64,
    /// Version string (e.g. "1.2.3-1").
    pub version: String,
    /// Changelog summary text (may be multi-line; UI truncates to
    /// `MAX_SUMMARY_LINES` with a "Show more" link).
    pub changelog_summary: String,
    /// Outcome of the update.
    pub status: UpdateStatus,
    /// Path to the log file when `status` is `Failed`; empty otherwise.
    pub log_path: String,
}

impl HistoryEntry {
    /// The formatted date string for display (`caption` 12/16 `text_muted`).
    /// Format: "YYYY-MM-DD HH:MM" in UTC.
    pub fn date_display(&self) -> String {
        crate::format_timestamp(self.timestamp)
    }

    /// Whether the changelog summary exceeds the truncation limit and
    /// should show a "Show more" link.
    pub fn needs_truncation(&self) -> bool {
        self.changelog_summary.lines().count() > MAX_SUMMARY_LINES
    }

    /// The truncated changelog summary (first `MAX_SUMMARY_LINES` lines).
    pub fn truncated_summary(&self) -> String {
        self.changelog_summary
            .lines()
            .take(MAX_SUMMARY_LINES)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether this entry has a viewable log (only failed entries).
    pub fn has_log(&self) -> bool {
        self.status == UpdateStatus::Failed && !self.log_path.is_empty()
    }
}

/// A page of history entries for paginated display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryPage {
    /// The entries on this page (newest-first within the page).
    pub entries: Vec<HistoryEntry>,
    /// Zero-based page index.
    pub page_index: usize,
    /// Total number of entries across all pages.
    pub total_entries: usize,
    /// Whether there are more entries beyond this page.
    pub has_more: bool,
}

/// Sorts entries newest-first and returns a paginated slice.
///
/// `all_entries` may be in any order; this function sorts by timestamp
/// descending before slicing.
pub fn paginate(all_entries: &[HistoryEntry], page_index: usize) -> HistoryPage {
    let mut sorted: Vec<&HistoryEntry> = all_entries.iter().collect();
    sorted.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    let total = sorted.len();
    let start = page_index * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total);

    let entries: Vec<HistoryEntry> = if start < total {
        sorted[start..end].iter().map(|e| (*e).clone()).collect()
    } else {
        Vec::new()
    };

    HistoryPage {
        entries,
        page_index,
        total_entries: total,
        has_more: end < total,
    }
}

/// Loads history entries from a JSON file. Returns an empty vec on any
/// I/O or parse error (the UI shows an empty state).
pub fn load_history(path: &std::path::Path) -> Vec<HistoryEntry> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// Saves history entries to a JSON file atomically (write to temp, rename).
pub fn save_history(path: &std::path::Path, entries: &[HistoryEntry]) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, json.as_bytes())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(ts: u64, version: &str, status: UpdateStatus) -> HistoryEntry {
        HistoryEntry {
            timestamp: ts,
            version: version.to_string(),
            changelog_summary: format!("Update to {version}"),
            status: status.clone(),
            log_path: if status == UpdateStatus::Failed {
                "/var/log/sankasi-update-fail.log".to_string()
            } else {
                String::new()
            },
        }
    }

    #[test]
    fn bl2833_status_labels_and_tokens_match_spec() {
        assert_eq!(UpdateStatus::Installed.label(), "Installed");
        assert_eq!(UpdateStatus::RolledBack.label(), "Rolled back");
        assert_eq!(UpdateStatus::Failed.label(), "Failed");

        assert_eq!(UpdateStatus::Installed.token(), "success");
        assert_eq!(UpdateStatus::RolledBack.token(), "warning");
        assert_eq!(UpdateStatus::Failed.token(), "danger");
    }

    #[test]
    fn bl2833_paginate_sorts_newest_first_and_respects_page_size() {
        let entries: Vec<HistoryEntry> = (0..45)
            .map(|i| make_entry(1_700_000_000 + i * 3600, &format!("1.0.{i}"), UpdateStatus::Installed))
            .collect();

        // Page 0: 20 entries, newest first
        let p0 = paginate(&entries, 0);
        assert_eq!(p0.entries.len(), PAGE_SIZE);
        assert_eq!(p0.total_entries, 45);
        assert_eq!(p0.page_index, 0);
        assert!(p0.has_more);
        assert_eq!(p0.entries[0].version, "1.0.44");
        assert_eq!(p0.entries[19].version, "1.0.25");

        // Page 1: 20 entries
        let p1 = paginate(&entries, 1);
        assert_eq!(p1.entries.len(), PAGE_SIZE);
        assert!(p1.has_more);
        assert_eq!(p1.entries[0].version, "1.0.24");

        // Page 2: 5 remaining entries, no more
        let p2 = paginate(&entries, 2);
        assert_eq!(p2.entries.len(), 5);
        assert!(!p2.has_more);
        assert_eq!(p2.entries[0].version, "1.0.4");
        assert_eq!(p2.entries[4].version, "1.0.0");

        // Page beyond range: empty
        let p3 = paginate(&entries, 3);
        assert!(p3.entries.is_empty());
        assert!(!p3.has_more);
    }

    #[test]
    fn bl2833_paginate_with_unsorted_input_produces_sorted_output() {
        let entries = vec![
            make_entry(1_700_000_000, "1.0.0", UpdateStatus::Installed),
            make_entry(1_700_010_000, "1.0.3", UpdateStatus::Failed),
            make_entry(1_700_005_000, "1.0.1", UpdateStatus::RolledBack),
            make_entry(1_700_008_000, "1.0.2", UpdateStatus::Installed),
        ];

        let page = paginate(&entries, 0);
        assert_eq!(page.entries.len(), 4);
        assert_eq!(page.entries[0].version, "1.0.3");
        assert_eq!(page.entries[1].version, "1.0.2");
        assert_eq!(page.entries[2].version, "1.0.1");
        assert_eq!(page.entries[3].version, "1.0.0");
    }

    #[test]
    fn bl2833_changelog_truncation_at_max_summary_lines() {
        let short = HistoryEntry {
            timestamp: 1_700_000_000,
            version: "1.0.0".into(),
            changelog_summary: "Line 1\nLine 2\nLine 3".into(),
            status: UpdateStatus::Installed,
            log_path: String::new(),
        };
        assert!(!short.needs_truncation());
        assert_eq!(short.truncated_summary(), "Line 1\nLine 2\nLine 3");

        let long = HistoryEntry {
            timestamp: 1_700_000_000,
            version: "1.0.0".into(),
            changelog_summary: "Line 1\nLine 2\nLine 3\nLine 4\nLine 5".into(),
            status: UpdateStatus::Installed,
            log_path: String::new(),
        };
        assert!(long.needs_truncation());
        assert_eq!(long.truncated_summary(), "Line 1\nLine 2\nLine 3");
    }

    #[test]
    fn bl2833_has_log_only_for_failed_entries_with_path() {
        let failed = make_entry(1_700_000_000, "1.0.0", UpdateStatus::Failed);
        assert!(failed.has_log());

        let installed = make_entry(1_700_000_000, "1.0.0", UpdateStatus::Installed);
        assert!(!installed.has_log());

        let failed_no_path = HistoryEntry {
            timestamp: 1_700_000_000,
            version: "1.0.0".into(),
            changelog_summary: "fail".into(),
            status: UpdateStatus::Failed,
            log_path: String::new(),
        };
        assert!(!failed_no_path.has_log());
    }

    #[test]
    fn bl2833_date_display_uses_format_timestamp() {
        let entry = make_entry(1_700_000_000, "1.0.0", UpdateStatus::Installed);
        let display = entry.date_display();
        // 1_700_000_000 epoch = 2023-11-14 22:13 UTC
        assert_eq!(display, "2023-11-14 22:13");
    }

    #[test]
    fn bl2833_save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");

        let entries = vec![
            make_entry(1_700_000_000, "1.0.0", UpdateStatus::Installed),
            make_entry(1_700_010_000, "1.0.1", UpdateStatus::Failed),
            make_entry(1_700_005_000, "1.0.2", UpdateStatus::RolledBack),
        ];

        save_history(&path, &entries).unwrap();
        let loaded = load_history(&path);
        assert_eq!(loaded, entries);
    }

    #[test]
    fn bl2833_load_returns_empty_for_missing_or_invalid_file() {
        assert!(load_history(std::path::Path::new("/nonexistent/history.json")).is_empty());

        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "not valid json").unwrap();
        assert!(load_history(&bad).is_empty());
    }

    #[test]
    fn bl2833_empty_history_paginates_to_empty_page() {
        let page = paginate(&[], 0);
        assert!(page.entries.is_empty());
        assert_eq!(page.total_entries, 0);
        assert!(!page.has_more);
        assert_eq!(page.page_index, 0);
    }
}