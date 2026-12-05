//! Audit log for the Desktop Actions API.
//!
//! Every action (success, denial, undo) appends an immutable JSONL row to
//! `~/.local/share/sankasi/desktop-actions-audit.jsonl`. The file is mode 0600.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::permissions::Scope;
use crate::Result;

/// A single audit log entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub caller: String,
    pub scope: String,
    pub target: String,
    pub action: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_token: Option<String>,
}

impl AuditEntry {
    /// Create a denial entry.
    pub fn denied(caller: &str, scope: &Scope, target: &str, action: &str) -> Self {
        Self {
            id: generate_id(),
            timestamp: Utc::now(),
            caller: caller.to_string(),
            scope: scope.to_string(),
            target: target.to_string(),
            action: action.to_string(),
            ok: false,
            error: Some("permission_denied".into()),
            undo_token: None,
        }
    }

    /// Create a success entry with optional undo token.
    pub fn success(
        caller: &str,
        scope: &Scope,
        target: &str,
        action: &str,
        undo_token: Option<String>,
    ) -> Self {
        Self {
            id: generate_id(),
            timestamp: Utc::now(),
            caller: caller.to_string(),
            scope: scope.to_string(),
            target: target.to_string(),
            action: action.to_string(),
            ok: true,
            error: None,
            undo_token,
        }
    }
}

/// Append-only audit log backed by a JSONL file.
pub struct AuditLog {
    path: PathBuf,
}

impl AuditLog {
    /// Open or create the audit log file. Sets permissions to 0600 on creation.
    pub fn open(path: &Path) -> Result<Self> {
        if !path.exists() {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            File::create(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    /// Append an entry and return its id.
    pub fn append(&mut self, entry: &AuditEntry) -> Result<String> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        let json = serde_json::to_string(entry)?;
        writeln!(file, "{}", json)?;
        Ok(entry.id.clone())
    }

    /// Read the last `limit` entries, newest first.
    pub fn read_last(&self, limit: usize) -> Result<Vec<AuditEntry>> {
        let file = File::open(&self.path)?;
        let reader = BufReader::new(file);
        let mut entries: Vec<AuditEntry> = reader
            .lines()
            .filter_map(|line| line.ok())
            .filter(|line| !line.is_empty())
            .filter_map(|line| serde_json::from_str(&line).ok())
            .collect();
        entries.reverse();
        entries.truncate(limit);
        Ok(entries)
    }
}

fn generate_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 16] = rng.gen();
    hex::encode(&bytes)
}

// hex is not in dependencies; inline a minimal encoder to avoid adding a dep.
mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn append_and_read_last() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("audit.jsonl");
        let mut log = AuditLog::open(&path).unwrap();

        let e1 = AuditEntry::success("assistant", &Scope::App, "org.kde.konsole", "launch", None);
        let e2 = AuditEntry::denied("assistant", &Scope::App, "org.kde.kate", "close");
        log.append(&e1).unwrap();
        log.append(&e2).unwrap();

        let entries = log.read_last(10).unwrap();
        assert_eq!(entries.len(), 2);
        // Newest first
        assert_eq!(entries[0].id, e2.id);
        assert_eq!(entries[1].id, e1.id);
    }

    #[test]
    fn read_last_respects_limit() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("audit.jsonl");
        let mut log = AuditLog::open(&path).unwrap();

        for i in 0..5 {
            let e = AuditEntry::success("assistant", &Scope::App, &format!("app{}", i), "launch", None);
            log.append(&e).unwrap();
        }

        let entries = log.read_last(3).unwrap();
        assert_eq!(entries.len(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn audit_file_permissions_are_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("audit.jsonl");
        let _log = AuditLog::open(&path).unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    }
}
