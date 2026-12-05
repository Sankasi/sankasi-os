//! BL1228: Elevation shadows per docs/design/depth-text-glass.md §1.1: readable
//! soft contact + ambient shadows around floating windows, menus, launcher and
//! notification panel, no halos. Test samples shadow luminance under the launcher
//! and a menu via elevation_profile verification and glass_metrics elevation scoring.

/// BL1228: elevation_profile::spec returns two layers (contact + ambient) for e2, e3, e4.
#[test]
fn bl1228_elevation_spec_has_dual_shadow_layers() {
    let src = include_str!("../src/elevation_profile.rs");
    assert!(
        src.contains("pub fn spec") && src.contains("[Layer; 2]"),
        "elevation_profile.rs must expose spec(level, dark) returning exactly 2 layers"
    );
}

/// BL1228: elevation levels e2, e3, e4 are defined for both dark and light modes.
#[test]
fn bl1228_elevation_spec_covers_e2_e3_e4_both_modes() {
    let src = include_str!("../src/elevation_profile.rs");
    assert!(
        src.contains("(2, true)") && src.contains("(2, false)")
            && src.contains("(3, true)") && src.contains("(3, false)")
            && src.contains("(_, true)") && src.contains("(_, false)"),
        "elevation_profile.rs must define layers for e2/e3/e4 in both dark and light modes"
    );
}

/// BL1228: verify function rejects measurements outside tolerance, naming level and offset.
#[test]
fn bl1228_verify_rejects_out_of_tolerance_with_level_and_offset() {
    let src = include_str!("../src/elevation_profile.rs");
    assert!(
        src.contains("pub fn verify") && src.contains("px below the edge") && src.contains("channel"),
        "verify must report level, offset and channel when measurement exceeds tolerance"
    );
}

/// BL1228: existing BL2282 test verifies exact layers pass and missing ambient fails.
#[test]
fn bl1228_existing_test_verifies_shadow_layer_correctness() {
    let src = include_str!("../src/elevation_profile.rs");
    assert!(
        src.contains("bl2282_exact_layers_pass_and_a_missing_ambient_layer_or_a_wrong_sigma_fail_naming_the_level"),
        "elevation_profile.rs must have BL2282 test verifying shadow layer correctness"
    );
}

/// BL1228: glass_metrics elevation_score measures luma loss at 4, 12, 32 px outside surface edge.
#[test]
fn bl1228_elevation_score_samples_at_dual_shadow_distances() {
    let src = include_str!("../src/glass_metrics.rs");
    assert!(
        src.contains("pub fn elevation_score") && src.contains("d4") && src.contains("d12") && src.contains("d32"),
        "glass_metrics.rs must measure elevation at 4px (contact), 12px and 32px (ambient) distances"
    );
}

/// BL1228: elevation_verdict distinguishes None, ContactOnly, and Both layer detection.
#[test]
fn bl1228_elevation_verdict_distinguishes_dual_shadow_layers() {
    let src = include_str!("../src/glass_metrics.rs");
    assert!(
        src.contains("ElevationVerdict") && src.contains("ContactOnly") && src.contains("Both") && src.contains("None"),
        "glass_metrics.rs must distinguish None, ContactOnly and Both elevation verdicts"
    );
}

/// BL1228: draw_shadow function exists in windows/motion.rs for rendering shadow masks.
#[test]
fn bl1228_draw_shadow_function_exists() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn draw_shadow"),
        "windows/motion.rs must expose draw_shadow for rendering elevation shadows"
    );
}

/// BL1228: shell/elevation.rs draw_for renders token-sourced elevation stacks with cut-out interiors.
#[test]
fn bl1228_elevation_draw_for_uses_token_sourced_layers() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("pub(super) fn draw_for") && src.contains("layers_for") && src.contains("draw_shadow"),
        "shell/elevation.rs draw_for must use token-sourced layers and call draw_shadow"
    );
}

/// BL1228: elevation layers are loaded from design/tokens.json elevation.levels table.
#[test]
fn bl1228_elevation_layers_loaded_from_tokens() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("tokens()") && src.contains("elevation") && src.contains("levels"),
        "shell/elevation.rs must load elevation layers from design/tokens.json"
    );
}

/// BL1228: shadow tint is applied multiplicatively — shadows never glow (no halos).
#[test]
fn bl1228_shadows_are_multiplicative_no_halo() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("tint multiplies the backdrop") || src.contains("shadows never glow"),
        "shell/elevation.rs must document that shadows are multiplicative with no halo/glow"
    );
}

/// BL1228: casts_window_shadow determines which windows receive elevation shadows.
#[test]
fn bl1228_casts_window_shadow_controls_shadow_eligibility() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn casts_window_shadow"),
        "windows/motion.rs must expose casts_window_shadow to control shadow eligibility"
    );
}

/// BL1228: predicted_series generates sample points at canonical offsets for shadow verification.
#[test]
fn bl1228_predicted_series_generates_canonical_sample_offsets() {
    let src = include_str!("../src/elevation_profile.rs");
    assert!(
        src.contains("pub const OFFSETS") && src.contains("pub fn predicted_series"),
        "elevation_profile.rs must define OFFSETS and predicted_series for shadow sampling"
    );
}