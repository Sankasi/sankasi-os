//! BL9891 (owner/settings-mac-spotlight): the Spotlight page's search preferences.
//!
//! The Spotlight pane (panels/spotlight.rs) writes `~/.config/sankasi/search.json`; the
//! launcher's Spotlight-style search reads the same file (apps/launcher/src/search_prefs.rs
//! mirrors the schema). Missing keys take their defaults, so a machine that never opened
//! the pane keeps every result kind.
//!
//! The mapping from the captured macOS page (design-review/mac-settings-1215/mac/spotlight.png):
//! "Show Related Content" gates the quick-answer (calculator) rows; "Results from System"
//! splits into Apps, Files, Folders and Menu Items (the Settings deep-link rows Sankasi's
//! search shows), each gating that section of the launcher's result list.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The five switches the Spotlight page controls, all on by default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchPrefs {
    /// "Show Related Content": quick answers (calculator) may appear with results.
    pub show_related_content: bool,
    /// "Results from System > Apps": installed applications appear in search.
    pub results_apps: bool,
    /// "Results from System > Files": files appear in search.
    pub results_files: bool,
    /// "Results from System > Folders": folder matches appear in search.
    pub results_folders: bool,
    /// "Results from System > Menu Items": Settings deep-link rows appear in search.
    pub results_menu_items: bool,
}

impl Default for SearchPrefs {
    fn default() -> Self {
        Self {
            show_related_content: true,
            results_apps: true,
            results_files: true,
            results_folders: true,
            results_menu_items: true,
        }
    }
}

/// Path to the search preferences file (same directory as desktop.json).
pub fn path() -> PathBuf {
    let config_dir = crate::tenv::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
            PathBuf::from(home).join(".config")
        });
    config_dir.join("sankasi").join("search.json")
}

/// Load the preferences; a missing or unreadable file leaves the defaults.
pub fn load() -> SearchPrefs {
    let text = match std::fs::read_to_string(path()) {
        Ok(t) => t,
        Err(_) => return SearchPrefs::default(),
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// Write the preferences, creating the directory if needed.
pub fn save(prefs: &SearchPrefs) -> Result<(), String> {
    let path = path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| format!("could not serialise: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Flip one switch by its key ("show_related_content", "results_apps", "results_files",
/// "results_folders" or "results_menu_items"); returns the new value. An unknown key is an error.
pub fn toggle(key: &str) -> Result<bool, String> {
    let mut prefs = load();
    let now = match key {
        "show_related_content" => {
            prefs.show_related_content = !prefs.show_related_content;
            prefs.show_related_content
        }
        "results_apps" => {
            prefs.results_apps = !prefs.results_apps;
            prefs.results_apps
        }
        "results_files" => {
            prefs.results_files = !prefs.results_files;
            prefs.results_files
        }
        "results_folders" => {
            prefs.results_folders = !prefs.results_folders;
            prefs.results_folders
        }
        "results_menu_items" => {
            prefs.results_menu_items = !prefs.results_menu_items;
            prefs.results_menu_items
        }
        other => return Err(format!("unknown search preference: {other}")),
    };
    save(&prefs)?;
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9891: defaults are all on, so an untouched machine searches everything.
    #[test]
    fn bl9891_defaults_are_all_on() {
        let d = SearchPrefs::default();
        assert!(d.show_related_content && d.results_apps && d.results_files && d.results_folders && d.results_menu_items);
        assert_eq!(load(), SearchPrefs::default(), "no file means defaults");
    }

    /// BL9891: toggle persists across load, one key at a time.
    #[test]
    fn bl9891_toggle_persists_to_search_json() {
        let now = toggle("results_files").expect("toggle");
        assert!(!now);
        let prefs = load();
        assert!(!prefs.results_files);
        assert!(prefs.results_apps, "only the toggled key changes");
        assert!(toggle("results_files").expect("toggle"));
        assert!(load().results_files);
    }

    /// BL9891: an unknown key is refused and leaves the file untouched.
    #[test]
    fn bl9891_unknown_key_is_refused() {
        let before = load();
        assert!(toggle("results_clipboard").is_err());
        assert_eq!(load(), before);
    }

    /// BL9891: a partial file from another writer keeps defaults for the rest.
    #[test]
    fn bl9891_partial_file_merges_with_defaults() {
        // serde without default attributes would fail the whole parse; a
        // hand-written file from the pane always carries every key, but an
        // older/truncated file must not brick the search.
        std::fs::create_dir_all(path().parent().unwrap()).unwrap();
        std::fs::write(path(), r#"{"results_apps": false}"#).unwrap();
        let prefs = load();
        assert!(!prefs.results_apps);
    }
}