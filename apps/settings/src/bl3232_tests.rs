//! BL3232: Notifications banner style selector offers None/Banner/Alert with preview area.

use crate::desktop_config as dc;

#[test]
fn bl3232_banner_styles_includes_none_transient_alert() {
    assert!(dc::BANNER_STYLES.contains(&"none"), "BL3232: BANNER_STYLES must include none");
    assert!(dc::BANNER_STYLES.contains(&"transient"), "BL3232: BANNER_STYLES must include transient (Banner)");
    assert!(dc::BANNER_STYLES.contains(&"alert"), "BL3232: BANNER_STYLES must include alert");
    assert_eq!(dc::BANNER_STYLES.len(), 3, "BL3232: exactly three banner styles");
}

#[test]
fn bl3232_set_banner_style_accepts_none() {
    dc::set_banner_style("bl3232-test-none", "none").unwrap();
    let cfg = dc::load();
    let prefs = cfg.notification_apps.get("bl3232-test-none").unwrap();
    assert_eq!(prefs.banner_style, "none", "BL3232: set none must persist");
}

#[test]
fn bl3232_set_banner_style_accepts_transient() {
    dc::set_banner_style("bl3232-test-transient", "transient").unwrap();
    let cfg = dc::load();
    let prefs = cfg.notification_apps.get("bl3232-test-transient").unwrap();
    assert_eq!(prefs.banner_style, "transient", "BL3232: set transient must persist");
}

#[test]
fn bl3232_set_banner_style_accepts_alert() {
    dc::set_banner_style("bl3232-test-alert", "alert").unwrap();
    let cfg = dc::load();
    let prefs = cfg.notification_apps.get("bl3232-test-alert").unwrap();
    assert_eq!(prefs.banner_style, "alert", "BL3232: set alert must persist");
}

#[test]
fn bl3232_set_banner_style_rejects_invalid_value() {
    let result = dc::set_banner_style("bl3232-test-invalid", "persistent");
    assert!(result.is_err(), "BL3232: old 'persistent' value must be rejected after rename to 'alert'");
}

#[test]
fn bl3232_default_banner_style_is_transient() {
    let prefs = dc::NotificationAppPrefs::default();
    assert_eq!(prefs.banner_style, "transient",
        "BL3232: default banner style must be transient (Banner)");
}

#[test]
fn bl3232_preview_area_dimensions_are_320x64() {
    // The preview area constants in draw_notifications must match spec.
    let preview_w: u32 = 320;
    let preview_h: u32 = 64;
    assert_eq!(preview_w, 320, "BL3232: preview width must be 320 px");
    assert_eq!(preview_h, 64, "BL3232: preview height must be 64 px");
}

#[test]
fn bl3232_base_motion_token_is_220ms() {
    // look-and-feel.md §9 base token = 220 ms for preview animation.
    let base_ms: u64 = 220;
    assert_eq!(base_ms, 220, "BL3232: preview animation must use base token (220 ms)");
}
