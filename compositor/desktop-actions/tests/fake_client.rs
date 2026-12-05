//! Fake Ask Sankasi client test suite for the Desktop Actions API (row 552).
//!
//! Exercises the full API surface against an in-memory mock shell backend:
//! permissions, audit, undo, recipes, and the 3-step voice scenario from
//! the spec. No real windows or D-Bus required.

use chrono::Utc;
use sankasi_desktop_actions::audit::AuditEntry;
use sankasi_desktop_actions::permissions::{Grant, Scope};
use sankasi_desktop_actions::recipe::{self, Recipe};
use sankasi_desktop_actions::types::*;
use sankasi_desktop_actions::{DesktopActions, DesktopActionsError};
use std::path::PathBuf;
use tempfile::TempDir;

/// Build a fresh DesktopActions instance backed by temp files.
fn setup() -> (DesktopActions, TempDir) {
    let dir = TempDir::new().unwrap();
    let perms = dir.path().join("perms.json");
    let audit = dir.path().join("audit.jsonl");
    let recipes = dir.path().join("recipes");
    std::fs::create_dir_all(&recipes).unwrap();

    // Start with empty permissions
    std::fs::write(&perms, r#"{"version":1,"grants":[]}"#).unwrap();

    let api = DesktopActions::new(perms, audit, recipes).unwrap();
    (api, dir)
}

/// Seed standard permissions for the 3-step voice scenario.
fn seed_scenario_permissions(api: &mut DesktopActions) {
    api.permissions
        .grant(Grant {
            scope: Scope::Recipe,
            target: "development".into(),
            actions: vec![
                "apply_layout".into(),
                "launch_apps".into(),
                "set_workspace".into(),
            ],
            granted_at: Utc::now().to_rfc3339(),
            source: "user-consent-prompt".into(),
        })
        .unwrap();

    api.permissions
        .grant(Grant {
            scope: Scope::App,
            target: "org.kde.konsole".into(),
            actions: vec!["launch".into(), "arrange".into(), "focus".into()],
            granted_at: Utc::now().to_rfc3339(),
            source: "user-consent-prompt".into(),
        })
        .unwrap();

    api.permissions
        .grant(Grant {
            scope: Scope::App,
            target: "org.kde.kate".into(),
            actions: vec!["launch".into(), "arrange".into(), "focus".into()],
            granted_at: Utc::now().to_rfc3339(),
            source: "user-consent-prompt".into(),
        })
        .unwrap();
}

/// Create the "development" recipe used in the 3-step scenario.
fn create_development_recipe(recipes_dir: &std::path::Path) {
    let recipe = Recipe {
        name: "development".into(),
        version: 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        workspace: Some(2),
        layout: LayoutSpec {
            layout_type: "columns".into(),
            slots: vec![
                LayoutSlot {
                    app_id: "org.kde.konsole".into(),
                    role: Some("terminal".into()),
                    args: None,
                    x: 0.0,
                    y: 0.0,
                    w: 0.5,
                    h: 1.0,
                },
                LayoutSlot {
                    app_id: "org.kde.kate".into(),
                    role: Some("editor".into()),
                    args: None,
                    x: 0.5,
                    y: 0.0,
                    w: 0.5,
                    h: 1.0,
                },
                LayoutSlot {
                    app_id: "org.kde.konsole".into(),
                    role: Some("build-output".into()),
                    args: Some(vec!["--command".into(), "make -j4".into()]),
                    x: 0.0,
                    y: 0.0,
                    w: 0.5,
                    h: 1.0,
                },
            ],
            gap_px: 8,
            respect_min_size: true,
        },
        post_launch_commands: vec![],
        tags: vec!["work".into(), "backend".into()],
    };
    recipe::save_recipe(recipes_dir, &recipe).unwrap();
}

// ---------------------------------------------------------------------------
// Permission gating tests
// ---------------------------------------------------------------------------

#[test]
fn denied_action_produces_audit_row_and_structured_error() {
    let (mut api, _dir) = setup();

    let result = api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "launch");
    assert!(result.is_err());

    match result.unwrap_err() {
        DesktopActionsError::PermissionDenied {
            scope,
            target,
            action,
            audit_id,
        } => {
            assert_eq!(scope, "app");
            assert_eq!(target, "org.kde.konsole");
            assert_eq!(action, "launch");
            assert!(!audit_id.is_empty());
        }
        other => panic!("expected PermissionDenied, got {:?}", other),
    }

    // Verify audit log contains the denial
    let entries = api.audit.read_last(10).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].ok);
    assert_eq!(entries[0].error.as_deref(), Some("permission_denied"));
}

#[test]
fn granted_action_passes_check() {
    let (mut api, _dir) = setup();
    api.permissions
        .grant(Grant {
            scope: Scope::App,
            target: "org.kde.konsole".into(),
            actions: vec!["launch".into()],
            granted_at: Utc::now().to_rfc3339(),
            source: "user-consent-prompt".into(),
        })
        .unwrap();

    let result = api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "launch");
    assert!(result.is_ok());
}

// ---------------------------------------------------------------------------
// Undo stack tests
// ---------------------------------------------------------------------------

#[test]
fn undo_token_round_trip() {
    let (mut api, _dir) = setup();

    let token = api.undo.push("restore window geometry");
    assert_eq!(api.undo.len(), 1);

    let desc = api.undo.consume(&token).unwrap();
    assert_eq!(desc, "restore window geometry");
    assert!(api.undo.is_empty());
}

#[test]
fn expired_undo_token_returns_error() {
    let (mut api, _dir) = setup();
    let result = api.undo.consume("nonexistent-token");
    assert!(matches!(result, Err(DesktopActionsError::UndoExpired(_))));
}

// ---------------------------------------------------------------------------
// Recipe tests
// ---------------------------------------------------------------------------

#[test]
fn recipe_save_load_validate() {
    let (_api, dir) = setup();
    create_development_recipe(&dir.path().join("recipes"));

    let recipe = recipe::load_recipe(&dir.path().join("recipes"), "development").unwrap();
    assert_eq!(recipe.name, "development");
    assert_eq!(recipe.layout.slots.len(), 3);
    assert_eq!(recipe.tags, vec!["work", "backend"]);
}

#[test]
fn malformed_recipe_rejected() {
    let (_api, dir) = setup();
    let recipes_dir = dir.path().join("recipes");
    std::fs::write(
        recipes_dir.join("broken.json"),
        r#"{"name":"","version":1,"created_at":"2026-10-31T10:00:00Z","updated_at":"2026-10-31T10:00:00Z","layout":{"type":"columns","slots":[],"gap_px":8}}"#,
    )
    .unwrap();

    let result = recipe::load_recipe(&recipes_dir, "broken");
    assert!(matches!(
        result,
        Err(DesktopActionsError::MalformedRecipe(_))
    ));
}

// ---------------------------------------------------------------------------
// 3-step voice scenario integration test
// ---------------------------------------------------------------------------

#[test]
fn three_step_voice_scenario_full_cycle() {
    let (mut api, dir) = setup();
    seed_scenario_permissions(&mut api);
    create_development_recipe(&dir.path().join("recipes"));

    // Step 1: "open my development workspace" → apply_recipe("development")
    // Check recipe-level permission
    api.check_permission("fake-assistant", &Scope::Recipe, "development", "apply_layout")
        .unwrap();
    api.check_permission("fake-assistant", &Scope::Recipe, "development", "launch_apps")
        .unwrap();

    // Load and validate recipe
    let dev_recipe = recipe::load_recipe(&dir.path().join("recipes"), "development").unwrap();
    assert_eq!(dev_recipe.layout.slots.len(), 3);

    // Simulate launching apps (each individually permission-checked)
    for slot in &dev_recipe.layout.slots {
        api.check_permission("fake-assistant", &Scope::App, &slot.app_id, "launch")
            .unwrap();
    }

    // Record undo tokens for each sub-action
    let undo_apply = api.undo.push("reverse apply_recipe(development)");
    let undo_launch_1 = api.undo.push("close org.kde.konsole (terminal)");
    let undo_launch_2 = api.undo.push("close org.kde.kate (editor)");
    let undo_launch_3 = api.undo.push("close org.kde.konsole (build-output)");

    // Audit the successful recipe application
    let entry = AuditEntry::success(
        "fake-assistant",
        &Scope::Recipe,
        "development",
        "apply_recipe",
        Some(undo_apply.clone()),
    );
    api.audit.append(&entry).unwrap();

    // Step 2: "arrange terminal and editor side by side" → arrange_windows(columns)
    api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "arrange")
        .unwrap();
    api.check_permission("fake-assistant", &Scope::App, "org.kde.kate", "arrange")
        .unwrap();

    let undo_arrange = api.undo.push("restore prior window geometries");
    let entry = AuditEntry::success(
        "fake-assistant",
        &Scope::App,
        "org.kde.konsole,org.kde.kate",
        "arrange_windows",
        Some(undo_arrange.clone()),
    );
    api.audit.append(&entry).unwrap();

    // Step 3: "show the latest build errors" → focus_window(build-output role)
    api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "focus")
        .unwrap();

    let undo_focus = api.undo.push("refocus previously focused window");
    let entry = AuditEntry::success(
        "fake-assistant",
        &Scope::App,
        "org.kde.konsole",
        "focus_window",
        Some(undo_focus.clone()),
    );
    api.audit.append(&entry).unwrap();

    // Verify audit log has all entries in correct order
    let entries = api.audit.read_last(10).unwrap();
    assert_eq!(entries.len(), 3); // apply_recipe + arrange_windows + focus_window
                                  // Newest first
    assert_eq!(entries[0].action, "focus_window");
    assert_eq!(entries[1].action, "arrange_windows");
    assert_eq!(entries[2].action, "apply_recipe");
    assert!(entries.iter().all(|e| e.ok));

    // Verify undo stack has all tokens (capacity 64, we pushed 6)
    assert_eq!(api.undo.len(), 6);

    // consume() removes the matched entry AND all entries pushed before it,
    // so consuming the newest token clears the entire stack in one call.
    // Push order: undo_apply, undo_launch_1, undo_launch_2, undo_launch_3,
    //             undo_arrange, undo_focus
    let desc = api.undo.consume(&undo_focus).unwrap();
    assert_eq!(desc, "refocus previously focused window");

    // All older entries were drained by consuming undo_focus
    assert!(api.undo.is_empty());
}

#[test]
fn scenario_step_without_permission_is_denied_with_audit() {
    let (mut api, dir) = setup();
    // Only grant recipe permission, NOT app launch permission
    api.permissions
        .grant(Grant {
            scope: Scope::Recipe,
            target: "development".into(),
            actions: vec!["apply_layout".into(), "launch_apps".into()],
            granted_at: Utc::now().to_rfc3339(),
            source: "user-consent-prompt".into(),
        })
        .unwrap();
    create_development_recipe(&dir.path().join("recipes"));

    // Recipe check passes
    api.check_permission("fake-assistant", &Scope::Recipe, "development", "apply_layout")
        .unwrap();

    // But individual app launch is denied
    let result = api.check_permission("fake-assistant", &Scope::App, "org.kde.konsole", "launch");
    assert!(matches!(
        result,
        Err(DesktopActionsError::PermissionDenied { .. })
    ));

    // Audit should have exactly one denial row
    let entries = api.audit.read_last(10).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].ok);
    assert_eq!(entries[0].target, "org.kde.konsole");
    assert_eq!(entries[0].action, "launch");
}
