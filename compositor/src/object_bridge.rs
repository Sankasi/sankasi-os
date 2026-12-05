//! System Object Model bridge (row 690): publishes compositor state snapshots
//! to the `sankasi-system-objects` crate's `StateStore`.
//!
//! This module closes the audit gap: the system-objects crate had adapters and
//! tests but was not wired into the running compositor. The bridge converts
//! live `CompositorState` into serializable `CompositorSnapshot` and pushes it
//! to the `StateStore` that the Window and Workspace object adapters read from.
//!
//! ## When to call
//! - After any state change that affects windows or workspaces (focus, move,
//!   resize, create, destroy, workspace switch).
//! - NOT every frame — only on state transitions. The main loop calls
//!   `publish_if_changed` which skips if nothing changed since last publish.

use sankasi_system_objects::adapters::{
    CompositorSnapshot, Rect as SnapRect, StateStore, WindowSnapshot, WorkspaceSnapshot,
};

use crate::state::CompositorState;

/// Bridge between compositor state and system-objects StateStore.
///
/// Holds a clone of the `StateStore` (which is `Arc<RwLock<…>>` internally)
/// and tracks whether the snapshot has changed since the last publish.
#[derive(Clone)]
pub struct ObjectBridge {
    store: StateStore,
    /// Hash of the last published snapshot to detect no-op updates.
    last_snapshot_hash: u64,
}

impl ObjectBridge {
    /// Create a new bridge connected to the given StateStore.
    pub fn new(store: StateStore) -> Self {
        Self {
            store,
            last_snapshot_hash: 0,
        }
    }

    /// Build a `CompositorSnapshot` from the current compositor state.
    pub fn build_snapshot(state: &CompositorState) -> CompositorSnapshot {
        let mut windows: Vec<WindowSnapshot> = state
            .windows
            .values()
            .map(|ws| {
                // Derive app_id from title when xdg-shell app_id is not tracked.
                // In production this would come from the xdg_toplevel app_id field.
                let app_id = derive_app_id(&ws.title);
                let workspace = state.pane.window_workspace(ws.id.0);

                WindowSnapshot {
                    id: format!("win-{}", ws.id.0),
                    title: ws.title.clone(),
                    geometry: SnapRect {
                        x: ws.geometry.x,
                        y: ws.geometry.y,
                        w: ws.geometry.width,
                        h: ws.geometry.height,
                    },
                    focused: state.focused_window == Some(ws.id),
                    minimized: ws.minimized,
                    maximized: ws.maximized,
                    fullscreen: ws.fullscreen,
                    workspace,
                    app_id,
                }
            })
            .collect();

        // Sort by window ID for deterministic output
        windows.sort_by_key(|w| w.id.clone());

        let workspaces: Vec<WorkspaceSnapshot> = state
            .pane
            .workspaces()
            .iter()
            .enumerate()
            .map(|(idx, &ws_id)| {
                let window_ids: Vec<String> = state
                    .windows
                    .keys()
                    .filter(|wid| state.pane.window_workspace(wid.0) == idx)
                    .map(|wid| format!("win-{}", wid.0))
                    .collect();

                WorkspaceSnapshot {
                    index: idx,
                    name: format!("Workspace {}", ws_id + 1),
                    active: idx == state.pane.active_workspace(),
                    window_ids,
                }
            })
            .collect();

        CompositorSnapshot {
            windows,
            workspaces,
        }
    }

    /// Publish the current compositor state to the StateStore if it has changed.
    ///
    /// Returns true if a new snapshot was published, false if unchanged.
    pub async fn publish_if_changed(&mut self, state: &CompositorState) -> bool {
        let snapshot = Self::build_snapshot(state);
        let hash = snapshot_hash(&snapshot);

        if hash == self.last_snapshot_hash {
            return false;
        }

        self.store.update(snapshot).await;
        self.last_snapshot_hash = hash;
        tracing::debug!(
            "object_bridge: published snapshot ({} windows, {} workspaces)",
            self.store.snapshot().await.windows.len(),
            self.store.snapshot().await.workspaces.len()
        );
        true
    }

    /// Force-publish regardless of change detection. Used on startup.
    pub async fn publish(&mut self, state: &CompositorState) {
        let snapshot = Self::build_snapshot(state);
        self.last_snapshot_hash = snapshot_hash(&snapshot);
        self.store.update(snapshot).await;
        tracing::info!(
            "object_bridge: initial snapshot published ({} windows, {} workspaces)",
            self.store.snapshot().await.windows.len(),
            self.store.snapshot().await.workspaces.len()
        );
    }

    /// Get a reference to the underlying StateStore (for passing to adapters).
    pub fn store(&self) -> &StateStore {
        &self.store
    }
}

/// Derive an app_id from a window title. Falls back to "unknown".
fn derive_app_id(title: &str) -> String {
    let lower = title.to_lowercase();
    // Simple heuristic: check for common app names in the title
    if lower.contains("terminal") || lower.contains("console") {
        "terminal".into()
    } else if lower.contains("browser") || lower.contains("firefox") || lower.contains("chrome") {
        "browser".into()
    } else if lower.contains("editor") || lower.contains("code") || lower.contains("vscode") {
        "editor".into()
    } else if lower.contains("file") || lower.contains("nautilus") || lower.contains("dolphin") {
        "files".into()
    } else if lower.contains("setting") || lower.contains("control") {
        "settings".into()
    } else if lower.contains("calculator") || lower.contains("calc") {
        "calculator".into()
    } else if lower.contains("mail") || lower.contains("thunderbird") {
        "mail".into()
    } else if !title.is_empty() {
        // Use first word as app_id fallback
        title
            .split_whitespace()
            .next()
            .unwrap_or("unknown")
            .to_lowercase()
    } else {
        "unknown".into()
    }
}

/// Simple hash of a snapshot for change detection. Not cryptographic — just
/// enough to detect state transitions without deep equality comparison.
fn snapshot_hash(snap: &CompositorSnapshot) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    snap.windows.len().hash(&mut hasher);
    snap.workspaces.len().hash(&mut hasher);
    for w in &snap.windows {
        w.id.hash(&mut hasher);
        w.title.hash(&mut hasher);
        w.geometry.x.hash(&mut hasher);
        w.geometry.y.hash(&mut hasher);
        w.geometry.w.hash(&mut hasher);
        w.geometry.h.hash(&mut hasher);
        w.focused.hash(&mut hasher);
        w.minimized.hash(&mut hasher);
        w.maximized.hash(&mut hasher);
        w.fullscreen.hash(&mut hasher);
        w.workspace.hash(&mut hasher);
    }
    for ws in &snap.workspaces {
        ws.index.hash(&mut hasher);
        ws.active.hash(&mut hasher);
        ws.window_ids.len().hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn test_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    #[test]
    fn build_snapshot_empty_state() {
        let state = test_state();
        let snap = ObjectBridge::build_snapshot(&state);
        assert!(snap.windows.is_empty());
        assert_eq!(snap.workspaces.len(), 4); // BL132: four default workspaces
        assert!(snap.workspaces[0].active);
    }

    #[test]
    fn build_snapshot_with_windows() {
        let mut state = test_state();
        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Terminal".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        crate::windows::add_window(
            &mut state,
            WindowId(2),
            "Browser Window".into(),
            Rect {
                x: 100,
                y: 100,
                width: 1024,
                height: 768,
            },
            String::new(),
        );
        crate::windows::set_focus(&mut state, Some(WindowId(1)));

        let snap = ObjectBridge::build_snapshot(&state);
        assert_eq!(snap.windows.len(), 2);

        let win1 = snap.windows.iter().find(|w| w.id == "win-1").unwrap();
        assert_eq!(win1.title, "Terminal");
        assert!(win1.focused);
        assert_eq!(win1.app_id, "terminal");
        assert_eq!(win1.geometry.w, 800);

        let win2 = snap.windows.iter().find(|w| w.id == "win-2").unwrap();
        assert!(!win2.focused);
        assert_eq!(win2.app_id, "browser");
    }

    #[test]
    fn build_snapshot_workspace_assignment() {
        let mut state = test_state();
        // BL132: a session starts with four workspaces, so the one added here is the fifth
        let before = state.pane.workspaces().len();
        assert_eq!(before, 4, "BL132: four workspaces by default");
        state.pane.add_workspace().unwrap();

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Win A".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        crate::windows::add_window(
            &mut state,
            WindowId(2),
            "Win B".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        // Assign window 2 to workspace 1
        state.pane.set_window_workspace(2, Some(1));

        let snap = ObjectBridge::build_snapshot(&state);
        assert_eq!(snap.workspaces.len(), before + 1);

        let ws0 = &snap.workspaces[0];
        assert!(ws0.active);
        assert_eq!(ws0.window_ids.len(), 1);
        assert!(ws0.window_ids.contains(&"win-1".to_string()));

        let ws1 = &snap.workspaces[1];
        assert!(!ws1.active);
        assert_eq!(ws1.window_ids.len(), 1);
        assert!(ws1.window_ids.contains(&"win-2".to_string()));
    }

    #[tokio::test]
    async fn publish_detects_changes() {
        let store = StateStore::new();
        let mut bridge = ObjectBridge::new(store);
        let mut state = test_state();

        // Initial publish always succeeds
        let published = bridge.publish_if_changed(&state).await;
        assert!(published);

        // No change → skip
        let published = bridge.publish_if_changed(&state).await;
        assert!(!published);

        // Add a window → change detected
        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "New Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        let published = bridge.publish_if_changed(&state).await;
        assert!(published);

        // Same state again → skip
        let published = bridge.publish_if_changed(&state).await;
        assert!(!published);
    }

    #[test]
    fn derive_app_id_heuristics() {
        assert_eq!(derive_app_id("Terminal"), "terminal");
        assert_eq!(derive_app_id("Firefox Browser"), "browser");
        assert_eq!(derive_app_id("VS Code Editor"), "editor");
        assert_eq!(derive_app_id("File Manager"), "files");
        assert_eq!(derive_app_id("Settings"), "settings");
        assert_eq!(derive_app_id("Calculator"), "calculator");
        assert_eq!(derive_app_id(""), "unknown");
        assert_eq!(derive_app_id("Custom App Title"), "custom");
    }
}
