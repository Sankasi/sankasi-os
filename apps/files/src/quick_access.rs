//! BL1908: Quick access, a group of up to eight pinned folders in the sidebar. Added from a folder's context menu, reordered
//! with Alt+Up/Down on the focused row, removed from its own menu, and kept per user in
//! `$XDG_CONFIG_HOME/sankasi/files/quick-access.json`.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// The most folders Quick access holds.
pub const MAX: usize = 8;

fn file() -> PathBuf {
    let base = crate::tenv::var("XDG_CONFIG_HOME").ok().filter(|v| Path::new(v).is_absolute()).map(PathBuf::from).or_else(|| crate::tenv::var("HOME").ok().map(|h| PathBuf::from(h).join(".config"))).unwrap_or_else(|| PathBuf::from("/tmp/.config"));
    base.join("sankasi/files/quick-access.json")
}

/// The saved folders in order (missing or unreadable file: none; entries that are no longer folders stay until removed).
pub fn load() -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(file()) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    v.get("folders").and_then(|f| f.as_array()).map(|a| a.iter().filter_map(|p| p.as_str().map(PathBuf::from)).take(MAX).collect()).unwrap_or_default()
}

fn save(folders: &[PathBuf]) -> Result<(), String> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let body = serde_json::json!({ "folders": folders.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>() });
    std::fs::write(&path, serde_json::to_string_pretty(&body).unwrap_or_default()).map_err(|e| e.to_string())
}

/// BL2078: the pinned places are these (a profile switch).
pub fn replace(folders: &[PathBuf]) {
    let _ = save(&folders.iter().take(MAX).cloned().collect::<Vec<_>>());
}

/// Pin `folder`. Refused (with the reason to show) when it is not a folder, is already pinned, or the group is full.
pub fn add(folder: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("Only folders can be added to Quick access.".into());
    }
    let mut all = load();
    if all.iter().any(|p| p == folder) {
        return Err("This folder is already in Quick access.".into());
    }
    if all.len() >= MAX {
        return Err(format!("Quick access holds {MAX} folders. Remove one before adding another."));
    }
    all.push(folder.to_path_buf());
    save(&all)
}

/// Unpin `folder`; false when it was not pinned.
pub fn remove(folder: &Path) -> bool {
    let mut all = load();
    let before = all.len();
    all.retain(|p| p != folder);
    let changed = all.len() != before;
    if changed {
        let _ = save(&all);
    }
    changed
}

/// Move `folder` one place up (`delta` < 0) or down (`delta` > 0); false at the ends or when it is not pinned.
pub fn move_by(folder: &Path, delta: i32) -> bool {
    let mut all = load();
    let Some(i) = all.iter().position(|p| p == folder) else { return false };
    let j = i as i32 + delta.signum();
    if j < 0 || j as usize >= all.len() {
        return false;
    }
    all.swap(i, j as usize);
    save(&all).is_ok()
}

/// The label a pinned folder shows: its name.
pub fn label(folder: &Path) -> String {
    folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.to_string_lossy().into_owned())
}
