//! First-slice object type definitions: Window, Workspace, App, Setting.
//!
//! These are stub adapters that define the schema (fields + actions) for each
//! type. Real implementations will be backed by compositor state, app registry,
//! and settings schema store respectively.

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::error::ObjectError;
use crate::events::ObjectEvent;
use crate::traits::{ActionSpec, FieldDef, Object, QueryFilter};

// ---------------------------------------------------------------------------
// Window
// ---------------------------------------------------------------------------

/// System object representing a compositor-managed window.
pub struct WindowObject;

static WINDOW_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "id",
        description: "Unique window identifier",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "app_id",
        description: "Application ID that owns this window",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "title",
        description: "Window title bar text",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "geometry",
        description: "Position and size as {x, y, w, h}",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "workspace",
        description: "Workspace index this window belongs to",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "focused",
        description: "Whether this window currently has input focus",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "minimized",
        description: "Whether this window is minimized",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
];

static WINDOW_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "focus",
        description: "Bring window to front and give it input focus",
        requires_confirmation: false,
        undoable: false,
    },
    ActionSpec {
        name: "close",
        description: "Request the window to close",
        requires_confirmation: false,
        undoable: true,
    },
    ActionSpec {
        name: "move_to_workspace",
        description: "Move window to a different workspace",
        requires_confirmation: false,
        undoable: true,
    },
];

#[async_trait]
impl Object for WindowObject {
    fn type_name(&self) -> &'static str {
        "Window"
    }
    fn fields(&self) -> &'static [FieldDef] {
        WINDOW_FIELDS
    }
    fn actions(&self) -> &'static [ActionSpec] {
        WINDOW_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        // Stub: real implementation reads compositor state
        Ok(json!({
            "id": id,
            "app_id": "stub",
            "title": format!("Window {}", id),
            "geometry": {"x": 0, "y": 0, "w": 800, "h": 600},
            "workspace": 0,
            "focused": false,
            "minimized": false,
        }))
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        _offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        // Stub: return empty list; real implementation queries compositor
        let _ = (filters, limit);
        Ok(Vec::new())
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !WINDOW_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "Window".into(),
                action: action_name.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "Window",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

// ---------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------

/// System object representing a virtual desktop / workspace.
pub struct WorkspaceObject;

static WORKSPACE_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "index",
        description: "Zero-based workspace index",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "name",
        description: "User-assigned workspace name",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "window_ids",
        description: "IDs of windows on this workspace",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "active",
        description: "Whether this is the currently visible workspace",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
];

static WORKSPACE_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "activate",
        description: "Switch to this workspace",
        requires_confirmation: false,
        undoable: false,
    },
    ActionSpec {
        name: "create",
        description: "Create a new workspace after this one",
        requires_confirmation: false,
        undoable: true,
    },
    ActionSpec {
        name: "delete",
        description: "Remove this workspace (moves windows to adjacent)",
        requires_confirmation: true,
        undoable: true,
    },
];

#[async_trait]
impl Object for WorkspaceObject {
    fn type_name(&self) -> &'static str {
        "Workspace"
    }
    fn fields(&self) -> &'static [FieldDef] {
        WORKSPACE_FIELDS
    }
    fn actions(&self) -> &'static [ActionSpec] {
        WORKSPACE_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        Ok(json!({
            "index": id.parse::<usize>().unwrap_or(0),
            "name": format!("Workspace {}", id),
            "window_ids": [],
            "active": false,
        }))
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        _offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let _ = (filters, limit);
        Ok(Vec::new())
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !WORKSPACE_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "Workspace".into(),
                action: action_name.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "Workspace",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

// ---------------------------------------------------------------------------
// App (installed)
// ---------------------------------------------------------------------------

/// System object representing an installed application.
pub struct AppObject;

static APP_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "id",
        description: "Application ID (desktop file basename)",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "name",
        description: "Display name",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "version",
        description: "Installed version string",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "desktop_file",
        description: "Path to .desktop file",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "install_path",
        description: "Installation root directory",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
];

static APP_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "launch",
        description: "Start the application",
        requires_confirmation: false,
        undoable: false,
    },
    ActionSpec {
        name: "uninstall",
        description: "Remove the application",
        requires_confirmation: true,
        undoable: true,
    },
];

#[async_trait]
impl Object for AppObject {
    fn type_name(&self) -> &'static str {
        "App"
    }
    fn fields(&self) -> &'static [FieldDef] {
        APP_FIELDS
    }
    fn actions(&self) -> &'static [ActionSpec] {
        APP_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        Ok(json!({
            "id": id,
            "name": format!("App {}", id),
            "version": "0.0.0",
            "desktop_file": format!("/usr/share/applications/{}.desktop", id),
            "install_path": format!("/usr/bin/{}", id),
        }))
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        _offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let _ = (filters, limit);
        Ok(Vec::new())
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !APP_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "App".into(),
                action: action_name.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "App",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

// ---------------------------------------------------------------------------
// Setting
// ---------------------------------------------------------------------------

/// System object representing a single settings schema key.
pub struct SettingObject;

static SETTING_FIELDS: &[FieldDef] = &[
    FieldDef {
        name: "key",
        description: "Schema key path (e.g. appearance.dark_mode)",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "value",
        description: "Current value (JSON-encoded)",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "schema_ref",
        description: "Reference to the schema definition",
        indexed: false,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "source",
        description: "Where the value comes from: default, user, policy",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
];

static SETTING_ACTIONS: &[ActionSpec] = &[
    ActionSpec {
        name: "set",
        description: "Update the setting value",
        requires_confirmation: false,
        undoable: true,
    },
    ActionSpec {
        name: "reset",
        description: "Reset to schema default",
        requires_confirmation: false,
        undoable: true,
    },
];

#[async_trait]
impl Object for SettingObject {
    fn type_name(&self) -> &'static str {
        "Setting"
    }
    fn fields(&self) -> &'static [FieldDef] {
        SETTING_FIELDS
    }
    fn actions(&self) -> &'static [ActionSpec] {
        SETTING_ACTIONS
    }

    async fn get(&self, id: &str) -> Result<Value, ObjectError> {
        Ok(json!({
            "key": id,
            "value": null,
            "schema_ref": format!("schema://{}", id),
            "source": "default",
        }))
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        _offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let _ = (filters, limit);
        Ok(Vec::new())
    }

    async fn action(
        &self,
        id: &str,
        action_name: &str,
        params: &Value,
    ) -> Result<ObjectEvent, ObjectError> {
        if !SETTING_ACTIONS.iter().any(|a| a.name == action_name) {
            return Err(ObjectError::ActionNotFound {
                type_name: "Setting".into(),
                action: action_name.into(),
            });
        }
        let _ = params;
        Ok(ObjectEvent::new(
            "Setting",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn window_get_returns_stub() {
        let obj = WindowObject;
        let val = obj.get("win-42").await.unwrap();
        assert_eq!(val["id"], "win-42");
        assert_eq!(val["focused"], false);
    }

    #[tokio::test]
    async fn window_unknown_action_errors() {
        let obj = WindowObject;
        let err = obj
            .action("win-1", "explode", &json!(null))
            .await
            .unwrap_err();
        assert!(matches!(err, ObjectError::ActionNotFound { .. }));
    }

    #[tokio::test]
    async fn workspace_schema_has_four_fields() {
        let obj = WorkspaceObject;
        assert_eq!(obj.fields().len(), 4);
        assert_eq!(obj.type_name(), "Workspace");
    }

    #[tokio::test]
    async fn setting_set_action_produces_event() {
        let obj = SettingObject;
        let evt = obj
            .action("appearance.dark_mode", "set", &json!(true))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "Setting");
        assert_eq!(evt.id, "appearance.dark_mode");
        assert!(evt.fields_changed.contains(&"set".to_string()));
    }
}
