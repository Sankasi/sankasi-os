//! BL2672: Calculator history persistence and data model.
//!
//! History is stored in `$XDG_DATA_HOME/sankasi-calculator/history.json`,
//! pruned to 50 entries on load. Each entry records timestamp, expression,
//! and result. The H-key popover displays entries newest-first; clicking
//! an entry reinserts its expression into the display.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Maximum number of history entries retained.
pub const MAX_HISTORY: usize = 50;

/// A single calculation record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// ISO 8601 timestamp of when the calculation was performed.
    pub timestamp: String,
    /// The expression as typed by the user (e.g. "2 + 3 * 4").
    pub expression: String,
    /// The evaluated result as a string (e.g. "14").
    pub result: String,
}

/// The persisted history file structure.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryFile {
    pub entries: Vec<HistoryEntry>,
}

/// Resolve the history file path from an explicit data directory.
pub fn history_path_in(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("sankasi-calculator").join("history.json")
}

/// Resolve the history file path from XDG_DATA_HOME or fallback.
pub fn history_path() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            PathBuf::from(home).join(".local").join("share")
        });
    base.join("sankasi-calculator").join("history.json")
}

/// Load history from an explicit path, pruning to MAX_HISTORY entries.
pub fn load_history_from(path: &std::path::Path) -> HistoryFile {
    let data = match std::fs::read_to_string(path) {
        Ok(d) => d,
        Err(_) => return HistoryFile::default(),
    };
    let mut file: HistoryFile = match serde_json::from_str(&data) {
        Ok(f) => f,
        Err(_) => return HistoryFile::default(),
    };
    if file.entries.len() > MAX_HISTORY {
        let drain_count = file.entries.len() - MAX_HISTORY;
        file.entries.drain(..drain_count);
    }
    file
}

/// Load history from disk, pruning to MAX_HISTORY entries (newest first).
/// Returns an empty HistoryFile if the file doesn't exist or fails to parse.
pub fn load_history() -> HistoryFile {
    let path = history_path();
    let data = match std::fs::read_to_string(&path) {
        Ok(d) => d,
        Err(_) => return HistoryFile::default(),
    };
    let mut file: HistoryFile = match serde_json::from_str(&data) {
        Ok(f) => f,
        Err(_) => return HistoryFile::default(),
    };
    // Prune to MAX_HISTORY, keeping newest entries (they are appended at end,
    // so we take the last MAX_HISTORY entries).
    if file.entries.len() > MAX_HISTORY {
        let drain_count = file.entries.len() - MAX_HISTORY;
        file.entries.drain(..drain_count);
    }
    file
}

/// Save history to an explicit path atomically (write to temp then rename).
pub fn save_history_to(file: &HistoryFile, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(file).map_err(|e| format!("serialize: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("rename: {e}"))?;
    Ok(())
}

/// Save history to disk atomically (write to temp then rename).
pub fn save_history(file: &HistoryFile) -> Result<(), String> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(file).map_err(|e| format!("serialize: {e}"))?;
    // Atomic write: temp file + rename
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("rename: {e}"))?;
    Ok(())
}

/// Append a new entry at an explicit path, prune to MAX_HISTORY, and save.
pub fn record_calculation_at(
    path: &std::path::Path,
    expression: &str,
    result: &str,
) -> Result<(), String> {
    let mut file = load_history_from(path);
    let timestamp = chrono::Utc::now().to_rfc3339();
    file.entries.push(HistoryEntry {
        timestamp,
        expression: expression.to_string(),
        result: result.to_string(),
    });
    while file.entries.len() > MAX_HISTORY {
        file.entries.remove(0);
    }
    save_history_to(&file, path)
}

/// Append a new entry, prune to MAX_HISTORY, and save.
pub fn record_calculation(expression: &str, result: &str) -> Result<(), String> {
    let mut file = load_history();
    let timestamp = chrono::Utc::now().to_rfc3339();
    file.entries.push(HistoryEntry {
        timestamp,
        expression: expression.to_string(),
        result: result.to_string(),
    });
    // Prune oldest entries if over limit
    while file.entries.len() > MAX_HISTORY {
        file.entries.remove(0);
    }
    save_history(&file)
}

/// Clear all history entries at an explicit path and save.
pub fn clear_history_at(path: &std::path::Path) -> Result<(), String> {
    save_history_to(&HistoryFile::default(), path)
}

/// Clear all history entries and save.
pub fn clear_history() -> Result<(), String> {
    let file = HistoryFile::default();
    save_history(&file)
}

/// Return entries from an explicit path in display order (newest first).
pub fn entries_newest_first_from(path: &std::path::Path) -> Vec<HistoryEntry> {
    let file = load_history_from(path);
    file.entries.into_iter().rev().collect()
}

/// Return entries in display order (newest first).
pub fn entries_newest_first() -> Vec<HistoryEntry> {
    let file = load_history();
    file.entries.into_iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_path(dir: &tempfile::TempDir) -> PathBuf {
        let p = dir.path().join("sankasi-calculator");
        std::fs::create_dir_all(&p).unwrap();
        p.join("history.json")
    }

    #[test]
    fn bl2672_history_prunes_to_50_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = test_path(&dir);

        let mut file = HistoryFile::default();
        for i in 0..60 {
            file.entries.push(HistoryEntry {
                timestamp: format!("2025-01-01T00:00:{i:02}Z"),
                expression: format!("{i} + 1"),
                result: format!("{}", i + 1),
            });
        }
        save_history_to(&file, &path).unwrap();

        let loaded = load_history_from(&path);
        assert_eq!(
            loaded.entries.len(),
            MAX_HISTORY,
            "BL2672: history must be pruned to {MAX_HISTORY} entries on load"
        );
        assert_eq!(
            loaded.entries[0].expression, "10 + 1",
            "BL2672: oldest surviving entry must be index 10"
        );
        assert_eq!(
            loaded.entries[49].expression, "59 + 1",
            "BL2672: newest entry must be index 59"
        );
    }

    #[test]
    fn bl2672_record_calculation_appends_and_prunes() {
        let dir = tempfile::tempdir().unwrap();
        let path = test_path(&dir);

        for i in 0..60 {
            record_calculation_at(&path, &format!("{i} * 2"), &format!("{}", i * 2)).unwrap();
        }

        let loaded = load_history_from(&path);
        assert_eq!(
            loaded.entries.len(),
            MAX_HISTORY,
            "BL2672: record_calculation must prune to {MAX_HISTORY}"
        );
        assert_eq!(loaded.entries[0].expression, "10 * 2");
        assert_eq!(loaded.entries[49].expression, "59 * 2");
    }

    #[test]
    fn bl2672_clear_history_empties_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = test_path(&dir);

        record_calculation_at(&path, "1 + 1", "2").unwrap();
        assert_eq!(load_history_from(&path).entries.len(), 1);

        clear_history_at(&path).unwrap();
        assert_eq!(
            load_history_from(&path).entries.len(),
            0,
            "BL2672: clear_history must empty all entries"
        );
    }

    #[test]
    fn bl2672_entries_newest_first_ordering() {
        let dir = tempfile::tempdir().unwrap();
        let path = test_path(&dir);

        record_calculation_at(&path, "first", "1").unwrap();
        record_calculation_at(&path, "second", "2").unwrap();
        record_calculation_at(&path, "third", "3").unwrap();

        let entries = entries_newest_first_from(&path);
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries[0].expression, "third",
            "BL2672: newest entry must be first in display order"
        );
        assert_eq!(
            entries[2].expression, "first",
            "BL2672: oldest entry must be last in display order"
        );
    }

    #[test]
    fn bl2672_persistence_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = test_path(&dir);

        record_calculation_at(&path, "42 / 6", "7").unwrap();
        let loaded = load_history_from(&path);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].expression, "42 / 6");
        assert_eq!(loaded.entries[0].result, "7");
    }
}
