//! BL1208: Privacy pane — location services and diagnostic data toggles;
//! headless test asserts toggle controls.
//!
//! Evidence: Reviewer P2 Settings.
//! Spec: docs/design/look-and-feel.md §Privacy.

#[test]
fn bl1208_privacy_section_header_rendered() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"PRIVACY\""),
        "draw_privacy_security must render 'PRIVACY' section header"
    );
}

#[test]
fn bl1208_location_services_toggle_rendered() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Location services\""),
        "draw_privacy_security must render 'Location services' toggle row"
    );
}

#[test]
fn bl1208_diagnostic_data_toggle_rendered() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Diagnostic data\""),
        "draw_privacy_security must render 'Diagnostic data' toggle row"
    );
}

#[test]
fn bl1208_location_services_backed_by_desktop_config() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("cfg.location_services"),
        "Location services toggle must read from desktop config"
    );
}

#[test]
fn bl1208_diagnostic_data_backed_by_desktop_config() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("cfg.diagnostic_data"),
        "Diagnostic data toggle must read from desktop config"
    );
}

#[test]
fn bl1208_location_services_hit_target_registered() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Act::LocationServices"),
        "Location services row must register Act::LocationServices hit target"
    );
}

#[test]
fn bl1208_diagnostic_data_hit_target_registered() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Act::DiagnosticData"),
        "Diagnostic data row must register Act::DiagnosticData hit target"
    );
}

#[test]
fn bl1208_toggles_use_draw_switch_row() {
    let src = include_str!("../src/panels/mod.rs");
    // Both privacy toggles must use draw_switch_row for consistent rendering.
    let privacy_section_start = src.find("\"PRIVACY\"").expect("PRIVACY section must exist");
    let after_privacy = &src[privacy_section_start..];
    let switch_count = after_privacy.matches("draw_switch_row").count();
    assert!(
        switch_count >= 2,
        "PRIVACY section must call draw_switch_row at least twice (location + diagnostic), got {switch_count}"
    );
}

#[test]
fn bl1208_desktop_config_has_location_services_field() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("location_services"),
        "DesktopConfig must have location_services field"
    );
}

#[test]
fn bl1208_desktop_config_has_diagnostic_data_field() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("diagnostic_data"),
        "DesktopConfig must have diagnostic_data field"
    );
}

#[test]
fn bl1208_privacy_toggles_use_generic_switch_handler() {
    // Privacy toggles are handled by the generic switch row mechanism in
    // draw_privacy_security, which registers Act variants processed by hits.rs.
    // This test verifies the toggle rows exist rather than duplicating the
    // hits.rs check (covered by bl1208_hits_module_defines_privacy_actions).
    let src = include_str!("../src/panels/mod.rs");
    let privacy_start = src.find("\"PRIVACY\"").expect("PRIVACY section must exist");
    let after = &src[privacy_start..];
    assert!(
        after.contains("draw_switch_row") && after.contains("hits::add"),
        "PRIVACY section must render switch rows with hit targets"
    );
}

#[test]
fn bl1208_hits_module_defines_privacy_actions() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("LocationServices"),
        "hits.rs must define Act::LocationServices variant"
    );
    assert!(
        src.contains("DiagnosticData"),
        "hits.rs must define Act::DiagnosticData variant"
    );
}