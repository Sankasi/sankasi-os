//! SX8: Change history for the Settings app.
//!
//! Every settings mutation is recorded with who changed it, when, and the
//! before/after values. The history supports undo (via the existing UndoStack),
//! export to JSONL, and pairwise comparison of any two entries.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use crate::Result;

/// A single recorded settings change.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChangeRecord {
    /// Unique identifier for this change entry.
    pub id: String,
    /// ISO 8601 timestamp of when the change was applied.
    pub timestamp: DateTime<Utc>,
    /// Who made the change (user ID, agent name, or "system").
    pub actor: String,
    /// The settings key that was modified (e.g. "network.wifi.ssid").
    pub key: String,
    /// The value before the change (null for newly-created keys).
    pub before: Option<serde_json::Value>,
    /// The value after the change (null for deleted keys).
    pub after: Option<serde_json::Value>,
    /// Optional undo token linking this record to the UndoStack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_token: Option<String>,
    /// Human-readable description of what changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Persistent change history backed by a JSONL file.
pub struct ChangeHistory {
    path: PathBuf,
    max_entries: usize,
}

impl ChangeHistory {
    /// Open or create a change history store at the given path.
    pub fn open(path: impl Into<PathBuf>, max_entries: usize) -> Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(Self { path, max_entries })
    }

    /// Record a new settings change. Returns the entry's ID.
    pub fn record(
        &self,
        actor: &str,
        key: &str,
        before: Option<serde_json::Value>,
        after: Option<serde_json::Value>,
        undo_token: Option<String>,
        description: Option<String>,
    ) -> Result<String> {
        let entry = ChangeRecord {
            id: generate_id(),
            timestamp: Utc::now(),
            actor: actor.to_string(),
            key: key.to_string(),
            before,
            after,
            undo_token,
            description,
        };
        self.append(&entry)?;
        self.enforce_max_entries()?;
        Ok(entry.id)
    }

    /// Read all entries from newest to oldest.
    pub fn entries(&self) -> Result<Vec<ChangeRecord>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let file = File::open(&self.path)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();
        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<ChangeRecord>(&line) {
                Ok(entry) => entries.push(entry),
                Err(_) => continue, // skip corrupt lines
            }
        }
        entries.reverse(); // newest first
        Ok(entries)
    }

    /// Export the full history as a JSON array string.
    pub fn export_json(&self) -> Result<String> {
        let entries = self.entries()?;
        Ok(serde_json::to_string_pretty(&entries)?)
    }

    /// Compare two entries by ID, returning their before/after diff.
    pub fn compare(&self, id_a: &str, id_b: &str) -> Result<Option<ChangeDiff>> {
        let entries = self.entries()?;
        let a = entries.iter().find(|e| e.id == id_a);
        let b = entries.iter().find(|e| e.id == id_b);
        match (a, b) {
            (Some(a), Some(b)) => Ok(Some(ChangeDiff {
                entry_a: a.clone(),
                entry_b: b.clone(),
                same_key: a.key == b.key,
                before_changed: a.before != b.before,
                after_changed: a.after != b.after,
            })),
            _ => Ok(None),
        }
    }

    /// Number of entries currently stored.
    pub fn len(&self) -> Result<usize> {
        Ok(self.entries()?.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    fn append(&self, entry: &ChangeRecord) -> Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{}", serde_json::to_string(entry)?)?;
        Ok(())
    }

    fn enforce_max_entries(&self) -> Result<()> {
        let entries = self.entries()?;
        if entries.len() <= self.max_entries {
            return Ok(());
        }
        // Keep only the newest max_entries entries.
        let kept = &entries[..self.max_entries];
        let mut file = File::create(&self.path)?;
        // Write oldest-first so append order is preserved.
        for entry in kept.iter().rev() {
            writeln!(file, "{}", serde_json::to_string(entry)?)?;
        }
        Ok(())
    }
}

/// Pairwise comparison result between two change records.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeDiff {
    pub entry_a: ChangeRecord,
    pub entry_b: ChangeRecord,
    /// Whether both entries modified the same settings key.
    pub same_key: bool,
    /// Whether the before-values differ.
    pub before_changed: bool,
    /// Whether the after-values differ.
    pub after_changed: bool,
}

fn generate_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rng.gen();
    format!(
        "ch_{}",
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn test_history() -> (ChangeHistory, TempDir) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("changes.jsonl");
        let h = ChangeHistory::open(&path, 100).unwrap();
        (h, dir)
    }

    #[test]
    fn sx8_record_and_list_returns_newest_first() {
        let (h, _dir) = test_history();
        let id1 = h
            .record(
                "user",
                "theme.name",
                Some("light".into()),
                Some("dark".into()),
                None,
                None,
            )
            .unwrap();
        let id2 = h
            .record(
                "user",
                "sound.volume",
                Some(50.into()),
                Some(75.into()),
                None,
                None,
            )
            .unwrap();
        let entries = h.entries().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, id2); // newest first
        assert_eq!(entries[1].id, id1);
    }

    #[test]
    fn sx8_export_json_is_valid_array() {
        let (h, _dir) = test_history();
        h.record(
            "agent",
            "network.wifi.ssid",
            Some("old".into()),
            Some("new".into()),
            None,
            Some("Wi-Fi changed".into()),
        )
        .unwrap();
        let json = h.export_json().unwrap();
        let parsed: Vec<ChangeRecord> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].actor, "agent");
    }

    #[test]
    fn sx8_compare_two_entries_detects_differences() {
        let (h, _dir) = test_history();
        let id1 = h
            .record(
                "user",
                "theme.name",
                Some("light".into()),
                Some("dark".into()),
                None,
                None,
            )
            .unwrap();
        let id2 = h
            .record(
                "user",
                "theme.name",
                Some("dark".into()),
                Some("ocean".into()),
                None,
                None,
            )
            .unwrap();
        let diff = h.compare(&id1, &id2).unwrap().unwrap();
        assert!(diff.same_key);
        assert!(diff.before_changed);
        assert!(diff.after_changed);
    }

    #[test]
    fn sx8_compare_missing_id_returns_none() {
        let (h, _dir) = test_history();
        let id1 = h
            .record("user", "x", None, Some(1.into()), None, None)
            .unwrap();
        assert!(h.compare(&id1, "nonexistent").unwrap().is_none());
    }

    #[test]
    fn sx8_max_entries_evicts_oldest() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("changes.jsonl");
        let h = ChangeHistory::open(&path, 3).unwrap();
        for i in 0..5 {
            h.record(
                "user",
                &format!("key.{i}"),
                None,
                Some(i.into()),
                None,
                None,
            )
            .unwrap();
        }
        let entries = h.entries().unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].key, "key.4"); // newest
        assert_eq!(entries[2].key, "key.2"); // oldest kept
    }

    #[test]
    fn sx8_undo_token_stored_when_provided() {
        let (h, _dir) = test_history();
        let id = h
            .record(
                "user",
                "x",
                None,
                Some(1.into()),
                Some("tok_abc".into()),
                None,
            )
            .unwrap();
        let entries = h.entries().unwrap();
        let entry = entries.iter().find(|e| e.id == id).unwrap();
        assert_eq!(entry.undo_token.as_deref(), Some("tok_abc"));
    }
}
