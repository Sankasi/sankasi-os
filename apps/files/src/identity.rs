//! BL2267: Managed identity and roles (files-browser-ux.txt p.28).
//! A managed workspace shows the signed-in identity and role. Role decides
//! which actions are available: a viewer cannot delete or share; an editor
//! can. Disabled actions show a named reason.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::sync::{Mutex, OnceLock};

/// The role of the signed-in user in a managed workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Can browse and open files but cannot modify, delete or share.
    Viewer,
    /// Full access: create, modify, delete and share.
    Editor,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Viewer => "Viewer",
            Role::Editor => "Editor",
        }
    }
}

/// The signed-in identity in a managed workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub display_name: String,
    pub email: String,
    pub role: Role,
}

impl Identity {
    /// The identity line shown in the UI: "Name · Role".
    pub fn line(&self) -> String {
        format!("{} · {}", self.display_name, self.role.label())
    }
}

static CURRENT: OnceLock<Mutex<Option<Identity>>> = OnceLock::new();

fn store() -> &'static Mutex<Option<Identity>> {
    CURRENT.get_or_init(|| Mutex::new(None))
}

/// Install a fake identity provider for tests.
pub fn install(identity: Identity) {
    *store().lock().unwrap() = Some(identity);
}

/// Remove the installed identity (test cleanup).
pub fn remove() {
    *store().lock().unwrap() = None;
}

/// The current managed identity, if any.
pub fn current() -> Option<Identity> {
    store().lock().unwrap().clone()
}

/// Whether the current role allows deleting files (MoveToTrash / DeletePermanently).
pub fn can_delete() -> bool {
    current().map(|id| id.role == Role::Editor).unwrap_or(true)
}

/// Whether the current role allows sharing files.
pub fn can_share() -> bool {
    current().map(|id| id.role == Role::Editor).unwrap_or(true)
}

/// The reason Delete is disabled, or None when it is allowed.
pub fn delete_disabled_reason() -> Option<String> {
    if can_delete() {
        None
    } else {
        Some("Your role (Viewer) does not allow deleting files.".into())
    }
}

/// The reason Share is disabled, or None when it is allowed.
pub fn share_disabled_reason() -> Option<String> {
    if can_share() {
        None
    } else {
        Some("Your role (Viewer) does not allow sharing files.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL2267: a managed workspace shows the signed-in identity and role.
    #[test]
    fn bl2267_identity_line_shows_name_and_role() {
        install(Identity {
            display_name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            role: Role::Viewer,
        });
        let id = current().expect("BL2267: identity must be installed");
        assert_eq!(id.line(), "Ada Lovelace \u{00b7} Viewer");
        assert_eq!(id.role, Role::Viewer);
        assert_eq!(id.email, "ada@example.com");
    }

    /// BL2267: viewer role disables Delete and Share with named reasons;
    /// editor role enables both. Installs viewer first, asserts disabling,
    /// then overwrites with editor and asserts enabling. No cleanup needed
    /// since each install is self-contained and no remove() races.
    #[test]
    fn bl2267_viewer_cannot_delete_or_share_editor_can() {
        // Viewer: Delete and Share disabled with named reasons.
        install(Identity {
            display_name: "View User".into(),
            email: "view@example.com".into(),
            role: Role::Viewer,
        });
        assert!(!can_delete(), "BL2267: viewer must not be able to delete");
        assert!(!can_share(), "BL2267: viewer must not be able to share");
        let del_reason = delete_disabled_reason().expect("BL2267: viewer must have delete reason");
        assert!(
            del_reason.contains("Viewer") && del_reason.contains("deleting"),
            "BL2267: delete reason must name role and action: {}",
            del_reason
        );
        let share_reason = share_disabled_reason().expect("BL2267: viewer must have share reason");
        assert!(
            share_reason.contains("Viewer") && share_reason.contains("sharing"),
            "BL2267: share reason must name role and action: {}",
            share_reason
        );

        // Editor: Delete and Share enabled, no reasons.
        install(Identity {
            display_name: "Edit User".into(),
            email: "edit@example.com".into(),
            role: Role::Editor,
        });
        assert!(can_delete(), "BL2267: editor must be able to delete");
        assert!(can_share(), "BL2267: editor must be able to share");
        assert!(
            delete_disabled_reason().is_none(),
            "BL2267: editor must have no delete reason"
        );
        assert!(
            share_disabled_reason().is_none(),
            "BL2267: editor must have no share reason"
        );
    }

    /// BL2267: the gating functions produce correctly formatted reason
    /// strings when a Viewer identity is active. This test installs its
    /// own Viewer and asserts only on the reason format, avoiding any
    /// assertion about absence of identity that would race with parallel
    /// tests sharing the global CURRENT state.
    #[test]
    fn bl2267_gating_reason_format_is_correct_for_viewer() {
        install(Identity {
            display_name: "Format Test".into(),
            email: "fmt@example.com".into(),
            role: Role::Viewer,
        });
        let del = delete_disabled_reason().expect("viewer must have delete reason");
        assert!(del.contains("does not allow deleting"), "unexpected format: {}", del);
        let share = share_disabled_reason().expect("viewer must have share reason");
        assert!(share.contains("does not allow sharing"), "unexpected format: {}", share);
    }
}
