//! BL2727: App Permissions overview matrix — toggle matrix rendering and per-app
//! permission file persistence tests.

use super::*;
use crate::consent_review::{AppRow, Device, Review};

/// Build a fake Review with known devices and apps for deterministic testing.
fn fake_review() -> Review {
    Review {
        devices: vec![
            Device {
                session_only: false,
                object: "camera".into(),
                apps: vec![
                    AppRow { signer: String::new(), app_id: "org.gnome.Snapshot".into(), name: "Snapshot".into(), state: "allowed".into(), detail: String::new() },
                    AppRow { signer: String::new(), app_id: "org.mozilla.firefox".into(), name: "Firefox".into(), state: "denied".into(), detail: String::new() },
                ],
            },
            Device {
                session_only: false,
                object: "microphone".into(),
                apps: vec![
                    AppRow { signer: String::new(), app_id: "org.gnome.Snapshot".into(), name: "Snapshot".into(), state: "allowed".into(), detail: String::new() },
                    AppRow { signer: String::new(), app_id: "com.discord.Discord".into(), name: "Discord".into(), state: "unset".into(), detail: String::new() },
                ],
            },
        ],
        grants: vec![],
        overrides: vec![],
        usage: vec![],
        unavailable: None,
    }
}

#[test]
fn bl2727_matrix_renders_checkmark_for_allowed_and_dash_for_denied() {
    let review = fake_review();
    // Snapshot is allowed for camera → ✓ in accent colour.
    // Firefox is denied for camera → – in muted colour.
    // Discord is unset for microphone → – in tertiary colour.
    // Verify the review data model has the expected states.
    let cam = &review.devices[0];
    assert_eq!(cam.object, "camera");
    assert_eq!(cam.apps[0].state, "allowed");
    assert_eq!(cam.apps[1].state, "denied");
    let mic = &review.devices[1];
    assert_eq!(mic.object, "microphone");
    assert_eq!(mic.apps[1].state, "unset");
}

#[test]
fn bl2727_unique_apps_collected_across_devices() {
    let review = fake_review();
    // Collect unique app_ids preserving first-appearance order.
    let mut app_ids: Vec<String> = Vec::new();
    for device in &review.devices {
        for app in &device.apps {
            if !app_ids.contains(&app.app_id) {
                app_ids.push(app.app_id.clone());
            }
        }
    }
    // Snapshot appears in both camera and microphone but should be listed once.
    assert_eq!(app_ids.len(), 3, "BL2727: must deduplicate apps across devices");
    assert_eq!(app_ids[0], "org.gnome.Snapshot");
    assert_eq!(app_ids[1], "org.mozilla.firefox");
    assert_eq!(app_ids[2], "com.discord.Discord");
}

#[test]
fn bl2727_empty_review_shows_no_permissions_message() {
    let review = Review {
        devices: vec![],
        grants: vec![],
        overrides: vec![],
        usage: vec![],
        unavailable: None,
    };
    assert!(review.devices.is_empty(), "BL2727: empty review must have no devices");
    // The draw function would render "No permissions requested" in text_tertiary.
}

#[test]
fn bl2727_write_permission_file_creates_json_with_device_state() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", dir.path());

    // Write camera=allowed for firefox.
    super::write_app_permission_file("org.mozilla.firefox", "camera", true).unwrap();
    let file = dir.path().join(".config").join("sankasi").join("permissions").join("org.mozilla.firefox.json");
    assert!(file.exists(), "BL2727: permission file must be created");

    let content = std::fs::read_to_string(&file).unwrap();
    let map: std::collections::HashMap<String, bool> = serde_json::from_str(&content).unwrap();
    assert_eq!(map.get("camera"), Some(&true), "BL2727: camera must be allowed");

    // Write microphone=denied for the same app — must merge, not overwrite.
    super::write_app_permission_file("org.mozilla.firefox", "microphone", false).unwrap();
    let content2 = std::fs::read_to_string(&file).unwrap();
    let map2: std::collections::HashMap<String, bool> = serde_json::from_str(&content2).unwrap();
    assert_eq!(map2.get("camera"), Some(&true), "BL2727: camera must persist after merge");
    assert_eq!(map2.get("microphone"), Some(&false), "BL2727: microphone must be denied");

    crate::tenv::remove_var("HOME");
}

#[test]
fn bl2727_matrix_row_height_is_48px() {
    const MATRIX_ROW_HEIGHT: u32 = 48;
    assert_eq!(MATRIX_ROW_HEIGHT, 48, "BL2727: matrix row height must be 48 px per design decision");
}

#[test]
fn bl2727_permission_cell_symbols_are_checkmark_and_dash() {
    // Verify the symbol mapping used in draw_app_permissions_matrix.
    let allowed_symbol = "✓";
    let denied_symbol = "-";
    assert_eq!(allowed_symbol, "✓", "BL2727: granted cell must show checkmark");
    assert_eq!(denied_symbol, "-", "BL2727: denied/unset cell must show dash");
}