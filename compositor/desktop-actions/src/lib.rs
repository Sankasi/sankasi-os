//! sankasi-desktop-actions — Row 552
//!
//! Permissions-aware desktop automation API: windows, workspaces, layouts,
//! app launch, recipes, search and system toggles. Every action is audited,
//! reversible where possible, and gated by explicit consent.

pub mod audit;
pub mod change_history;
pub mod permissions;
pub mod recipe;
pub mod safe_transaction;
pub mod sheaf;
pub mod system_control;
pub mod types;
pub mod undo;

pub use audit::{AuditEntry, AuditLog};
pub use permissions::{Grant, PermissionStore, Scope};
pub use recipe::{Recipe, RecipeInfo};
pub use types::*;
pub use undo::{UndoStack, UndoToken};

use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DesktopActionsError {
    #[error("permission denied: {scope}:{target}:{action}")]
    PermissionDenied {
        scope: String,
        target: String,
        action: String,
        audit_id: String,
    },
    #[error("undo token expired or invalid: {0}")]
    UndoExpired(String),
    #[error("recipe not found: {0}")]
    RecipeNotFound(String),
    #[error("malformed recipe: {0}")]
    MalformedRecipe(String),
    #[error("audit write failed: {0}")]
    AuditWriteFailed(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, DesktopActionsError>;

/// Top-level API handle. Holds paths to permissions, audit log and recipes.
pub struct DesktopActions {
    pub permissions: PermissionStore,
    pub audit: AuditLog,
    pub undo: UndoStack,
    pub recipes_dir: PathBuf,
}

impl DesktopActions {
    pub fn new(
        permissions_path: PathBuf,
        audit_path: PathBuf,
        recipes_dir: PathBuf,
    ) -> Result<Self> {
        Ok(Self {
            permissions: PermissionStore::load(&permissions_path)?,
            audit: AuditLog::open(&audit_path)?,
            undo: UndoStack::new(64),
            recipes_dir,
        })
    }

    /// Check permission and write an audit row on denial.
    pub fn check_permission(
        &mut self,
        caller: &str,
        scope: &Scope,
        target: &str,
        action: &str,
    ) -> Result<()> {
        if self.permissions.is_allowed(scope, target, action) {
            return Ok(());
        }
        let entry = AuditEntry::denied(caller, scope, target, action);
        let audit_id = self.audit.append(&entry)?;
        Err(DesktopActionsError::PermissionDenied {
            scope: scope.to_string(),
            target: target.to_string(),
            action: action.to_string(),
            audit_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn permission_denied_writes_audit_row() {
        let dir = TempDir::new().unwrap();
        let perms = dir.path().join("perms.json");
        let audit = dir.path().join("audit.jsonl");
        let recipes = dir.path().join("recipes");
        std::fs::create_dir_all(&recipes).unwrap();

        // Empty permissions file → nothing allowed
        std::fs::write(&perms, r#"{"version":1,"grants":[]}"#).unwrap();

        let mut api = DesktopActions::new(perms, audit.clone(), recipes).unwrap();
        let result = api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "launch");
        assert!(result.is_err());

        let log = std::fs::read_to_string(&audit).unwrap();
        assert!(log.contains("permission_denied"));
        assert!(log.contains("org.kde.konsole"));
    }

    #[test]
    fn granted_permission_succeeds() {
        let dir = TempDir::new().unwrap();
        let perms = dir.path().join("perms.json");
        let audit = dir.path().join("audit.jsonl");
        let recipes = dir.path().join("recipes");
        std::fs::create_dir_all(&recipes).unwrap();

        let grants = r#"{
            "version": 1,
            "grants": [{
                "scope": "app",
                "target": "org.kde.konsole",
                "actions": ["launch"],
                "granted_at": "2026-10-31T10:00:00Z",
                "source": "user-consent-prompt"
            }]
        }"#;
        std::fs::write(&perms, grants).unwrap();

        let mut api = DesktopActions::new(perms, audit, recipes).unwrap();
        let result = api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "launch");
        assert!(result.is_ok());
    }
}
