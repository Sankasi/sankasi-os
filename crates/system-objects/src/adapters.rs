//! Real adapters backed by serializable compositor/session state snapshots.
//!
//! These adapters implement the [`Object`] trait using in-memory state that
//! mirrors the compositor's `WindowState` and workspace structures. The
//! compositor publishes snapshots over a unix socket; this crate consumes them
//! without linking against the compositor binary directly.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::error::ObjectError;
use crate::events::ObjectEvent;
use crate::traits::{ActionSpec, FieldDef, Object, QueryFilter};

// ---------------------------------------------------------------------------
// Serializable state snapshot (mirrors compositor::state)
// ---------------------------------------------------------------------------

/// A serializable rectangle matching `compositor::state::Rect`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// A serializable window state matching `compositor::state::WindowState`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: String,
    pub title: String,
    pub geometry: Rect,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub workspace: usize,
    /// Application ID from the xdg-shell app_id or .desktop basename.
    pub app_id: String,
}

/// A serializable workspace state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub index: usize,
    pub name: String,
    pub active: bool,
    pub window_ids: Vec<String>,
}

/// Full compositor state snapshot published over the state socket.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompositorSnapshot {
    pub windows: Vec<WindowSnapshot>,
    pub workspaces: Vec<WorkspaceSnapshot>,
}

// ---------------------------------------------------------------------------
// Shared mutable state store
// ---------------------------------------------------------------------------

/// Thread-safe store for the latest compositor snapshot.
///
/// The compositor pushes updates via `update()`; object adapters read via
/// `snapshot()`. This decouples the adapter from the transport layer.
#[derive(Clone, Default)]
pub struct StateStore {
    inner: Arc<RwLock<CompositorSnapshot>>,
}

impl StateStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the current snapshot atomically.
    pub async fn update(&self, snap: CompositorSnapshot) {
        let mut guard = self.inner.write().await;
        *guard = snap;
    }

    /// Read a clone of the current snapshot.
    pub async fn snapshot(&self) -> CompositorSnapshot {
        let guard = self.inner.read().await;
        guard.clone()
    }
}

// ---------------------------------------------------------------------------
// Window adapter
// ---------------------------------------------------------------------------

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
    FieldDef {
        name: "maximized",
        description: "Whether this window is maximized",
        indexed: true,
        sensitive: false,
        write_only: false,
    },
    FieldDef {
        name: "fullscreen",
        description: "Whether this window is fullscreen",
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
    ActionSpec {
        name: "minimize",
        description: "Minimize the window",
        requires_confirmation: false,
        undoable: true,
    },
    ActionSpec {
        name: "maximize",
        description: "Toggle maximize state",
        requires_confirmation: false,
        undoable: true,
    },
];

/// Window object adapter backed by a [`StateStore`].
pub struct WindowAdapter {
    store: StateStore,
}

impl WindowAdapter {
    pub fn new(store: StateStore) -> Self {
        Self { store }
    }

    fn window_to_json(w: &WindowSnapshot) -> Value {
        json!({
            "id": w.id,
            "app_id": w.app_id,
            "title": w.title,
            "geometry": { "x": w.geometry.x, "y": w.geometry.y, "w": w.geometry.w, "h": w.geometry.h },
            "workspace": w.workspace,
            "focused": w.focused,
            "minimized": w.minimized,
            "maximized": w.maximized,
            "fullscreen": w.fullscreen,
        })
    }

    fn matches_filter(w: &WindowSnapshot, f: &QueryFilter) -> bool {
        match f.field.as_str() {
            "id" => f.value.as_str() == Some(&w.id),
            "app_id" => f.value.as_str() == Some(&w.app_id),
            "workspace" => f.value.as_u64().map(|v| v as usize) == Some(w.workspace),
            "focused" => f.value.as_bool() == Some(w.focused),
            "minimized" => f.value.as_bool() == Some(w.minimized),
            "maximized" => f.value.as_bool() == Some(w.maximized),
            "fullscreen" => f.value.as_bool() == Some(w.fullscreen),
            _ => true, // unknown filter fields are ignored (not indexed)
        }
    }
}

#[async_trait]
impl Object for WindowAdapter {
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
        let snap = self.store.snapshot().await;
        snap.windows
            .iter()
            .find(|w| w.id == id)
            .map(Self::window_to_json)
            .ok_or_else(|| ObjectError::NotFound {
                type_name: "Window".into(),
                id: id.into(),
            })
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let snap = self.store.snapshot().await;
        let results: Vec<Value> = snap
            .windows
            .iter()
            .filter(|w| filters.iter().all(|f| Self::matches_filter(w, f)))
            .skip(offset)
            .take(limit)
            .map(Self::window_to_json)
            .collect();
        Ok(results)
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
        // Verify the window exists before emitting an event.
        let snap = self.store.snapshot().await;
        if !snap.windows.iter().any(|w| w.id == id) {
            return Err(ObjectError::NotFound {
                type_name: "Window".into(),
                id: id.into(),
            });
        }
        let _ = params;
        // In M2 the adapter is read-only; real mutation goes through the
        // compositor's state socket (M3+). We emit the event so the audit
        // trail and MCP server contract are exercisable now.
        Ok(ObjectEvent::new(
            "Window",
            id,
            vec![action_name.into()],
            "system",
        ))
    }
}

// ---------------------------------------------------------------------------
// Workspace adapter
// ---------------------------------------------------------------------------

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

/// Workspace object adapter backed by a [`StateStore`].
pub struct WorkspaceAdapter {
    store: StateStore,
}

impl WorkspaceAdapter {
    pub fn new(store: StateStore) -> Self {
        Self { store }
    }

    fn workspace_to_json(ws: &WorkspaceSnapshot) -> Value {
        json!({
            "index": ws.index,
            "name": ws.name,
            "window_ids": ws.window_ids,
            "active": ws.active,
        })
    }
}

#[async_trait]
impl Object for WorkspaceAdapter {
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
        let idx: usize = id.parse().map_err(|_| ObjectError::NotFound {
            type_name: "Workspace".into(),
            id: id.into(),
        })?;
        let snap = self.store.snapshot().await;
        snap.workspaces
            .iter()
            .find(|ws| ws.index == idx)
            .map(Self::workspace_to_json)
            .ok_or_else(|| ObjectError::NotFound {
                type_name: "Workspace".into(),
                id: id.into(),
            })
    }

    async fn list(
        &self,
        filters: &[QueryFilter],
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Value>, ObjectError> {
        let snap = self.store.snapshot().await;
        let results: Vec<Value> = snap
            .workspaces
            .iter()
            .filter(|ws| {
                filters.iter().all(|f| match f.field.as_str() {
                    "index" => f.value.as_u64().map(|v| v as usize) == Some(ws.index),
                    "active" => f.value.as_bool() == Some(ws.active),
                    _ => true,
                })
            })
            .skip(offset)
            .take(limit)
            .map(Self::workspace_to_json)
            .collect();
        Ok(results)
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
        let idx: usize = id.parse().map_err(|_| ObjectError::NotFound {
            type_name: "Workspace".into(),
            id: id.into(),
        })?;
        let snap = self.store.snapshot().await;
        if !snap.workspaces.iter().any(|ws| ws.index == idx) {
            return Err(ObjectError::NotFound {
                type_name: "Workspace".into(),
                id: id.into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_snapshot() -> CompositorSnapshot {
        CompositorSnapshot {
            windows: vec![
                WindowSnapshot {
                    id: "win-1".into(),
                    title: "Terminal".into(),
                    geometry: Rect {
                        x: 0,
                        y: 0,
                        w: 800,
                        h: 600,
                    },
                    focused: true,
                    minimized: false,
                    maximized: false,
                    fullscreen: false,
                    workspace: 0,
                    app_id: "terminal".into(),
                },
                WindowSnapshot {
                    id: "win-2".into(),
                    title: "Browser".into(),
                    geometry: Rect {
                        x: 100,
                        y: 50,
                        w: 1200,
                        h: 900,
                    },
                    focused: false,
                    minimized: false,
                    maximized: true,
                    fullscreen: false,
                    workspace: 1,
                    app_id: "browser".into(),
                },
                WindowSnapshot {
                    id: "win-3".into(),
                    title: "Notes".into(),
                    geometry: Rect {
                        x: 200,
                        y: 100,
                        w: 600,
                        h: 400,
                    },
                    focused: false,
                    minimized: true,
                    maximized: false,
                    fullscreen: false,
                    workspace: 0,
                    app_id: "notes".into(),
                },
            ],
            workspaces: vec![
                WorkspaceSnapshot {
                    index: 0,
                    name: "Dev".into(),
                    active: true,
                    window_ids: vec!["win-1".into(), "win-3".into()],
                },
                WorkspaceSnapshot {
                    index: 1,
                    name: "Web".into(),
                    active: false,
                    window_ids: vec!["win-2".into()],
                },
            ],
        }
    }

    #[tokio::test]
    async fn window_get_returns_real_data() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let val = adapter.get("win-1").await.unwrap();
        assert_eq!(val["id"], "win-1");
        assert_eq!(val["title"], "Terminal");
        assert_eq!(val["focused"], true);
        assert_eq!(val["app_id"], "terminal");
        assert_eq!(val["geometry"]["w"], 800);
    }

    #[tokio::test]
    async fn window_get_missing_returns_not_found() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let err = adapter.get("win-999").await.unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn window_list_filters_by_workspace() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let filter = QueryFilter::eq("workspace", json!(0));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r["workspace"] == 0));
    }

    #[tokio::test]
    async fn window_list_filters_by_app_id() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let filter = QueryFilter::eq("app_id", json!("browser"));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["id"], "win-2");
    }

    #[tokio::test]
    async fn window_list_pagination() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let results = adapter.list(&[], 2, 0).await.unwrap();
        assert_eq!(results.len(), 2);

        let page2 = adapter.list(&[], 2, 2).await.unwrap();
        assert_eq!(page2.len(), 1);
    }

    #[tokio::test]
    async fn window_action_on_existing_emits_event() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let evt = adapter
            .action("win-1", "focus", &json!(null))
            .await
            .unwrap();
        assert_eq!(evt.object_type, "Window");
        assert_eq!(evt.id, "win-1");
        assert!(evt.fields_changed.contains(&"focus".to_string()));
    }

    #[tokio::test]
    async fn window_action_on_missing_errors() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let err = adapter
            .action("win-999", "close", &json!(null))
            .await
            .unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn window_unknown_action_errors() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let err = adapter
            .action("win-1", "explode", &json!(null))
            .await
            .unwrap_err();
        assert!(matches!(err, ObjectError::ActionNotFound { .. }));
    }

    #[tokio::test]
    async fn workspace_get_returns_real_data() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let val = adapter.get("0").await.unwrap();
        assert_eq!(val["name"], "Dev");
        assert_eq!(val["active"], true);
        assert_eq!(val["window_ids"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn workspace_list_all() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert_eq!(results.len(), 2);
    }

    #[tokio::test]
    async fn workspace_list_filter_active() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let filter = QueryFilter::eq("active", json!(true));
        let results = adapter.list(&[filter], 10, 0).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["name"], "Dev");
    }

    #[tokio::test]
    async fn state_store_update_is_atomic() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;

        let snap1 = store.snapshot().await;
        assert_eq!(snap1.windows.len(), 3);

        store
            .update(CompositorSnapshot {
                windows: vec![],
                workspaces: vec![],
            })
            .await;

        let snap2 = store.snapshot().await;
        assert_eq!(snap2.windows.len(), 0);
    }

    #[tokio::test]
    async fn window_schema_has_nine_fields() {
        let store = StateStore::new();
        let adapter = WindowAdapter::new(store);
        assert_eq!(adapter.fields().len(), 9);
        assert_eq!(adapter.type_name(), "Window");
    }

    #[tokio::test]
    async fn window_actions_include_five_operations() {
        let store = StateStore::new();
        let adapter = WindowAdapter::new(store);
        assert_eq!(adapter.actions().len(), 5);
        let names: Vec<&str> = adapter.actions().iter().map(|a| a.name).collect();
        assert!(names.contains(&"focus"));
        assert!(names.contains(&"close"));
        assert!(names.contains(&"move_to_workspace"));
        assert!(names.contains(&"minimize"));
        assert!(names.contains(&"maximize"));
    }

    // -----------------------------------------------------------------------
    // Additional coverage for snapshot types
    // -----------------------------------------------------------------------

    #[test]
    fn rect_clone_debug_serde() {
        let r = Rect { x: 10, y: 20, w: 800, h: 600 };
        let r2 = r.clone();
        assert_eq!(r.x, r2.x);
        assert_eq!(r.w, r2.w);
        let dbg = format!("{:?}", r);
        assert!(dbg.contains("Rect"));
        let json = serde_json::to_string(&r).unwrap();
        let back: Rect = serde_json::from_str(&json).unwrap();
        assert_eq!(back.x, 10);
        assert_eq!(back.h, 600);
    }

    #[test]
    fn window_snapshot_clone_debug_serde() {
        let w = WindowSnapshot {
            id: "w1".into(),
            title: "Test".into(),
            geometry: Rect { x: 0, y: 0, w: 100, h: 100 },
            focused: true,
            minimized: false,
            maximized: false,
            fullscreen: false,
            workspace: 0,
            app_id: "test".into(),
        };
        let w2 = w.clone();
        assert_eq!(w.id, w2.id);
        let dbg = format!("{:?}", w);
        assert!(dbg.contains("WindowSnapshot"));
        let json = serde_json::to_string(&w).unwrap();
        let back: WindowSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back.title, "Test");
    }

    #[test]
    fn workspace_snapshot_clone_debug_serde() {
        let ws = WorkspaceSnapshot {
            index: 2,
            name: "Work".into(),
            active: true,
            window_ids: vec!["w1".into(), "w2".into()],
        };
        let ws2 = ws.clone();
        assert_eq!(ws.index, ws2.index);
        let dbg = format!("{:?}", ws);
        assert!(dbg.contains("WorkspaceSnapshot"));
        let json = serde_json::to_string(&ws).unwrap();
        let back: WorkspaceSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back.window_ids.len(), 2);
    }

    #[test]
    fn compositor_snapshot_default_and_serde() {
        let snap = CompositorSnapshot::default();
        assert!(snap.windows.is_empty());
        assert!(snap.workspaces.is_empty());
        let json = serde_json::to_string(&snap).unwrap();
        let back: CompositorSnapshot = serde_json::from_str(&json).unwrap();
        assert!(back.windows.is_empty());
    }

    // -----------------------------------------------------------------------
    // Additional coverage for StateStore
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn state_store_default_is_empty() {
        let store: StateStore = Default::default();
        let snap = store.snapshot().await;
        assert!(snap.windows.is_empty());
        assert!(snap.workspaces.is_empty());
    }

    #[tokio::test]
    async fn state_store_clone_shares_state() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let cloned = store.clone();
        let snap = cloned.snapshot().await;
        assert_eq!(snap.windows.len(), 3);
    }

    // -----------------------------------------------------------------------
    // Additional coverage for Window adapter edge cases
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn window_list_with_multiple_filters_combined() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WindowAdapter::new(store);

        let filters = vec![
            QueryFilter::eq("workspace", json!(0)),
            QueryFilter::eq("focused", json!(false)),
        ];
        let results = adapter.list(&filters, 10, 0).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["id"], "win-3");
    }

    #[tokio::test]
    async fn window_list_empty_store_returns_empty() {
        let store = StateStore::new();
        let adapter = WindowAdapter::new(store);
        let results = adapter.list(&[], 10, 0).await.unwrap();
        assert!(results.is_empty());
    }

    // -----------------------------------------------------------------------
    // Additional coverage for Workspace adapter edge cases
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn workspace_get_non_numeric_id_errors() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let err = adapter.get("not-a-number").await.unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn workspace_action_on_missing_errors() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let err = adapter.action("99", "activate", &json!(null)).await.unwrap_err();
        assert!(err.is_not_found());
    }

    #[tokio::test]
    async fn workspace_unknown_action_errors() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let err = adapter.action("0", "explode", &json!(null)).await.unwrap_err();
        assert!(matches!(err, ObjectError::ActionNotFound { .. }));
    }

    #[tokio::test]
    async fn workspace_list_with_offset_beyond_length() {
        let store = StateStore::new();
        store.update(sample_snapshot()).await;
        let adapter = WorkspaceAdapter::new(store);

        let results = adapter.list(&[], 10, 100).await.unwrap();
        assert!(results.is_empty());
    }
}
