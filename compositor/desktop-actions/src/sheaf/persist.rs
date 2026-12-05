//! Sheaf persistence (desktop-sheaf.md section 9).
//!
//! Per desktop and non-roaming: which folders are gathered, the content presentation and
//! the sort key. The tile position stays in the desktop's navigation state and is not
//! written here. The unfurled state is never persisted: every sheaf is gathered at login.

use super::desktop::{SheafDesktop, SheafId};
use super::present::Presentation;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Value class, mirroring the settings host's roam classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamClass {
    Preference,
    MachineFact,
    Secret,
}

/// The four values section 9 lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistedValue {
    GatheredSet,
    Presentation,
    SortKey,
    TilePosition,
}

impl PersistedValue {
    pub const ALL: [PersistedValue; 4] = [
        PersistedValue::GatheredSet,
        PersistedValue::Presentation,
        PersistedValue::SortKey,
        PersistedValue::TilePosition,
    ];

    /// "Would this value be wrong on another machine?" Yes for all four: machine facts.
    pub fn roam_class(self) -> RoamClass {
        RoamClass::MachineFact
    }

    /// Every value is per desktop.
    pub fn per_desktop(self) -> bool {
        true
    }

    /// Whether the value lives in the file browser's per-context view config (the first
    /// three) or in the desktop's navigation state (tile position).
    pub fn in_view_config(self) -> bool {
        !matches!(self, PersistedValue::TilePosition)
    }
}

/// The sheaf entry of a desktop's per-context view config.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheafConfig {
    /// Folders on this desktop that are gathered (are sheaves), in tile order.
    #[serde(default)]
    pub gathered: Vec<String>,
    #[serde(default)]
    pub presentation: Presentation,
    /// The desktop's sort key, as the file browser names it ("name", "date", ...).
    #[serde(default = "default_sort")]
    pub sort_key: String,
}

fn default_sort() -> String {
    "name".to_string()
}

impl SheafConfig {
    /// Capture what is persisted from a live desktop. `folders` names each sheaf; its
    /// state (Unfurled or not) is deliberately dropped.
    pub fn capture(
        desktop: &SheafDesktop,
        folders: &[(SheafId, String)],
        presentation: Presentation,
        sort_key: &str,
    ) -> SheafConfig {
        let gathered = folders
            .iter()
            .filter(|(id, _)| desktop.state(*id).is_some())
            .map(|(_, f)| f.clone())
            .collect();
        SheafConfig { gathered, presentation, sort_key: sort_key.to_string() }
    }

    /// Rebuild a desktop at login: every sheaf is Gathered. Ids follow `gathered` order.
    pub fn restore(&self) -> (SheafDesktop, Vec<(SheafId, String)>) {
        let mut d = SheafDesktop::new();
        let mut folders = Vec::new();
        for (i, f) in self.gathered.iter().enumerate() {
            let id = i as SheafId;
            d.add(id);
            folders.push((id, f.clone()));
        }
        (d, folders)
    }

    /// File for one desktop's config under `dir`.
    pub fn path_for(dir: &Path, desktop_id: &str) -> PathBuf {
        let safe: String = desktop_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        dir.join(format!("sheaf-{safe}.json"))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, path)
    }

    /// A missing or unreadable file gives the defaults (arc, name, nothing gathered).
    pub fn load(path: &Path) -> SheafConfig {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::{SheafState, UNFURL_MS};
    use super::*;

    #[test]
    fn save_restart_restores_all_three_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = SheafConfig::path_for(dir.path(), "desktop:1");
        let mut d = SheafDesktop::new();
        d.add(7);
        d.add(9);
        let folders = vec![(7, "/home/me/Downloads".to_string()), (9, "/home/me/Projects".to_string())];
        let cfg = SheafConfig::capture(&d, &folders, Presentation::Adaptive, "date");
        cfg.save(&path).unwrap();
        drop(cfg);
        drop(d);

        // "Restart": a fresh model reads the file.
        let loaded = SheafConfig::load(&path);
        assert_eq!(loaded.gathered, vec!["/home/me/Downloads", "/home/me/Projects"]);
        assert_eq!(loaded.presentation, Presentation::Adaptive);
        assert_eq!(loaded.sort_key, "date");
        let (d2, f2) = loaded.restore();
        assert_eq!(f2.len(), 2);
        for (id, _) in &f2 {
            assert_eq!(d2.state(*id), Some(SheafState::Gathered));
        }
    }

    #[test]
    fn sheaf_saved_unfurled_loads_gathered() {
        let dir = tempfile::tempdir().unwrap();
        let path = SheafConfig::path_for(dir.path(), "d");
        let mut d = SheafDesktop::new();
        d.add(1);
        d.toggle(1);
        d.tick(UNFURL_MS);
        assert_eq!(d.state(1), Some(SheafState::Unfurled));
        SheafConfig::capture(&d, &[(1, "/a".into())], Presentation::Arc, "name").save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Unfurl"), "state must not be persisted: {text}");

        let (d2, f2) = SheafConfig::load(&path).restore();
        assert_eq!(d2.state(f2[0].0), Some(SheafState::Gathered));

        // A hand-edited file that claims Unfurled still loads Gathered.
        std::fs::write(&path, r#"{"gathered":["/a"],"state":"Unfurled","presentation":"Grid","sort_key":"size"}"#).unwrap();
        let loaded = SheafConfig::load(&path);
        assert_eq!(loaded.presentation, Presentation::Grid);
        let (d3, f3) = loaded.restore();
        assert_eq!(d3.state(f3[0].0), Some(SheafState::Gathered));
        assert_eq!(d3.unfurled_at_rest(), 0);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let c = SheafConfig::load(&SheafConfig::path_for(dir.path(), "none"));
        assert_eq!(c, SheafConfig::default());
        assert_eq!(c.presentation, Presentation::Arc);
    }

    #[test]
    fn all_four_values_are_machine_facts_that_do_not_roam() {
        assert_eq!(PersistedValue::ALL.len(), 4);
        for v in PersistedValue::ALL {
            assert_eq!(v.roam_class(), RoamClass::MachineFact, "{v:?}");
            assert!(v.per_desktop());
        }
        // Three join the per-context view config; the tile position stays navigation state.
        assert_eq!(PersistedValue::ALL.iter().filter(|v| v.in_view_config()).count(), 3);
    }
}
