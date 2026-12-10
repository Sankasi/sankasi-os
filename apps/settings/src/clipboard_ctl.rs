//! BL1826: the channel between Settings' Privacy & Security "Clipboard history" group and the compositor seat that keeps the
//! history (BL1825). This one file is compiled into both programs, so the two sides cannot disagree on the format.
//!
//! * the switch is the `clipboard_history` key of desktop.json (the compositor re-reads it live);
//! * Clear and Pin are one JSON line each appended to `$XDG_RUNTIME_DIR/sankasi/clipboard-history.ctl` (tmpfs, mode 0600),
//!   which the compositor takes and empties;
//! * the compositor writes the list Settings shows (labels only, never the data) to `clipboard-history.json` beside it.
//!   Both files live on the session's tmpfs and go with the session: nothing here reaches a disk.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

/// desktop.json key of the on/off switch (default on).
pub const CONFIG_KEY: &str = "clipboard_history";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// forget everything except pinned entries that are not sensitive
    Clear,
    /// pin or unpin one entry
    Pin { id: u64, pinned: bool },
}

/// One row of the list Settings shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotEntry {
    pub id: u64,
    pub label: String,
    pub pinned: bool,
    pub image: bool,
}

fn run_dir() -> Option<PathBuf> {
    crate::clip_env::var("XDG_RUNTIME_DIR").ok().filter(|v| !v.is_empty()).map(|v| PathBuf::from(v).join("sankasi"))
}

pub fn ctl_path() -> Option<PathBuf> {
    run_dir().map(|d| d.join("clipboard-history.ctl"))
}

pub fn snapshot_path() -> Option<PathBuf> {
    run_dir().map(|d| d.join("clipboard-history.json"))
}

/// Ask the compositor to do `cmd`.
pub fn send(cmd: &Command) -> Result<(), String> {
    let path = ctl_path().ok_or("no XDG_RUNTIME_DIR")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    let line = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

/// The commands waiting, taken: the file is emptied.
pub fn take_commands() -> Vec<Command> {
    let Some(path) = ctl_path() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
    if text.is_empty() {
        return Vec::new();
    }
    let _ = std::fs::write(&path, "");
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// What the compositor last published (newest first); empty when it has published nothing.
pub fn entries() -> Vec<SnapshotEntry> {
    snapshot_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Publish the list (the compositor side).
pub fn publish(entries: &[SnapshotEntry]) -> Result<(), String> {
    let path = snapshot_path().ok_or("no XDG_RUNTIME_DIR")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(entries).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(tmp, path).map_err(|e| e.to_string())
}

/// Remove the published list (recording went off: nothing about the history stays visible).
pub fn unpublish() {
    if let Some(p) = snapshot_path() {
        let _ = std::fs::remove_file(p);
    }
}
