//! BL3540: the Logs Viewer's per-app log retention ("Keep an app's logs for": 1, 7, 30 or 90 days, default 7: docs/design/logs-viewer.md).
//! It is kept in ~/.config/sankasi/logs-viewer.json as {"retention_days": N}; the Logs Viewer reads the same file and an app's view
//! keeps what this keeps (apps/logs-viewer/src/model.rs `load_retention`).
use std::path::PathBuf;

/// The steps the Settings row cycles through (days).
pub const STEPS: [u32; 4] = [1, 7, 30, 90];
pub const DEFAULT: u32 = 7;

fn path() -> Option<PathBuf> {
    let home = crate::tenv::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config/sankasi/logs-viewer.json"))
}

/// The stored days when it is one of the steps, else the default (the viewer ignores any other value the same way).
pub fn load() -> u32 {
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["retention_days"].as_u64())
        .map(|d| d as u32)
        .filter(|d| STEPS.contains(d))
        .unwrap_or(DEFAULT)
}

pub fn set(days: u32) -> Result<(), String> {
    if !STEPS.contains(&days) {
        return Err(format!("{days} days is not a retention choice"));
    }
    let p = path().ok_or("no home folder")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, serde_json::json!({ "retention_days": days }).to_string()).map_err(|e| e.to_string())
}

pub fn label(days: u32) -> String {
    if days == 1 { "1 day".to_string() } else { format!("{days} days") }
}

/// The step after `days` (a value that is not a step moves to the first step above it, then round to 1).
pub fn next(days: u32) -> u32 {
    STEPS.iter().copied().find(|s| *s > days).unwrap_or(STEPS[0])
}
