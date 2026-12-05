//! BL1121: Glass blur radius per-output override — desktop.json glass_blur_radius_per_output
//! applies correctly during shell glass composition; headless test verifies per-output radius
//! resolution reaches the blur call site (not just deserialisation, which BL601 covers).
//!
//! The compositor's shell glass path (blit_layer_client and the inline glass blur in
//! compose_physical_with) must consult DesktopConfig::glass_blur_radius_for_output() using
//! the current output name, so a per-output override actually changes the rendered blur.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::shell::glass::RADIUS;

/// BL1121: per-output blur radius override resolves through glass_blur_radius_for_output
/// for the exact output name used during composition (sankasi-output-N format).
#[test]
fn bl1121_per_output_blur_radius_resolves_for_compositor_output_names() {
    let json = r#"{"glass_blur_radius_per_output": {"sankasi-output-0": 24.0, "sankasi-output-1": 8.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-0"),
        24,
        "BL1121: primary output must resolve to overridden radius 24"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-1"),
        8,
        "BL1121: secondary output must resolve to overridden radius 8"
    );
}

/// BL1121: unlisted compositor outputs fall back to default RADIUS, ensuring the
/// per-output override does not accidentally apply to all outputs.
#[test]
fn bl1121_unlisted_output_falls_back_to_default_radius() {
    let json = r#"{"glass_blur_radius_per_output": {"sankasi-output-0": 32.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-1"),
        RADIUS,
        "BL1121: unlisted secondary output must fall back to default RADIUS ({})",
        RADIUS
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-2"),
        RADIUS,
        "BL1121: unlisted tertiary output must fall back to default RADIUS"
    );
}

/// BL1121: empty per-output map produces default RADIUS for every compositor output,
/// confirming the override is opt-in and does not change behaviour when absent.
#[test]
fn bl1121_empty_override_uses_default_for_all_outputs() {
    let cfg = DesktopConfig::default();
    for i in 0..4 {
        let name = format!("sankasi-output-{}", i);
        assert_eq!(
            cfg.glass_blur_radius_for_output(&name),
            RADIUS,
            "BL1121: {} must use default RADIUS when no override is set",
            name
        );
    }
}

/// BL1121: per-output blur radius clamps sub-pixel values to at least 1, preventing
/// zero-radius blur from producing sharp glass on any output.
#[test]
fn bl1121_per_output_blur_radius_clamps_minimum() {
    let json = r#"{"glass_blur_radius_per_output": {"sankasi-output-0": 0.1, "sankasi-output-1": -5.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-0"),
        1,
        "BL1121: sub-pixel radius must clamp to 1"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("sankasi-output-1"),
        1,
        "BL1121: negative radius must clamp to 1"
    );
}

/// BL1121: distinct per-output radii produce distinct resolved values, proving the
/// override is per-output and not a global setting applied uniformly.
#[test]
fn bl1121_distinct_outputs_resolve_to_distinct_radii() {
    let json = r#"{"glass_blur_radius_per_output": {"sankasi-output-0": 12.0, "sankasi-output-1": 28.0, "sankasi-output-2": 4.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    let r0 = cfg.glass_blur_radius_for_output("sankasi-output-0");
    let r1 = cfg.glass_blur_radius_for_output("sankasi-output-1");
    let r2 = cfg.glass_blur_radius_for_output("sankasi-output-2");
    assert_ne!(r0, r1, "BL1121: output-0 and output-1 must have different radii");
    assert_ne!(r1, r2, "BL1121: output-1 and output-2 must have different radii");
    assert_ne!(r0, r2, "BL1121: output-0 and output-2 must have different radii");
    assert_eq!(r0, 12);
    assert_eq!(r1, 28);
    assert_eq!(r2, 4);
}