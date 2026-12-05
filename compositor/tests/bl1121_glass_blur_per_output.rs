//! BL1121: Glass blur radius per-output override — desktop.json glass_blur_radius_per_output
//! applies correctly; headless test verifies per-output radius resolution.
//! Evidence: Reviewer P1 glass. Spec: docs/design/look-and-feel.md §Shell Glass.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::shell::glass::RADIUS;
use sankasi_compositor::state::Rect;

/// BL1121: per-output blur radius override resolves correctly for named outputs.
#[test]
fn bl1121_per_output_blur_radius_resolves_for_named_outputs() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0, "DP-1": 8.0, "eDP-1": 32.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        24,
        "BL1121: HDMI-A-1 must resolve to 24"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-1"),
        8,
        "BL1121: DP-1 must resolve to 8"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("eDP-1"),
        32,
        "BL1121: eDP-1 must resolve to 32"
    );
}

/// BL1121: unlisted output falls back to default RADIUS (16).
#[test]
fn bl1121_unlisted_output_falls_back_to_default_radius() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("VIRTUAL-1"),
        RADIUS,
        "BL1121: unlisted VIRTUAL-1 must fall back to default RADIUS ({})",
        RADIUS
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-2"),
        RADIUS,
        "BL1121: unlisted DP-2 must fall back to default RADIUS"
    );
}

/// BL1121: empty config uses default RADIUS for all outputs.
#[test]
fn bl1121_empty_config_uses_default_radius() {
    let cfg = DesktopConfig::default();
    assert_eq!(
        cfg.glass_blur_radius_for_output("any-output"),
        RADIUS,
        "BL1121: empty config must use default RADIUS ({}) for any output",
        RADIUS
    );
}

/// BL1121: sub-pixel blur radius clamps to minimum 1.
#[test]
fn bl1121_sub_pixel_radius_clamps_to_one() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 0.1, "DP-1": 0.9}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        1,
        "BL1121: 0.1 must clamp to 1"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-1"),
        1,
        "BL1121: 0.9 must clamp to 1"
    );
}

/// BL1121: large blur radius values are accepted without overflow.
#[test]
fn bl1121_large_radius_accepted() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 128.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        128,
        "BL1121: large radius 128 must be accepted"
    );
}

/// BL1121: per-output radius produces different blur output in blurred_region.
/// Verifies that different radii actually produce different pixel results,
/// confirming the radius parameter is wired through to the blur algorithm.
#[test]
fn bl1121_different_radii_produce_different_blur_output() {
    // Create a test pattern with sharp edges so blur differences are visible
    let w = 64u32;
    let h = 64u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    // Draw a white square on black background
    for y in 16..48 {
        for x in 16..48 {
            let i = ((y * w + x) * 4) as usize;
            pixels[i] = 255;     // R
            pixels[i + 1] = 255; // G
            pixels[i + 2] = 255; // B
            pixels[i + 3] = 255; // A
        }
    }

    let r = Rect { x: 0, y: 0, width: w, height: h };

    let (_, blur_small) = sankasi_compositor::shell::glass::blurred_region(&pixels, w, h, r, 4);
    let (_, blur_large) = sankasi_compositor::shell::glass::blurred_region(&pixels, w, h, r, 24);

    // The two blur outputs must differ — if they're identical, the radius isn't being applied
    assert_ne!(
        blur_small, blur_large,
        "BL1121: radius 4 and radius 24 must produce different blur output"
    );
}

/// BL1121: per-output radius matches expected blur intensity ordering.
/// Larger radius → more blur → pixels closer to mean at edge regions.
#[test]
fn bl1121_larger_radius_produces_more_blur() {
    let w = 64u32;
    let h = 64u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    // Sharp white-on-black edge at x=32
    for y in 0..h {
        for x in 32..w {
            let i = ((y * w + x) * 4) as usize;
            pixels[i] = 255;
            pixels[i + 1] = 255;
            pixels[i + 2] = 255;
            pixels[i + 3] = 255;
        }
    }

    let r = Rect { x: 0, y: 0, width: w, height: h };

    let (_, blur_small) = sankasi_compositor::shell::glass::blurred_region(&pixels, w, h, r, 4);
    let (_, blur_large) = sankasi_compositor::shell::glass::blurred_region(&pixels, w, h, r, 24);

    // At the edge boundary (x=30, just left of the white region), larger blur
    // should leak more white into the dark area → higher pixel value.
    let y_mid = h / 2;
    let edge_x = 30u32;
    let idx = ((y_mid * w + edge_x) * 4) as usize;
    let small_val = blur_small[idx] as u32;
    let large_val = blur_large[idx] as u32;

    assert!(
        large_val >= small_val,
        "BL1121: larger radius must produce >= blur leakage at edge (small={}, large={})",
        small_val,
        large_val
    );
}

/// BL1121: multiple outputs with different radii coexist in one config.
#[test]
fn bl1121_multiple_outputs_coexist() {
    let json = r#"{
        "glass_blur_radius_per_output": {
            "HDMI-A-1": 8.0,
            "DP-1": 16.0,
            "eDP-1": 32.0,
            "VIRTUAL-1": 4.0
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(cfg.glass_blur_radius_for_output("HDMI-A-1"), 8);
    assert_eq!(cfg.glass_blur_radius_for_output("DP-1"), 16);
    assert_eq!(cfg.glass_blur_radius_for_output("eDP-1"), 32);
    assert_eq!(cfg.glass_blur_radius_for_output("VIRTUAL-1"), 4);
    // Unlisted falls back
    assert_eq!(cfg.glass_blur_radius_for_output("DP-2"), RADIUS);
}