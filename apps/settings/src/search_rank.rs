//! BL3470: how Settings search ranks its results. Exact pane-title matches come first, then a match in a setting's label, then a match in
//! a pane's description text (its keywords); a pane visited recently is boosted by 20 % (design decision of the row). The visits are
//! remembered per pane with the time of the last one and kept in `$XDG_STATE_HOME/sankasi/settings-visits.json` so the boost survives a
//! restart. The search runs on a worker thread, so the visits live in a process-wide table.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::collections::HashMap;
use std::sync::Mutex;

/// The recency boost: a pane visited within `RECENT_WINDOW_SECS` scores 20 % higher.
pub const BOOST: f32 = 1.2;
/// "Recently": the last week.
pub const RECENT_WINDOW_SECS: u64 = 7 * 86_400;

/// Score of an exact pane-title match, a title that starts with the query, a title containing every term.
pub const TITLE_EXACT: f32 = 1000.0;
pub const TITLE_PREFIX: f32 = 900.0;
pub const TITLE_TERMS: f32 = 800.0;
/// A setting's label contains the terms.
pub const SETTING_LABEL: f32 = 500.0;
/// A setting that matched through its section's own terms.
pub const SETTING_TERMS: f32 = 450.0;
/// The pane matched through its keywords (its description text).
pub const DESCRIPTION: f32 = 200.0;
/// A fuzzy (typo-tolerant) match is worth a tenth of the same exact match.
pub const FUZZY_FACTOR: f32 = 0.1;

static VISITS: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn path() -> Option<std::path::PathBuf> {
    let base = crate::tenv::var("XDG_STATE_HOME")
        .ok()
        .filter(|b| !b.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| crate::tenv::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".local/state")))?;
    Some(base.join("sankasi/settings-visits.json"))
}

/// Read the remembered visits (called once when Settings starts).
pub fn load() {
    let map: HashMap<usize, u64> = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<HashMap<String, u64>>(&t).ok())
        .map(|m| m.into_iter().filter_map(|(k, v)| k.parse().ok().map(|k| (k, v))).collect())
        .unwrap_or_default();
    if let Ok(mut v) = VISITS.lock() {
        *v = Some(map);
    }
}

/// A pane was opened: remember when, and keep the file.
pub fn note_visit(panel: usize) {
    note_visit_at(panel, now_secs());
}

pub fn note_visit_at(panel: usize, at: u64) {
    let snapshot = {
        let Ok(mut v) = VISITS.lock() else { return };
        let m = v.get_or_insert_with(HashMap::new);
        m.insert(panel, at);
        m.clone()
    };
    if let Some(p) = path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let as_text: HashMap<String, u64> = snapshot.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let _ = std::fs::write(p, serde_json::to_string(&as_text).unwrap_or_default());
    }
}

/// 1.2 for a pane visited within the last week, else 1.0.
pub fn boost(panel: usize) -> f32 {
    boost_at(panel, now_secs())
}

pub fn boost_at(panel: usize, now: u64) -> f32 {
    let last = VISITS.lock().ok().and_then(|v| v.as_ref().and_then(|m| m.get(&panel).copied()));
    match last {
        Some(t) if now.saturating_sub(t) <= RECENT_WINDOW_SECS => BOOST,
        _ => 1.0,
    }
}

/// Forget every visit (tests, and "clear history").
pub fn clear() {
    if let Ok(mut v) = VISITS.lock() {
        *v = Some(HashMap::new());
    }
}

/// Serialises the tests that use the process-wide table.
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
#[path = "bl3470_tests.rs"]
mod bl3470_tests;
