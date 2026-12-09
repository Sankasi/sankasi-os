//! Persistent application state for Files (BL173).
//!
//! Saves and restores last folder, view mode, and window geometry
//! to `~/.config/sankasi/files/state.json`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// View mode matching `crate::view::ViewMode`, serialized independently
/// so changes to the view module don't break persisted state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersistedViewMode {
    List,
    Grid,
    Column,
    Tree,
    Gallery,
    Timeline,
    Details,
    Developer,
}

impl Default for PersistedViewMode {
    fn default() -> Self {
        Self::List
    }
}

/// Window geometry saved across sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
}

impl Default for WindowState {
    fn default() -> Self {
        Self { width: 1120, height: 760 }
    }
}

/// BL4884: the adjustable density tier (0 Compact, 1 Standard, 2 Spacious), saved across sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PersistedDensity {
    Compact,
    #[default]
    Standard,
    Spacious,
}

impl PersistedDensity {
    /// BL4884: the numeric tier `crate::view::density()` stores.
    pub fn tier(self) -> u8 {
        match self { Self::Compact => 0, Self::Standard => 1, Self::Spacious => 2 }
    }
    pub fn from_tier(t: u8) -> Self {
        match t { 0 => Self::Compact, 2 => Self::Spacious, _ => Self::Standard }
    }
}

/// Top-level persistent state for the Files application.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    /// Last visited folder path (empty string = use home).
    #[serde(default)]
    pub last_folder: String,
    /// Active view mode at exit.
    #[serde(default)]
    pub view_mode: PersistedViewMode,
    /// Window size at exit.
    #[serde(default)]
    pub window: WindowState,
    /// Sidebar width the person dragged to (FX7); None = the token default.
    #[serde(default)]
    pub sidebar_w: Option<u32>,
    /// BL1661: "Show advanced" (expert tools revealed everywhere).
    #[serde(default)]
    pub show_advanced: bool,
    /// BL4884: the adjustable density (Compact, Standard, Spacious).
    #[serde(default)]
    pub density: PersistedDensity,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            last_folder: String::new(),
            view_mode: PersistedViewMode::default(),
            window: WindowState::default(),
            sidebar_w: None,
            show_advanced: false,
            density: PersistedDensity::default(),
        }
    }
}

/// Returns the config file path: `~/.config/sankasi/files/state.json`.
fn default_state_file() -> PathBuf {
    let config = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from)
        .filter(|p| p.is_absolute()).unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
        });
    config.join("sankasi").join("files").join("state.json")
}

/// Load persisted state from disk, returning defaults on any error.
pub fn load() -> AppState {
    load_from(&default_state_file())
}

/// Load persisted state from an explicit path (for testing).
pub fn load_from(path: &std::path::Path) -> AppState {
    match std::fs::read_to_string(path) {
        Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
        Err(_) => AppState::default(),
    }
}

/// Save state to disk, creating parent directories as needed.
/// Silently ignores errors (e.g. read-only filesystem in tests).
pub fn save(state: &AppState) {
    save_to(state, &default_state_file());
}

/// Save state to an explicit path (for testing).
pub fn save_to(state: &AppState, path: &std::path::Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each test gets its own temp dir so parallel tests never race on HOME.
    fn temp_state_file() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        (tmp, path)
    }

    #[test]
    fn bl448_private_xdg_config_isolates_real_app_state() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", tmp.path());
        let state = AppState { view_mode: PersistedViewMode::Grid, ..Default::default() };
        save(&state);
        assert!(tmp.path().join("sankasi/files/state.json").is_file());
        assert_eq!(load(), state);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn load_returns_defaults_when_no_file_exists() {
        let (_tmp, path) = temp_state_file();
        let state = load_from(&path);
        assert_eq!(state, AppState::default());
    }

    #[test]
    fn save_then_load_roundtrips_state() {
        let (_tmp, path) = temp_state_file();
        let original = AppState {
            density: crate::state::PersistedDensity::Standard,
            last_folder: "/home/user/Documents".into(),
            view_mode: PersistedViewMode::Grid,
            window: WindowState { width: 1400, height: 900 },
            sidebar_w: None,
            show_advanced: false,
        };
        save_to(&original, &path);
        let loaded = load_from(&path);
        assert_eq!(loaded, original);
    }

    #[test]
    fn load_handles_corrupt_json_gracefully() {
        let (_tmp, path) = temp_state_file();
        std::fs::write(&path, "{invalid json!!!").unwrap();
        let state = load_from(&path);
        assert_eq!(state, AppState::default(), "corrupt file should yield defaults");
    }

    #[test]
    fn load_handles_partial_fields_with_defaults() {
        let (_tmp, path) = temp_state_file();
        // Only view_mode present; other fields should get defaults.
        std::fs::write(&path, r#"{"view_mode":"grid"}"#).unwrap();
        let state = load_from(&path);
        assert_eq!(state.view_mode, PersistedViewMode::Grid);
        assert_eq!(state.last_folder, "");
        assert_eq!(state.window, WindowState::default());
    }

    #[test]
    fn last_folder_remembers_arbitrary_path() {
        let (_tmp, path) = temp_state_file();
        let state = AppState {
            last_folder: "/mnt/external/photos/2024".into(),
            ..AppState::default()
        };
        save_to(&state, &path);
        let loaded = load_from(&path);
        assert_eq!(loaded.last_folder, "/mnt/external/photos/2024");
    }

    #[test]
    fn window_state_survives_roundtrip() {
        let (_tmp, path) = temp_state_file();
        let state = AppState {
            window: WindowState { width: 800, height: 600 },
            ..AppState::default()
        };
        save_to(&state, &path);
        let loaded = load_from(&path);
        assert_eq!(loaded.window.width, 800);
        assert_eq!(loaded.window.height, 600);
    }
}