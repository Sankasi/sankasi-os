//! BL3491: the files the editor opened, kept across runs for File > Open Recent: `$XDG_STATE_HOME/sankasi/text-editor/recent.json`
//! (else `~/.local/state/...`), newest access first, at most 50 entries (older ones and files that are gone are dropped when it is
//! written), the menu shows the newest 10.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use std::path::{Path, PathBuf};

/// How many entries the file keeps.
pub const MAX_ENTRIES: usize = 50;
/// How many the menu shows.
pub const SHOWN: usize = 10;
/// A path longer than this shows as its parent folder and file name.
pub const LONG_PATH: usize = 40;
/// What the menu says when there is nothing to open (caption 12 px, `text_muted`).
pub const EMPTY_LABEL: &str = "No recent files";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    /// (path, when it was last opened or saved, in seconds since the epoch)
    entries: Vec<(PathBuf, u64)>,
    /// where it is stored; None keeps it in memory (tests, no home)
    file: Option<PathBuf>,
}

pub fn state_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|s| !s.is_empty()).map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("sankasi").join("text-editor").join("recent.json"))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Recent {
    /// The list stored in `file` (empty when there is none or it cannot be read), written back there as it changes.
    pub fn load(file: Option<PathBuf>) -> Recent {
        let entries = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| {
                v["recent"].as_array().map(|a| {
                    a.iter()
                        .filter_map(|e| Some((PathBuf::from(e["path"].as_str()?), e["accessed"].as_u64().unwrap_or(0))))
                        .collect::<Vec<_>>()
                })
            })
            .unwrap_or_default();
        Recent { entries, file }
    }

    pub fn in_memory() -> Recent {
        Recent::default()
    }

    /// The file `path` was just opened or saved at `at`: it is first, once.
    pub fn record(&mut self, path: &Path, at: u64) {
        self.entries.retain(|(p, _)| p != path);
        // at the front: of two opened in the same second the later one is the newer (the sort below is stable)
        self.entries.insert(0, (path.to_path_buf(), at));
        self.prune();
        self.save();
    }

    /// Newest first, then at most [`MAX_ENTRIES`], and only files that still exist (a stored path that is gone is dropped).
    fn prune(&mut self) {
        self.entries.sort_by(|a, b| b.1.cmp(&a.1));
        self.entries.retain(|(p, _)| p.exists());
        self.entries.truncate(MAX_ENTRIES);
    }

    fn save(&self) {
        let Some(f) = &self.file else { return };
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let v: Vec<serde_json::Value> = self.entries.iter().map(|(p, t)| serde_json::json!({"path": p.display().to_string(), "accessed": t})).collect();
        let tmp = f.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::json!({ "recent": v }).to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, f);
        }
    }

    /// The paths the menu shows, newest first.
    pub fn shown(&self) -> Vec<PathBuf> {
        let mut v: Vec<&(PathBuf, u64)> = self.entries.iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().take(SHOWN).map(|(p, _)| p.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The menu text of a path: the whole path while it is short, else the parent folder and the file name (`Documents/report.pdf`).
pub fn label(path: &Path) -> String {
    let full = path.display().to_string();
    if full.chars().count() <= LONG_PATH {
        return full;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match path.parent().and_then(|p| p.file_name()) {
        Some(parent) => format!("{}/{}", parent.to_string_lossy(), name),
        None => name,
    }
}
