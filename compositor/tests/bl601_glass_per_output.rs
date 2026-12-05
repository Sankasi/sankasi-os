//! BL601: Glass target — top bar backdrop blur radius and tint opacity configurable
//! via desktop.json, applied per-output. Headless test verifies:
//! - Per-output blur radius overrides deserialize from desktop.json
//! - Per-output tint opacity overrides deserialize from desktop.json
//! - glass_blur_radius_for_output() resolves per-output → default RADIUS fallback
//! - glass_tint_opacity_for_output() resolves per-output → None fallback
//! - Missing output keys fall back to defaults (no panic, no wrong value)

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::shell::glass::RADIUS;

/// BL601: per-output glass blur radius deserializes from desktop.json.
#[test]
fn bl601_glass_blur_radius_per_output_deserialises() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0, "DP-1": 8.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_per_output.get("HDMI-A-1"),
        Some(&24.0),
        "BL601: HDMI-A-1 blur radius must be 24"
    );
    assert_eq!(
        cfg.glass_blur_radius_per_output.get("DP-1"),
        Some(&8.0),
        "BL601: DP-1 blur radius must be 8"
    );
    assert!(
        cfg.glass_blur_radius_per_output.get("eDP-1").is_none(),
        "BL601: unlisted output must not have an override"
    );
}

/// BL601: per-output glass tint opacity deserializes from desktop.json.
#[test]
fn bl601_glass_tint_opacity_per_output_deserialises() {
    let json = r#"{"glass_tint_opacity_per_output": {"HDMI-A-1": 0.95, "DP-1": 0.7}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_tint_opacity_per_output.get("HDMI-A-1"),
        Some(&0.95),
        "BL601: HDMI-A-1 tint opacity must be 0.95"
    );
    assert_eq!(
        cfg.glass_tint_opacity_per_output.get("DP-1"),
        Some(&0.7),
        "BL601: DP-1 tint opacity must be 0.7"
    );
}

/// BL601: glass_blur_radius_for_output returns per-output override when present.
#[test]
fn bl601_blur_radius_resolves_per_output_override() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 32.0, "DP-1": 12.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        32,
        "BL601: HDMI-A-1 must resolve to overridden radius 32"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-1"),
        12,
        "BL601: DP-1 must resolve to overridden radius 12"
    );
}

/// BL601: glass_blur_radius_for_output falls back to default RADIUS for unlisted outputs.
#[test]
fn bl601_blur_radius_falls_back_to_default() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("eDP-1"),
        RADIUS,
        "BL601: unlisted output must fall back to default RADIUS ({})",
        RADIUS
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("VIRTUAL-1"),
        RADIUS,
        "BL601: virtual output must fall back to default RADIUS"
    );
}

/// BL601: glass_blur_radius_for_output clamps sub-pixel values to at least 1.
#[test]
fn bl601_blur_radius_clamps_minimum_to_one() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 0.3}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        1,
        "BL601: sub-pixel blur radius must clamp to minimum 1"
    );
}

/// BL601: glass_tint_opacity_for_output returns per-output override when present.
#[test]
fn bl601_tint_opacity_resolves_per_output_override() {
    let json = r#"{"glass_tint_opacity_per_output": {"HDMI-A-1": 0.92, "DP-1": 0.5}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_tint_opacity_for_output("HDMI-A-1"),
        Some(0.92),
        "BL601: HDMI-A-1 must resolve to overridden opacity 0.92"
    );
    assert_eq!(
        cfg.glass_tint_opacity_for_output("DP-1"),
        Some(0.5),
        "BL601: DP-1 must resolve to overridden opacity 0.5"
    );
}

/// BL601: glass_tint_opacity_for_output returns None for unlisted outputs.
#[test]
fn bl601_tint_opacity_falls_back_to_none() {
    let json = r#"{"glass_tint_opacity_per_output": {"HDMI-A-1": 0.9}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_tint_opacity_for_output("eDP-1"),
        None,
        "BL601: unlisted output must fall back to None (use material default)"
    );
}

/// BL601: glass_tint_opacity_for_output clamps values to 0.0..=1.0.
#[test]
fn bl601_tint_opacity_clamps_to_valid_range() {
    let json = r#"{"glass_tint_opacity_per_output": {"HDMI-A-1": 1.5, "DP-1": -0.3}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_tint_opacity_for_output("HDMI-A-1"),
        Some(1.0),
        "BL601: opacity > 1.0 must clamp to 1.0"
    );
    assert_eq!(
        cfg.glass_tint_opacity_for_output("DP-1"),
        Some(0.0),
        "BL601: opacity < 0.0 must clamp to 0.0"
    );
}

/// BL601: empty desktop.json produces empty per-output maps and default fallbacks.
#[test]
fn bl601_empty_config_uses_defaults() {
    let cfg = DesktopConfig::default();
    assert!(
        cfg.glass_blur_radius_per_output.is_empty(),
        "BL601: default config must have empty blur radius map"
    );
    assert!(
        cfg.glass_tint_opacity_per_output.is_empty(),
        "BL601: default config must have empty tint opacity map"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("any-output"),
        RADIUS,
        "BL601: default config must fall back to RADIUS for any output"
    );
    assert_eq!(
        cfg.glass_tint_opacity_for_output("any-output"),
        None,
        "BL601: default config must return None opacity for any output"
    );
}

/// BL601: both per-output fields coexist in a single desktop.json without conflict.
#[test]
fn bl601_both_fields_coexist_in_config() {
    let json = r#"{
        "glass_blur_radius_per_output": {"HDMI-A-1": 20.0},
        "glass_tint_opacity_per_output": {"HDMI-A-1": 0.85}
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(cfg.glass_blur_radius_for_output("HDMI-A-1"), 20);
    assert_eq!(cfg.glass_tint_opacity_for_output("HDMI-A-1"), Some(0.85));
}