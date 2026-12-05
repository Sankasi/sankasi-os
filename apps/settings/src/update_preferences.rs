//! BL571: Settings uses the same check schedule and successful-check status as
//! the Store and the background update checker. Choosing a schedule never
//! installs packages or starts a privileged package transaction.
use sankasi_updates::Schedule;
use std::path::PathBuf;

pub fn label(schedule: Schedule) -> &'static str {
    schedule.label()
}

pub fn config_path() -> Result<PathBuf, String> {
    if let Ok(base) = crate::tenv::var("XDG_CONFIG_HOME") {
        if !base.is_empty() {
            return Ok(PathBuf::from(base).join("sankasi/auto-updates.json"));
        }
    }
    crate::tenv::var("HOME")
        .map(|home| PathBuf::from(home).join(".config/sankasi/auto-updates.json"))
        .map_err(|_| "HOME is not set".to_string())
}

pub fn load() -> Schedule {
    config_path().map(|path| sankasi_updates::preferences::load_schedule(&path)).unwrap_or_default()
}

pub fn save(schedule: Schedule) -> Result<(), String> {
    sankasi_updates::preferences::save_schedule(&config_path()?, schedule).map_err(|e| e.to_string())
}

pub fn status_path() -> PathBuf {
    let base = crate::tenv::var("XDG_STATE_HOME")
        .ok()
        .filter(|base| !base.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("sankasi/updates.json")
}

pub fn last_checked() -> Option<u64> {
    sankasi_updates::preferences::checked_at(&status_path())
}

pub fn last_checked_label() -> String {
    last_checked()
        .map(|time| format!("{} UTC", sankasi_updates::format_timestamp(time)))
        .unwrap_or_else(|| "Not checked yet".into())
}

#[cfg(test)]
#[path = "bl571_policy_tests.rs"]
mod bl571_policy_tests;
