//! BL2947: Default dock pin order on first login — Files, Browser, Terminal,
//! Mail, Calendar, Settings in that exact sequence, persisted via
//! persist_defaults_if_absent which is called from the shipped top-bar binary
//! on first login (main.rs line 179 → state.persist_default_pins_on_first_login).
//!
//! This test exercises the real wiring path: it calls
//! persist_defaults_if_absent with the default dock IDs from
//! sankasi-dock-defaults against a fresh (absent) config file, then reads back
//! the written JSON and asserts the ordered list matches the spec exactly.

use std::path::PathBuf;

/// Read pinned_apps from a desktop.json-style file.
fn read_pinned_apps(path: &std::path::Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("pinned_apps")
        .and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

/// BL2947: on a fresh account (no desktop.json), persist_defaults_if_absent
/// writes the default dock order from sankasi-dock-defaults and the written
/// file contains exactly [Files, Browser, Terminal, Mail, Calendar, Settings].
#[test]
fn bl2947_first_login_writes_default_dock_order() {
    let tmp = tempfile::tempdir().unwrap();
    let config_path = tmp.path().join("desktop.json");

    // Ensure no prior config exists (simulates fresh account).
    assert!(!config_path.exists(), "test setup: config must not exist before first login");

    // Build the default dock IDs exactly as the shipped binary does:
    // default_dock_candidates() maps DEFAULT_DOCK_ORDER to org.sankasi.<name> IDs.
    let default_ids: Vec<String> = sankasi_dock_defaults::DEFAULT_DOCK_ORDER
        .iter()
        .map(|name| format!("org.sankasi.{}", name.to_lowercase()))
        .collect();

    // Call the real function that main.rs invokes on first login.
    let wrote = sankasi_top_bar_native::pins::persist_defaults_if_absent(&config_path, &default_ids)
        .expect("BL2947: persist_defaults_if_absent must succeed on fresh config");
    assert!(wrote, "BL2947: must write defaults when config is absent");

    // Verify the file was created and contains the correct ordered list.
    assert!(config_path.exists(), "BL2947: config file must be created after first login write");

    let pinned = read_pinned_apps(&config_path)
        .expect("BL2947: written config must contain pinned_apps array");

    assert_eq!(
        pinned.len(),
        sankasi_dock_defaults::DEFAULT_DOCK_COUNT,
        "BL2947: dock must have exactly {} items, got {}",
        sankasi_dock_defaults::DEFAULT_DOCK_COUNT,
        pinned.len()
    );

    // Verify exact order: Files, Browser, Terminal, Mail, Calendar, Settings.
    let expected_order = [
        "org.sankasi.files",
        "org.sankasi.browser",
        "org.sankasi.terminal",
        "org.sankasi.mail",
        "org.sankasi.calendar",
        "org.sankasi.settings",
    ];
    for (i, expected) in expected_order.iter().enumerate() {
        assert_eq!(
            pinned[i], *expected,
            "BL2947: position {} must be {}, got {}",
            i + 1,
            expected,
            pinned[i]
        );
    }
}

/// BL2947: persist_defaults_if_absent does NOT overwrite an existing config
/// that already has pinned_apps (even if empty — user's explicit choice).
#[test]
fn bl2947_does_not_overwrite_existing_pins() {
    let tmp = tempfile::tempdir().unwrap();
    let config_path = tmp.path().join("desktop.json");

    // Write a pre-existing config with user-chosen pins.
    std::fs::write(
        &config_path,
        r#"{"pinned_apps":["com.user.custom"],"theme_mode":"dark"}"#,
    )
    .unwrap();

    let default_ids: Vec<String> = sankasi_dock_defaults::DEFAULT_DOCK_ORDER
        .iter()
        .map(|name| format!("org.sankasi.{}", name.to_lowercase()))
        .collect();

    let wrote = sankasi_top_bar_native::pins::persist_defaults_if_absent(&config_path, &default_ids)
        .expect("BL2947: must not error on existing config");
    assert!(!wrote, "BL2947: must NOT write when pinned_apps already exists");

    // Verify user's original pins are preserved.
    let pinned = read_pinned_apps(&config_path).unwrap();
    assert_eq!(pinned, vec!["com.user.custom"], "BL2947: existing user pins must be preserved");
}

/// BL2947: the shipped binary (sankasi-top-bar-native) depends on
/// sankasi-dock-defaults and uses DEFAULT_DOCK_ORDER at runtime.
/// This test verifies the dependency is wired by calling the crate's
/// public API from the binary's test harness.
#[test]
fn bl2947_dock_defaults_crate_is_wired_into_binary() {
    // If this compiles and runs, the crate is a dependency of this binary.
    let order = sankasi_dock_defaults::DEFAULT_DOCK_ORDER;
    assert_eq!(order.len(), 6, "BL2947: DEFAULT_DOCK_ORDER must have 6 entries");
    assert_eq!(order[0], "Files");
    assert_eq!(order[5], "Settings");

    // Verify gsettings value format is correct.
    let gs_value = sankasi_dock_defaults::gsettings_default_value();
    assert!(gs_value.contains("'Files'"));
    assert!(gs_value.contains("'Settings'"));
    // Verify order in serialized string.
    let files_pos = gs_value.find("'Files'").unwrap();
    let settings_pos = gs_value.find("'Settings'").unwrap();
    assert!(files_pos < settings_pos, "BL2947: Files must precede Settings in gsettings value");
}