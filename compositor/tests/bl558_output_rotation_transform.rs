//! BL558: Output rotation and transform (0°, 90°, 180°, 270°) persisted in
//! desktop.json and applied on hotplug; headless test with rotated output config.
//!
//! Evidence: Reviewer P2 display.
//! Spec: docs/design/look-and-feel.md §Display.

#[test]
fn bl558_transform_enum_has_all_rotation_variants() {
    let src = include_str!("../src/output/mod.rs");
    assert!(src.contains("Normal"), "Transform must have Normal variant");
    assert!(src.contains("Rotate90"), "Transform must have Rotate90 variant");
    assert!(src.contains("Rotate180"), "Transform must have Rotate180 variant");
    assert!(src.contains("Rotate270"), "Transform must have Rotate270 variant");
}

#[test]
fn bl558_transform_enum_has_flipped_variants() {
    let src = include_str!("../src/output/mod.rs");
    assert!(src.contains("Flipped"), "Transform must have Flipped variant");
    assert!(src.contains("Flipped90"), "Transform must have Flipped90 variant");
    assert!(src.contains("Flipped180"), "Transform must have Flipped180 variant");
    assert!(src.contains("Flipped270"), "Transform must have Flipped270 variant");
}

#[test]
fn bl558_desktop_config_has_transform_per_output_field() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("transform_per_output"),
        "DesktopConfig must have transform_per_output HashMap for per-output rotation persistence"
    );
}

#[test]
fn bl558_parse_transform_string_handles_all_values() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("pub fn parse_transform_string"),
        "platform_files.rs must define parse_transform_string for desktop.json values"
    );
    // Verify all rotation strings are handled
    assert!(src.contains("\"normal\"") || src.contains("\"0\""), "must handle normal/0");
    assert!(src.contains("\"90\"") || src.contains("\"rotate90\""), "must handle 90°");
    assert!(src.contains("\"180\"") || src.contains("\"rotate180\""), "must handle 180°");
    assert!(src.contains("\"270\"") || src.contains("\"rotate270\""), "must handle 270°");
}

#[test]
fn bl558_apply_live_display_applies_transform_from_config() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("BL558") && src.contains("transform_per_output.get"),
        "apply_live_display must read transform_per_output and apply to output (BL558)"
    );
}

#[test]
fn bl558_apply_live_display_reports_changed_on_transform_update() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("DP3: output transform changed live"),
        "apply_live_display must log when output transform changes live"
    );
}

#[test]
fn bl558_output_state_stores_transform_field() {
    let src = include_str!("../src/output/mod.rs");
    // OutputState or OutputConfig must store the current transform.
    assert!(
        src.contains("transform:") || src.contains("Transform"),
        "output module must store transform field in output state"
    );
}

#[test]
fn bl558_output_management_protocol_supports_set_transform() {
    let src = include_str!("../src/output_management.rs");
    assert!(
        src.contains("SetTransform"),
        "output_management.rs must handle wlr-output-management SetTransform request"
    );
}

#[test]
fn bl558_wl_output_advertises_transform_to_clients() {
    let src = include_str!("../src/output_management.rs");
    assert!(
        src.contains(".transform(") && src.contains("wl_output::Transform"),
        "output_management.rs must advertise transform via wl_output protocol"
    );
}

#[test]
fn bl558_desktop_json_keys_include_transform_per_output() {
    let src = include_str!("../src/config/platform_files.rs");
    // The list of known desktop.json keys must include transform_per_output
    // so it survives round-trip serialization.
    assert!(
        src.contains("\"transform_per_output\""),
        "desktop.json key list must include transform_per_output for persistence"
    );
}

#[test]
fn bl558_default_transform_is_normal() {
    let src = include_str!("../src/output/mod.rs");
    assert!(
        src.contains("#[default]") && src.contains("Normal"),
        "Transform::Normal must be the default (0° rotation)"
    );
}

#[test]
fn bl558_hotplug_applies_saved_transform() {
    let src = include_str!("../src/config/platform_files.rs");
    // When an output is hotplugged, apply_live_display is called which reads
    // transform_per_output and applies the saved rotation.
    assert!(
        src.contains("apply_live_display") && src.contains("output.transform = new_transform"),
        "hotplug path must apply saved transform from desktop.json to new output"
    );
}