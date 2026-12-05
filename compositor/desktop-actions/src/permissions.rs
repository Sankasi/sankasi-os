//! Permission store for the Desktop Actions API.
//!
//! Permissions are persisted as JSON at `~/.config/sankasi/desktop-actions-permissions.json`.
//! Each grant is a (scope, target, actions) triple with a timestamp and source.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

use crate::Result;

/// Permission scope type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    App,
    Recipe,
    System,
    Search,
    Workspace,
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::App => write!(f, "app"),
            Scope::Recipe => write!(f, "recipe"),
            Scope::System => write!(f, "system"),
            Scope::Search => write!(f, "search"),
            Scope::Workspace => write!(f, "workspace"),
        }
    }
}

/// A single permission grant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Grant {
    pub scope: Scope,
    pub target: String,
    pub actions: Vec<String>,
    pub granted_at: String,
    pub source: String,
}

/// Root permissions document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionsDoc {
    pub version: u32,
    pub grants: Vec<Grant>,
}

/// In-memory permission store backed by a JSON file.
pub struct PermissionStore {
    path: std::path::PathBuf,
    doc: PermissionsDoc,
}

impl PermissionStore {
    /// Load from disk. Creates an empty store if the file does not exist.
    pub fn load(path: &Path) -> Result<Self> {
        let doc = if path.exists() {
            let data = std::fs::read_to_string(path)?;
            serde_json::from_str(&data)?
        } else {
            PermissionsDoc {
                version: 1,
                grants: Vec::new(),
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            doc,
        })
    }

    /// Check whether a (scope, target, action) triple is allowed.
    pub fn is_allowed(&self, scope: &Scope, target: &str, action: &str) -> bool {
        self.doc.grants.iter().any(|g| {
            g.scope == *scope && g.target == target && g.actions.contains(&action.to_string())
        })
    }

    /// Persist current grants to disk.
    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(&self.doc)?;
        std::fs::write(&self.path, json)?;
        Ok(())
    }

    /// Add a grant and persist.
    pub fn grant(&mut self, grant: Grant) -> Result<()> {
        self.doc.grants.push(grant);
        self.save()
    }

    /// Number of grants currently loaded.
    pub fn len(&self) -> usize {
        self.doc.grants.len()
    }

    pub fn is_empty(&self) -> bool {
        self.doc.grants.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn empty_store_denies_everything() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("perms.json");
        let store = PermissionStore::load(&path).unwrap();
        assert!(!store.is_allowed(&Scope::App, "org.kde.konsole", "launch"));
    }

    #[test]
    fn grant_persists_and_matches() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("perms.json");
        let mut store = PermissionStore::load(&path).unwrap();

        store
            .grant(Grant {
                scope: Scope::App,
                target: "org.kde.konsole".into(),
                actions: vec!["launch".into(), "close".into()],
                granted_at: "2026-10-31T10:00:00Z".into(),
                source: "user-consent-prompt".into(),
            })
            .unwrap();

        assert!(store.is_allowed(&Scope::App, "org.kde.konsole", "launch"));
        assert!(store.is_allowed(&Scope::App, "org.kde.konsole", "close"));
        assert!(!store.is_allowed(&Scope::App, "org.kde.konsole", "arrange"));
        assert!(!store.is_allowed(&Scope::App, "org.kde.kate", "launch"));

        // Reload from disk
        let store2 = PermissionStore::load(&path).unwrap();
        assert!(store2.is_allowed(&Scope::App, "org.kde.konsole", "launch"));
    }

    #[test]
    fn scope_matching_is_exact() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("perms.json");
        let mut store = PermissionStore::load(&path).unwrap();

        store
            .grant(Grant {
                scope: Scope::Recipe,
                target: "development".into(),
                actions: vec!["apply_layout".into()],
                granted_at: "2026-10-31T10:00:00Z".into(),
                source: "user-consent-prompt".into(),
            })
            .unwrap();

        assert!(store.is_allowed(&Scope::Recipe, "development", "apply_layout"));
        assert!(!store.is_allowed(&Scope::App, "development", "apply_layout"));
    }
}
