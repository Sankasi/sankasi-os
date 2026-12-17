//! BL9891 (owner/settings-mac-spotlight): the search preferences the Spotlight page writes.
//!
//! Reads `~/.config/sankasi/search.json` — the file Settings' Spotlight pane
//! (apps/settings/src/panels/spotlight.rs, schema in apps/settings/src/search_prefs.rs)
//! writes — so the page's switches gate this search live. Missing keys take their defaults.

/// The five switches, with defaults; the file may omit any of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPrefs {
    /// "Show Related Content": quick answers (calculator) may appear.
    pub show_related_content: bool,
    /// "Results from System > Apps".
    pub results_apps: bool,
    /// "Results from System > Files".
    pub results_files: bool,
    /// "Results from System > Folders".
    pub results_folders: bool,
    /// "Results from System > Menu Items" (the Settings deep-link rows).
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

/// The preferences file path (`$XDG_CONFIG_HOME/sankasi/search.json`, else `$HOME/.config/sankasi/search.json`).
pub fn path() -> std::path::PathBuf {
    let config = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
            std::path::PathBuf::from(home).join(".config")
        });
    config.join("sankasi").join("search.json")
}

fn flag(value: &serde_json::Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

#[cfg(test)]
thread_local! {
    /// Tests only: a per-thread file to read instead of the real path, so tests
    /// never move the process-global HOME (other launcher tests do that).
    static TEST_PATH: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
/// Point this thread's load() at `path` (None restores the real path).
pub fn set_test_path(path: Option<std::path::PathBuf>) {
    TEST_PATH.with(|p| *p.borrow_mut() = path);
}

/// Load the preferences; a missing, unreadable or partial file leaves the defaults.
pub fn load() -> SearchPrefs {
    #[cfg(test)]
    let file = TEST_PATH.with(|p| p.borrow().clone()).unwrap_or_else(|| path());
    #[cfg(not(test))]
    let file = path();
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(_) => return SearchPrefs::default(),
    };
    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return SearchPrefs::default(),
    };
    SearchPrefs {
        show_related_content: flag(&value, "show_related_content", true),
        results_apps: flag(&value, "results_apps", true),
        results_files: flag(&value, "results_files", true),
        results_folders: flag(&value, "results_folders", true),
        results_menu_items: flag(&value, "results_menu_items", true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test at a time may move HOME (load() reads the environment).
    static HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    use std::io::Write;

    fn write_prefs(body: &str) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(body.as_bytes()).unwrap();
        f
    }

    /// BL9891: the launcher reads exactly what the Settings Spotlight pane writes.
    #[test]
    fn bl9891_launcher_reads_the_settings_search_json() {
        // the exact shape Settings' search_prefs::save writes (serde_json pretty output)
        let f = write_prefs(r#"{
  "show_related_content": false,
  "results_apps": true,
  "results_files": false,
  "results_folders": true,
  "results_menu_items": false
}"#);
        set_test_path(Some(f.path().to_path_buf()));
        let prefs = load();
        assert!(!prefs.show_related_content);
        assert!(prefs.results_apps);
        assert!(!prefs.results_files);
        assert!(prefs.results_folders);
        assert!(!prefs.results_menu_items);
        set_test_path(None);
    }

    /// BL9891: no file means everything searches.
    #[test]
    fn bl9891_missing_file_keeps_everything_on() {
        set_test_path(Some(std::path::PathBuf::from("/nonexistent/bl9891-search.json")));
        assert_eq!(load(), SearchPrefs::default());
        set_test_path(None);
    }

    /// BL9891: a partial or corrupt file keeps the defaults for what it lacks.
    #[test]
    fn bl9891_partial_file_keeps_defaults() {
        let f = write_prefs(r#"{"results_apps": false}"#);
        set_test_path(Some(f.path().to_path_buf()));
        let prefs = load();
        assert!(!prefs.results_apps);
        assert!(prefs.results_files && prefs.show_related_content);
        set_test_path(None);
        let bad = write_prefs("not json");
        set_test_path(Some(bad.path().to_path_buf()));
        assert_eq!(load(), SearchPrefs::default());
        set_test_path(None);
    }
}
