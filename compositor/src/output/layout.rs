//! Output arrangement persistence and layout algorithms (row 868).
//!
//! Saves and restores output arrangements to
//! `~/.local/state/sankasi-shell/output-layout.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// A saved output arrangement with per-output scale and position.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedArrangement {
    pub name: String,
    pub outputs: HashMap<String, SavedOutputConfig>,
}

/// Per-output configuration within a saved arrangement.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedOutputConfig {
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    #[serde(default)]
    pub enabled: bool,
}

/// Persistent output layout state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OutputLayoutState {
    pub arrangements: Vec<SavedArrangement>,
    pub active: Option<String>,
}

impl OutputLayoutState {
    /// Path to the layout state file.
    pub fn state_path() -> PathBuf {
        let base = std::env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                dirs::state_dir()
                    .or_else(|| dirs::home_dir().map(|h| h.join(".local").join("state")))
                    .unwrap_or_else(|| PathBuf::from("/tmp"))
            });
        base.join("sankasi-shell").join("output-layout.json")
    }

    /// Load from disk, returning default if missing or invalid.
    pub fn load() -> Self {
        let path = Self::state_path();
        match std::fs::read_to_string(&path) {
            Ok(data) => crate::decode::json("output layout", &data).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Save to disk.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::state_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&path, data)
    }

    /// Find an arrangement by name.
    pub fn find(&self, name: &str) -> Option<&SavedArrangement> {
        self.arrangements.iter().find(|a| a.name == name)
    }

    /// Add or update an arrangement.
    pub fn upsert(&mut self, arrangement: SavedArrangement) {
        if let Some(existing) = self
            .arrangements
            .iter_mut()
            .find(|a| a.name == arrangement.name)
        {
            *existing = arrangement;
        } else {
            self.arrangements.push(arrangement);
        }
    }

    /// Remove an arrangement by name.
    pub fn remove(&mut self, name: &str) -> bool {
        let len_before = self.arrangements.len();
        self.arrangements.retain(|a| a.name != name);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
        self.arrangements.len() < len_before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_has_no_arrangements() {
        let state = OutputLayoutState::default();
        assert!(state.arrangements.is_empty());
        assert!(state.active.is_none());
    }

    #[test]
    fn upsert_adds_new_arrangement() {
        let mut state = OutputLayoutState::default();
        let arr = SavedArrangement {
            name: "dual".to_string(),
            outputs: HashMap::new(),
        };
        state.upsert(arr);
        assert_eq!(state.arrangements.len(), 1);
    }

    #[test]
    fn upsert_replaces_existing() {
        let mut state = OutputLayoutState::default();
        let arr1 = SavedArrangement {
            name: "dual".to_string(),
            outputs: HashMap::new(),
        };
        state.upsert(arr1);
        let mut outputs = HashMap::new();
        outputs.insert(
            "DP-1".to_string(),
            SavedOutputConfig {
                scale: 2.0,
                x: 0,
                y: 0,
                primary: true,
                enabled: true,
            ..Default::default()
        },
        );
        let arr2 = SavedArrangement {
            name: "dual".to_string(),
            outputs,
        };
        state.upsert(arr2);
        assert_eq!(state.arrangements.len(), 1);
        assert_eq!(state.arrangements[0].outputs.len(), 1);
    }

    #[test]
    fn remove_clears_active_if_matching() {
        let mut state = OutputLayoutState::default();
        state.arrangements.push(SavedArrangement {
            name: "test".to_string(),
            outputs: HashMap::new(),
        });
        state.active = Some("test".to_string());
        assert!(state.remove("test"));
        assert!(state.active.is_none());
    }

    #[test]
    fn serde_roundtrip() {
        let mut outputs = HashMap::new();
        outputs.insert(
            "HDMI-1".to_string(),
            SavedOutputConfig {
                scale: 1.5,
                x: 1920,
                y: 0,
                primary: false,
                enabled: true,
            ..Default::default()
        },
        );
        let state = OutputLayoutState {
            arrangements: vec![SavedArrangement {
                name: "work".to_string(),
                outputs,
            }],
            active: Some("work".to_string()),
        };
        let json = serde_json::to_string(&state).unwrap();
        let restored: OutputLayoutState = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.arrangements.len(), 1);
        assert_eq!(restored.active.as_deref(), Some("work"));
    }
}
