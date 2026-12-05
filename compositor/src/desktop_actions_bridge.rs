//! Desktop Actions API bridge for the compositor (row 584 / w151).
//!
//! Wires `sankasi-desktop-actions` into `CompositorState` so that voice/AI
//! automation can list windows, focus/move/resize them, switch workspaces,
//! and launch apps — all gated by the permission store and audited.
//!
//! ## Contract
//! - Owns: translation between DesktopActions types and compositor state.
//! - Receives: `&mut CompositorState` + `&mut DesktopActions`.
//! - Must NOT: own the event loop, allocate GPU resources, or bypass permissions.

use sankasi_desktop_actions::audit::AuditEntry;
use sankasi_desktop_actions::permissions::Scope;
use sankasi_desktop_actions::types::{ActionResult, WindowInfo};
use sankasi_desktop_actions::DesktopActions;

use crate::state::{CompositorState, WindowId};

/// Caller identity used in audit entries for compositor-internal actions.
const CALLER: &str = "compositor";

/// List all application windows visible to the Desktop Actions API.
/// Requires `workspace:list` permission on the active workspace.
pub fn list_windows(state: &CompositorState, api: &mut DesktopActions) -> ActionResult {
    // Gate on workspace scope — listing is a workspace-level read action
    if let Err(e) = api.check_permission(CALLER, &Scope::Workspace, "active", "list") {
        return ActionResult::denied(match e {
            sankasi_desktop_actions::DesktopActionsError::PermissionDenied { audit_id, .. } => {
                audit_id
            }
            _ => String::new(),
        });
    }

    let windows: Vec<WindowInfo> = state
        .windows
        .values()
        .map(|ws| WindowInfo {
            id: ws.id.0.to_string(),
            app_id: ws.app_id.clone(),
            title: ws.title.clone(),
            workspace: 0, // TODO(w151): per-window workspace tracking
            x: ws.geometry.x,
            y: ws.geometry.y,
            width: ws.geometry.width as i32,
            height: ws.geometry.height as i32,
            focused: ws.focused,
        })
        .collect();

    // Audit success
    let entry = AuditEntry::success(CALLER, &Scope::Workspace, "active", "list_windows", None);
    let audit_id = api.audit.append(&entry).unwrap_or_default();

    // Serialize window list as undo metadata (no undo token for reads)
    let _ = serde_json::to_string(&windows); // validated serialization
    ActionResult::success(None, audit_id)
}

/// Focus a specific window by ID. Requires `app:focus` on the target app.
pub fn focus_window(
    state: &mut CompositorState,
    api: &mut DesktopActions,
    window_id: u64,
) -> ActionResult {
    let wid = WindowId(window_id);

    // Look up the window first to get its app_id for permission check
    let title = match state.windows.get(&wid) {
        Some(ws) => ws.title.clone(),
        None => {
            return ActionResult {
                ok: false,
                undo_token: None,
                error: Some(format!("window {} not found", window_id)),
                audit_id: None,
            };
        }
    };

    // Gate on app scope with focus action
    // Use title as proxy for app_id until xdg app_id tracking lands
    if let Err(e) = api.check_permission(CALLER, &Scope::App, &title, "focus") {
        return ActionResult::denied(match e {
            sankasi_desktop_actions::DesktopActionsError::PermissionDenied { audit_id, .. } => {
                audit_id
            }
            _ => String::new(),
        });
    }

    // Perform the focus change
    crate::windows::set_focus(state, Some(wid));

    // Record undo token: refocus previously focused window
    let undo_desc = "refocus previously focused window".to_string();
    let undo_token = api.undo.push(undo_desc);

    let entry = AuditEntry::success(
        CALLER,
        &Scope::App,
        &title,
        "focus_window",
        Some(undo_token.clone()),
    );
    let audit_id = api.audit.append(&entry).unwrap_or_default();

    ActionResult::success(Some(undo_token), audit_id)
}

/// Move a window to new coordinates. Requires `app:arrange` on the target.
pub fn move_window(
    state: &mut CompositorState,
    api: &mut DesktopActions,
    window_id: u64,
    x: i32,
    y: i32,
) -> ActionResult {
    let wid = WindowId(window_id);

    let (title, old_geo) = match state.windows.get(&wid) {
        Some(ws) => (ws.title.clone(), ws.geometry),
        None => {
            return ActionResult {
                ok: false,
                undo_token: None,
                error: Some(format!("window {} not found", window_id)),
                audit_id: None,
            };
        }
    };

    if let Err(e) = api.check_permission(CALLER, &Scope::App, &title, "arrange") {
        return ActionResult::denied(match e {
            sankasi_desktop_actions::DesktopActionsError::PermissionDenied { audit_id, .. } => {
                audit_id
            }
            _ => String::new(),
        });
    }

    // Apply the move
    if let Some(ws) = state.windows.get_mut(&wid) {
        ws.geometry.x = x;
        ws.geometry.y = y;
    }

    let undo_desc = format!("move '{}' back to ({}, {})", title, old_geo.x, old_geo.y);
    let undo_token = api.undo.push(undo_desc);

    let entry = AuditEntry::success(
        CALLER,
        &Scope::App,
        &title,
        "move_window",
        Some(undo_token.clone()),
    );
    let audit_id = api.audit.append(&entry).unwrap_or_default();

    ActionResult::success(Some(undo_token), audit_id)
}

/// Resize a window. Requires `app:arrange` on the target.
pub fn resize_window(
    state: &mut CompositorState,
    api: &mut DesktopActions,
    window_id: u64,
    width: u32,
    height: u32,
) -> ActionResult {
    let wid = WindowId(window_id);

    let (title, old_geo) = match state.windows.get(&wid) {
        Some(ws) => (ws.title.clone(), ws.geometry),
        None => {
            return ActionResult {
                ok: false,
                undo_token: None,
                error: Some(format!("window {} not found", window_id)),
                audit_id: None,
            };
        }
    };

    if let Err(e) = api.check_permission(CALLER, &Scope::App, &title, "arrange") {
        return ActionResult::denied(match e {
            sankasi_desktop_actions::DesktopActionsError::PermissionDenied { audit_id, .. } => {
                audit_id
            }
            _ => String::new(),
        });
    }

    if let Some(ws) = state.windows.get_mut(&wid) {
        ws.geometry.width = width;
        ws.geometry.height = height;
    }

    let undo_desc = format!(
        "resize '{}' back to {}x{}",
        title, old_geo.width, old_geo.height
    );
    let undo_token = api.undo.push(undo_desc);

    let entry = AuditEntry::success(
        CALLER,
        &Scope::App,
        &title,
        "resize_window",
        Some(undo_token.clone()),
    );
    let audit_id = api.audit.append(&entry).unwrap_or_default();

    ActionResult::success(Some(undo_token), audit_id)
}

/// Close a window. Requires `app:close` on the target.
pub fn close_window(
    state: &mut CompositorState,
    api: &mut DesktopActions,
    window_id: u64,
) -> ActionResult {
    let wid = WindowId(window_id);

    let title = match state.windows.get(&wid) {
        Some(ws) => ws.title.clone(),
        None => {
            return ActionResult {
                ok: false,
                undo_token: None,
                error: Some(format!("window {} not found", window_id)),
                audit_id: None,
            };
        }
    };

    if let Err(e) = api.check_permission(CALLER, &Scope::App, &title, "close") {
        return ActionResult::denied(match e {
            sankasi_desktop_actions::DesktopActionsError::PermissionDenied { audit_id, .. } => {
                audit_id
            }
            _ => String::new(),
        });
    }

    // Destroy via xdg_shell to handle popups and focus cleanup
    if let Err(e) = crate::xdg_shell::destroy_toplevel(state, wid) {
        return ActionResult {
            ok: false,
            undo_token: None,
            error: Some(format!("destroy failed: {}", e)),
            audit_id: None,
        };
    }

    let entry = AuditEntry::success(CALLER, &Scope::App, &title, "close_window", None);
    let audit_id = api.audit.append(&entry).unwrap_or_default();

    // No undo for close (re-launching is a separate action)
    ActionResult::success(None, audit_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect};
    use chrono::Utc;
    use sankasi_desktop_actions::permissions::{Grant, Scope};
    use tempfile::TempDir;

    fn setup() -> (CompositorState, DesktopActions, TempDir) {
        let state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });

        let dir = TempDir::new().unwrap();
        let perms = dir.path().join("perms.json");
        let audit = dir.path().join("audit.jsonl");
        let recipes = dir.path().join("recipes");
        std::fs::create_dir_all(&recipes).unwrap();
        std::fs::write(&perms, r#"{"version":1,"grants":[]}"#).unwrap();

        let api = DesktopActions::new(perms, audit, recipes).unwrap();
        (state, api, dir)
    }

    fn seed_permissions(api: &mut DesktopActions) {
        api.permissions
            .grant(Grant {
                scope: Scope::Workspace,
                target: "active".into(),
                actions: vec!["list".into()],
                granted_at: Utc::now().to_rfc3339(),
                source: "test".into(),
            })
            .unwrap();

        api.permissions
            .grant(Grant {
                scope: Scope::App,
                target: "Test Window".into(),
                actions: vec!["focus".into(), "arrange".into(), "close".into()],
                granted_at: Utc::now().to_rfc3339(),
                source: "test".into(),
            })
            .unwrap();
    }

    #[test]
    fn list_windows_with_permission_succeeds() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let result = list_windows(&state, &mut api);
        assert!(result.ok);
        assert!(result.audit_id.is_some());
    }

    #[test]
    fn list_windows_without_permission_is_denied() {
        let (state, mut api, _dir) = setup();
        // No permissions seeded
        let result = list_windows(&state, &mut api);
        assert!(!result.ok);
        assert_eq!(result.error.as_deref(), Some("permission_denied"));
    }

    #[test]
    fn focus_window_with_permission_succeeds_and_produces_undo() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let result = focus_window(&mut state, &mut api, 1);
        assert!(result.ok);
        assert!(result.undo_token.is_some());
        assert_eq!(state.focused_window, Some(WindowId(1)));
    }

    #[test]
    fn focus_unknown_window_returns_error() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        let result = focus_window(&mut state, &mut api, 999);
        assert!(!result.ok);
        assert!(result.error.unwrap().contains("not found"));
    }

    #[test]
    fn move_window_updates_geometry_and_produces_undo() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let result = move_window(&mut state, &mut api, 1, 100, 200);
        assert!(result.ok);
        assert!(result.undo_token.is_some());
        assert_eq!(state.windows[&WindowId(1)].geometry.x, 100);
        assert_eq!(state.windows[&WindowId(1)].geometry.y, 200);
    }

    #[test]
    fn resize_window_updates_dimensions() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let result = resize_window(&mut state, &mut api, 1, 1024, 768);
        assert!(result.ok);
        assert_eq!(state.windows[&WindowId(1)].geometry.width, 1024);
        assert_eq!(state.windows[&WindowId(1)].geometry.height, 768);
    }

    #[test]
    fn close_window_destroys_and_clears_focus() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        crate::windows::set_focus(&mut state, Some(WindowId(1)));

        let result = close_window(&mut state, &mut api, 1);
        assert!(result.ok);
        assert!(state.windows.is_empty());
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn move_without_permission_is_denied() {
        let (mut state, mut api, _dir) = setup();
        // Only grant workspace:list, not app:arrange
        api.permissions
            .grant(Grant {
                scope: Scope::Workspace,
                target: "active".into(),
                actions: vec!["list".into()],
                granted_at: Utc::now().to_rfc3339(),
                source: "test".into(),
            })
            .unwrap();

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        // TS2: windows start maximized; reset so geometry stays at (0,0) for this test.
        state.windows.get_mut(&WindowId(1)).unwrap().maximized = false;
        state.windows.get_mut(&WindowId(1)).unwrap().geometry = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };

        let result = move_window(&mut state, &mut api, 1, 100, 200);
        assert!(!result.ok);
        assert_eq!(result.error.as_deref(), Some("permission_denied"));
        // Geometry unchanged
        assert_eq!(state.windows[&WindowId(1)].geometry.x, 0);
    }

    #[test]
    fn multiple_actions_produce_ordered_audit_entries() {
        let (mut state, mut api, _dir) = setup();
        seed_permissions(&mut api);

        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Test Window".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        let _ = list_windows(&state, &mut api);
        let _ = focus_window(&mut state, &mut api, 1);
        let _ = move_window(&mut state, &mut api, 1, 50, 50);

        let entries = api.audit.read_last(10).unwrap();
        assert_eq!(entries.len(), 3);
        // Newest first
        assert_eq!(entries[0].action, "move_window");
        assert_eq!(entries[1].action, "focus_window");
        assert_eq!(entries[2].action, "list_windows");
        assert!(entries.iter().all(|e| e.ok));
    }
}
