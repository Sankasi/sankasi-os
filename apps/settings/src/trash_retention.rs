//! BL1846: the Trash retention setting ("Automatically delete items older than": Never, 7, 30 or 90 days, default Never: BL2632, spec section 2.3).
//! It is kept in ~/.config/sankasi/trash.json as {"retention_days": N} (0 = never); Files reads the same file and its
//! login and daily job enforces it (apps/files/src/trash_service.rs).
use std::path::PathBuf;

/// The steps the Settings row cycles through (days; 0 = never).
pub const STEPS: [u32; 4] = [0, 7, 30, 90];
pub const DEFAULT: u32 = 0;

fn path() -> Option<PathBuf> {
    let home = crate::tenv::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config/sankasi/trash.json"))
}

pub fn load() -> u32 {
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["retention_days"].as_u64())
        .map(|d| d as u32)
        .unwrap_or(DEFAULT)
}

pub fn set(days: u32) -> Result<(), String> {
    let p = path().ok_or("no home folder")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, serde_json::json!({ "retention_days": days }).to_string()).map_err(|e| e.to_string())
}

pub fn label(days: u32) -> String {
    match days {
        0 => "Never".to_string(),
        1 => "1 day".to_string(),
        d => format!("{d} days"),
    }
}

/// The step after `days` (a value that is not a step moves to the first step above it).
pub fn next(days: u32) -> u32 {
    STEPS.iter().copied().find(|s| *s > days && *s != 0).unwrap_or(0)
}
