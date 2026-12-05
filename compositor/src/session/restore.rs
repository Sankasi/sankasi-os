//! BL187: Optional session restore — save running app_ids on clean exit,
//! reopen them on next login when the Settings toggle is enabled.
//!
//! State file: `$XDG_STATE_HOME/sankasi/session.json` (else `~/.local/state/sankasi/session.json`).
//! Format: `{"apps": ["sankasi-files", "sankasi-terminal"]}`.
//! The compositor writes this on clean exit when `session_restore` is true;
//! `start-session.sh` reads it and launches each app_id before the compositor starts.

use std::path::PathBuf;

/// Path to the session state file.
fn session_state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::state_dir().unwrap_or_else(|| {
                PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state")
            })
        });
    base.join("sankasi").join("session.json")
}

/// Save the list of running app_ids to the session state file.
/// Creates parent directories if needed. Silently ignores errors (best-effort).
pub fn save_session(app_ids: &[String]) {
    save_session_to(&session_state_path(), app_ids);
}

/// Internal: save session to a specific path (for testing without env vars).
fn save_session_to(path: &std::path::Path, app_ids: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::json!({ "apps": app_ids });
    if let Err(e) = std::fs::write(path, serde_json::to_string_pretty(&json).unwrap_or_default()) {
        tracing::warn!(error = %e, path = %path.display(), "BL187: failed to save session state");
    } else {
        tracing::info!(count = app_ids.len(), path = %path.display(), "BL187: session state saved");
    }
}

/// Load the list of app_ids to restore from the session state file.
/// Returns an empty vec if the file doesn't exist or can't be parsed.
pub fn load_session() -> Vec<String> {
    load_session_from(&session_state_path())
}

/// Internal: load session from a specific path (for testing without env vars).
fn load_session_from(path: &std::path::Path) -> Vec<String> {
    let data = match std::fs::read_to_string(path) {
        Ok(d) => d,
        Err(_) => return Vec::new(),
    };
    let v: serde_json::Value = match crate::decode::json("session-state.json", &data) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "BL187: failed to parse session state");
            return Vec::new();
        }
    };
    v.get("apps")
        .and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

/// Collect unique non-shell app_ids from currently mapped windows.
/// Excludes compositor shell surfaces (Home, ControlCentre, etc.) and
/// deduplicates so multiple terminal windows don't spawn N terminals.
pub fn collect_running_apps(state: &crate::state::CompositorState) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for w in state.windows.values() {
        if w.app_id.is_empty() || w.minimized {
            continue;
        }
        // Skip shell surfaces — they're managed by the compositor itself.
        if w.app_id.starts_with("org.sankasi.") {
            continue;
        }
        if seen.insert(w.app_id.clone()) {
            apps.push(w.app_id.clone());
        }
    }
    apps.sort();
    apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn bl187_save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "bl187-roundtrip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("sankasi").join("session.json");

        let apps = vec!["sankasi-files".to_string(), "sankasi-terminal".to_string()];
        save_session_to(&path, &apps);

        let loaded = load_session_from(&path);
        assert_eq!(loaded, apps);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl187_load_missing_returns_empty() {
        let dir = std::env::temp_dir().join(format!(
            "bl187-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("sankasi").join("session.json");

        let loaded = load_session_from(&path);
        assert!(loaded.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl187_load_corrupt_returns_empty() {
        let dir = std::env::temp_dir().join(format!(
            "bl187-corrupt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sankasi = dir.join("sankasi");
        let _ = fs::create_dir_all(&sankasi);
        let path = sankasi.join("session.json");
        let _ = fs::write(&path, "not valid json{{{");

        let loaded = load_session_from(&path);
        assert!(loaded.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}