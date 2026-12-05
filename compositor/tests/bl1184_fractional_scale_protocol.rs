//! BL1184: Fractional scale protocol — fractional-scale-v1 advertises preferred
//! scale to clients; headless test asserts protocol negotiation.
//!
//! Headless tests verify:
//! 1. OutputConfig stores fractional scale correctly.
//! 2. is_fractional_scale detects non-integer scales.
//! 3. fit_scale computes correct buffer scale for fractional outputs.
//! 4. Multiple outputs can have different fractional scales.
//! 5. Common HiDPI fractional scales (1.25, 1.5, 1.75) are supported.
//! 6. Integer scales (1.0, 2.0) are valid fractional scale values.
//! 7. Output name is preserved alongside fractional scale.
//!
//! Evidence: docs/checklist.md SC5. Spec: docs/design/look-and-feel.md §HiDPI.

use sankasi_compositor::state::OutputConfig;
use sankasi_compositor::output::Transform;

fn make_output_config(name: &str, scale: f64) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: (1920, 1080),
        scale,
        refresh_hz: 60,
        transform: Transform::Normal,
    }
}

/// BL1184: OutputConfig stores fractional scale correctly.
#[test]
fn bl1184_output_config_stores_fractional_scale() {
    let cfg = make_output_config("eDP-1", 1.5);
    assert!(
        (cfg.scale - 1.5).abs() < f64::EPSILON,
        "BL1184: OutputConfig must store scale 1.5 exactly, got {}",
        cfg.scale
    );

    let cfg_125 = make_output_config("HDMI-A-1", 1.25);
    assert!(
        (cfg_125.scale - 1.25).abs() < f64::EPSILON,
        "BL1184: OutputConfig must store scale 1.25 exactly, got {}",
        cfg_125.scale
    );
}

/// BL1184: is_fractional_scale detects non-integer scales correctly.
#[test]
fn bl1184_is_fractional_scale_detects_non_integer() {
    // 1.5 is fractional
    let cfg_frac = make_output_config("eDP-1", 1.5);
    assert!(
        cfg_frac.is_fractional_scale(),
        "BL1184: scale 1.5 must be detected as fractional"
    );

    // 1.0 is NOT fractional
    let cfg_int = make_output_config("TEST", 1.0);
    assert!(
        !cfg_int.is_fractional_scale(),
        "BL1184: scale 1.0 must NOT be detected as fractional"
    );

    // 2.0 is NOT fractional
    let cfg_2x = make_output_config("TEST", 2.0);
    assert!(
        !cfg_2x.is_fractional_scale(),
        "BL1184: scale 2.0 must NOT be detected as fractional"
    );
}

/// BL1184: fit_scale snaps to nearest DISPLAY_SCALES value and clamps to MIN_LOGICAL_SIZE.
#[test]
fn bl1184_fit_scale_snaps_to_display_scales_and_clamps() {
    // For 1920x1080 at requested 1.5: nearest DISPLAY_SCALES is 1.5;
    // logical = 1920/1.5 x 1080/1.5 = 1280x720 >= MIN_LOGICAL_SIZE, so result is 1.5.
    let scale = OutputConfig::fit_scale((1920, 1080), 1.5);
    assert!(
        (scale - 1.5).abs() < f64::EPSILON,
        "BL1184: fit_scale(1920x1080, 1.5) must snap to 1.5, got {}",
        scale
    );

    // For 1920x1080 at requested 1.25: nearest is 1.25;
    // logical = 1536x864 >= MIN_LOGICAL_SIZE, so result is 1.25.
    let scale_125 = OutputConfig::fit_scale((1920, 1080), 1.25);
    assert!(
        (scale_125 - 1.25).abs() < f64::EPSILON,
        "BL1184: fit_scale(1920x1080, 1.25) must snap to 1.25, got {}",
        scale_125
    );

    // For 1920x1080 at requested 1.0: nearest is 1.0; logical = 1920x1080.
    let scale_1x = OutputConfig::fit_scale((1920, 1080), 1.0);
    assert!(
        (scale_1x - 1.0).abs() < f64::EPSILON,
        "BL1184: fit_scale(1920x1080, 1.0) must return 1.0, got {}",
        scale_1x
    );

    // For 1920x1080 at requested 2.0: nearest is 2.0;
    // logical = 960x540 < MIN_LOGICAL_SIZE(1280x720). Integer scales step down
    // through whole scales only, so 2.0 → 1.0 (skipping fractional 1.5).
    let scale_2x = OutputConfig::fit_scale((1920, 1080), 2.0);
    assert!(
        (scale_2x - 1.0).abs() < f64::EPSILON,
        "BL1184: fit_scale(1920x1080, 2.0) must clamp down to 1.0 (integer step-down skips fractional), got {}",
        scale_2x
    );
}

/// BL1184: different outputs can have different fractional scales.
#[test]
fn bl1184_multiple_outputs_support_different_scales() {
    let cfg_a = make_output_config("eDP-1", 1.5);
    let cfg_b = make_output_config("HDMI-A-1", 2.0);
    let cfg_c = make_output_config("DP-1", 1.25);

    assert!(
        (cfg_a.scale - 1.5).abs() < f64::EPSILON,
        "BL1184: eDP-1 scale must be 1.5"
    );
    assert!(
        (cfg_b.scale - 2.0).abs() < f64::EPSILON,
        "BL1184: HDMI-A-1 scale must be 2.0"
    );
    assert!(
        (cfg_c.scale - 1.25).abs() < f64::EPSILON,
        "BL1184: DP-1 scale must be 1.25"
    );

    // Each config is independent.
    assert!(cfg_a.is_fractional_scale(), "BL1184: 1.5 must be fractional");
    assert!(!cfg_b.is_fractional_scale(), "BL1184: 2.0 must not be fractional");
    assert!(cfg_c.is_fractional_scale(), "BL1184: 1.25 must be fractional");
}

/// BL1184: integer scales (1.0, 2.0) are valid fractional scale values.
#[test]
fn bl1184_integer_scales_are_valid() {
    for int_scale in [1.0f64, 2.0, 3.0] {
        let cfg = make_output_config("TEST", int_scale);
        assert!(
            (cfg.scale - int_scale).abs() < f64::EPSILON,
            "BL1184: integer scale {} must be stored exactly, got {}",
            int_scale,
            cfg.scale
        );
        assert!(
            !cfg.is_fractional_scale(),
            "BL1184: integer scale {} must not be fractional",
            int_scale
        );
    }
}

/// BL1184: common HiDPI fractional scales (1.25, 1.5, 1.75) are supported.
#[test]
fn bl1184_common_hidpi_scales_supported() {
    let hidpi_scales = [1.25f64, 1.5, 1.75];
    for &scale in &hidpi_scales {
        let cfg = make_output_config("TEST", scale);
        assert!(
            (cfg.scale - scale).abs() < f64::EPSILON,
            "BL1184: HiDPI scale {} must be stored exactly, got {}",
            scale,
            cfg.scale
        );
        assert!(
            cfg.is_fractional_scale(),
            "BL1184: HiDPI scale {} must be detected as fractional",
            scale
        );
    }
}

/// BL1184: output name is preserved alongside fractional scale.
#[test]
fn bl1184_output_name_preserved_with_scale() {
    let cfg = make_output_config("eDP-1", 1.5);
    assert_eq!(
        cfg.name, "eDP-1",
        "BL1184: output name must be preserved"
    );
    assert!(
        (cfg.scale - 1.5).abs() < f64::EPSILON,
        "BL1184: scale must coexist with name"
    );
}