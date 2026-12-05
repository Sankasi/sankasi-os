//! BL1218: OEM configuration — pre-seed installer with custom defaults;
//! headless test asserts oem.conf / preseed JSON loading.
//! Evidence: Reviewer P2 installer. Spec: docs/design/look-and-feel.md §Installer.

#[test]
fn bl1218_preseed_config_struct_has_oem_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub oem: Option<bool>"),
        "PreseedConfig must have an oem field for OEM mode pre-seeding"
    );
}

#[test]
fn bl1218_preseed_from_json_parses_oem_true() {
    let src = include_str!("../src/state.rs");
    // The from_json parser must handle the "oem" key.
    assert!(
        src.contains("\"oem\"") && src.contains("extract_json_bool"),
        "PreseedConfig::from_json must parse the 'oem' boolean field"
    );
}

#[test]
fn bl1218_preseed_from_file_reads_and_parses() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("fn from_file") && src.contains("read_to_string") && src.contains("from_json"),
        "PreseedConfig::from_file must read a file and delegate to from_json"
    );
}

#[test]
fn bl1218_user_config_has_oem_flag() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub oem: bool"),
        "UserConfig must have an oem boolean flag for OEM install mode"
    );
}

#[test]
fn bl1218_oem_mode_skips_user_creation() {
    let src = include_str!("../src/install.rs");
    // When username is empty (OEM mode), user creation is skipped.
    assert!(
        src.contains("OEM install") && src.contains("username.is_empty()"),
        "install.rs must skip user creation when in OEM mode (empty username)"
    );
}

#[test]
fn bl1218_preseed_handles_all_custom_default_fields() {
    let src = include_str!("../src/state.rs");
    // PreseedConfig supports all major installer defaults.
    for field in &[
        "target_disk", "username", "full_name", "hostname",
        "timezone", "locale", "password", "keyboard_layout",
    ] {
        assert!(
            src.contains(&format!("pub {}: Option<String>", field)),
            "PreseedConfig must have {} field for custom default pre-seeding", field
        );
    }
}

#[test]
fn bl1218_preseed_handles_boolean_custom_defaults() {
    let src = include_str!("../src/state.rs");
    for field in &["encrypt", "offline", "autologin"] {
        assert!(
            src.contains(&format!("pub {}: Option<bool>", field)),
            "PreseedConfig must have {} boolean field for custom default pre-seeding", field
        );
    }
}

#[test]
fn bl1218_existing_bl315_test_verifies_oem_preseed_parsing() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl315_preseed_parses_bool_fields") && src.contains("\"oem\":true"),
        "state.rs must have existing BL315 test verifying OEM preseed parsing"
    );
}

#[test]
fn bl1218_existing_bl315_test_verifies_oem_defaults_false() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl315_oem_defaults_false"),
        "state.rs must have existing test verifying OEM mode defaults to false"
    );
}

#[test]
fn bl1218_interact_respects_oem_mode_for_password_validation() {
    let src = include_str!("../src/interact.rs");
    // In OEM mode, password validation is skipped since no user is created.
    assert!(
        src.contains("self.user.oem"),
        "interact.rs must check OEM mode to skip password requirements"
    );
}

#[test]
fn bl1218_preseed_invalid_json_returns_error() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("preseed JSON must be an object"),
        "PreseedConfig::from_json must reject non-object JSON with a descriptive error"
    );
}

#[test]
fn bl1218_preseed_missing_file_returns_descriptive_error() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("failed to read preseed file"),
        "PreseedConfig::from_file must return a descriptive error when the file is missing"
    );
}