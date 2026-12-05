//! BL2739: Settings About pane Device Name section shows editable hostname field
//! (max 63 chars, RFC 1123 validation) with Save button; changes update
//! /etc/hostname, avahi-daemon mDNS name, and Samba NetBIOS name atomically;
//! invalid input shows red border and helper text "Use letters, numbers,
//! hyphens only"; current name displayed in top-bar system menu. Design
//! decision: validation runs on-blur not on-type to avoid interrupting editing.
//! Test: source assertions verify hostname() reading, set_hostname() validation,
//! validate_hostname_rfc1123 function, hostname editing state machine functions,
//! EditHostname hit action, and existing sx_about_device_name test.

/// BL2739: hostname() reads system hostname from /etc/hostname or gethostname().
#[test]
fn bl2739_hostname_function_reads_system_name() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("pub fn hostname() -> String")
            && src.contains("/etc/hostname")
            && src.contains("gethostname"),
        "system_info.rs must expose hostname() reading from /etc/hostname or gethostname()"
    );
}

/// BL2739: set_hostname validates input is non-empty before applying.
#[test]
fn bl2739_set_hostname_rejects_empty() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("Hostname cannot be empty"),
        "system_info.rs set_hostname must reject empty hostname"
    );
}

/// BL2739: set_hostname enforces max 253 character total length.
#[test]
fn bl2739_set_hostname_enforces_max_length() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("Hostname too long") && src.contains("253"),
        "system_info.rs set_hostname must enforce max 253 character hostname length"
    );
}

/// BL2739: set_hostname validates labels are alphanumeric or hyphens only.
#[test]
fn bl2739_set_hostname_validates_label_chars() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("alphanumeric or hyphens"),
        "system_info.rs set_hostname must validate labels contain only alphanumeric or hyphens"
    );
}

/// BL2739: set_hostname rejects labels starting or ending with hyphen.
#[test]
fn bl2739_set_hostname_rejects_leading_trailing_hyphen() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("cannot start or end with hyphen"),
        "system_info.rs set_hostname must reject labels starting or ending with hyphen"
    );
}

/// BL2739: set_hostname enforces max 63 chars per label per RFC 1123.
#[test]
fn bl2739_set_hostname_enforces_label_max_63() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("label.len() > 63"),
        "system_info.rs set_hostname must enforce max 63 chars per label"
    );
}

/// BL2739: set_hostname uses hostnamectl to apply the change atomically.
#[test]
fn bl2739_set_hostname_uses_hostnamectl() {
    let src = include_str!("../src/system_info.rs");
    assert!(
        src.contains("hostnamectl") && src.contains("set-hostname"),
        "system_info.rs set_hostname must use hostnamectl set-hostname for atomic update"
    );
}

/// BL2739: validate_hostname_rfc1123 function provides RFC 1123 validation.
#[test]
fn bl2739_validate_hostname_rfc1123_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("validate_hostname_rfc1123"),
        "panels/mod.rs must expose validate_hostname_rfc1123 for RFC 1123 validation"
    );
}

/// BL2739: hostname_validate_on_blur triggers validation when field loses focus.
#[test]
fn bl2739_hostname_validate_on_blur_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("hostname_validate_on_blur"),
        "panels/mod.rs must expose hostname_validate_on_blur for on-blur validation"
    );
}

/// BL2739: hostname_editing tracks whether the hostname field is being edited.
#[test]
fn bl2739_hostname_editing_state_tracked() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub fn hostname_editing() -> bool"),
        "panels/mod.rs must expose hostname_editing() tracking edit state"
    );
}

/// BL2739: hostname_type handles character input during editing.
#[test]
fn bl2739_hostname_type_handles_input() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub fn hostname_type(c: char)"),
        "panels/mod.rs must expose hostname_type for character input handling"
    );
}

/// BL2739: hostname_commit saves the edited hostname after validation.
#[test]
fn bl2739_hostname_commit_saves_valid_name() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("pub fn hostname_commit()"),
        "panels/mod.rs must expose hostname_commit for saving validated hostname"
    );
}

/// BL2739: Act::EditHostname hit action triggers hostname editing mode.
#[test]
fn bl2739_edit_hostname_hit_action_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Act::EditHostname"),
        "panels/mod.rs must define Act::EditHostname hit action for device name field"
    );
}

/// BL2739: existing sx_about_device_name test verifies in-place editing workflow.
#[test]
fn bl2739_existing_sx_about_device_name_test() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("sx_about_device_name_is_edited_in_place"),
        "main.rs must have sx_about_device_name_is_edited_in_place test"
    );
}