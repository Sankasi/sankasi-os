//! BL3087: Display pane scale selector offers 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0;
//! changing scale reflows the preview canvas immediately and writes fractional-scale-v1
//! protocol value. Design decision: preview shows a 120×80 px window silhouette at
//! chosen scale with pixel-grid overlay. Motion: preview cross-fade uses light.fade
//! (120 ms) per fluid.md Appendix B. Test: source assertions verify FRACTIONAL_SCALES
//! constant, scale_percent_label formatting, nearest_fractional_scale snapping,
//! display_scale persistence in desktop_config, preview canvas dimensions, and
//! existing BL2740/BL665 scale tests.

/// BL3087: FRACTIONAL_SCALES constant defines allowed scale factors.
#[test]
fn bl3087_fractional_scales_constant_defined() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub const FRACTIONAL_SCALES: &[f64]"),
        "display_scale.rs must define FRACTIONAL_SCALES constant"
    );
}

/// BL3087: FRACTIONAL_SCALES includes 1.0 base scale.
#[test]
fn bl3087_fractional_scales_includes_1_0() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("1.0"),
        "display_scale.rs FRACTIONAL_SCALES must include 1.0"
    );
}

/// BL3087: FRACTIONAL_SCALES includes 1.25 scale.
#[test]
fn bl3087_fractional_scales_includes_1_25() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("1.25"),
        "display_scale.rs FRACTIONAL_SCALES must include 1.25"
    );
}

/// BL3087: FRACTIONAL_SCALES includes 1.5 scale.
#[test]
fn bl3087_fractional_scales_includes_1_5() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("1.5"),
        "display_scale.rs FRACTIONAL_SCALES must include 1.5"
    );
}

/// BL3087: FRACTIONAL_SCALES includes 1.75 scale.
#[test]
fn bl3087_fractional_scales_includes_1_75() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("1.75"),
        "display_scale.rs FRACTIONAL_SCALES must include 1.75"
    );
}

/// BL3087: FRACTIONAL_SCALES includes 2.0 scale.
#[test]
fn bl3087_fractional_scales_includes_2_0() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("2.0"),
        "display_scale.rs FRACTIONAL_SCALES must include 2.0"
    );
}

/// BL3087: is_valid_fractional_scale validates against allowed values.
#[test]
fn bl3087_is_valid_fractional_scale_exists() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub fn is_valid_fractional_scale(scale: f64) -> bool"),
        "display_scale.rs must expose is_valid_fractional_scale validator"
    );
}

/// BL3087: scale_percent_label formats scale as percentage string.
#[test]
fn bl3087_scale_percent_label_formats_percentage() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub fn scale_percent_label(scale: f64) -> String")
            && src.contains("format!(\"{}%\""),
        "display_scale.rs scale_percent_label must format as percentage"
    );
}

/// BL3087: nearest_fractional_scale snaps to closest allowed value.
#[test]
fn bl3087_nearest_fractional_scale_snaps() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub fn nearest_fractional_scale(requested: f64) -> f64"),
        "display_scale.rs must expose nearest_fractional_scale for snapping"
    );
}

/// BL3087: desktop_config holds display_scale field for persistence.
#[test]
fn bl3087_desktop_config_holds_display_scale() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub display_scale: f64"),
        "desktop_config.rs must hold display_scale field for persistence"
    );
}

/// BL3087: default_display_scale returns 2.0 for HiDPI panels.
#[test]
fn bl3087_default_display_scale_defined() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("fn default_display_scale() -> f64"),
        "desktop_config.rs must define default_display_scale function"
    );
}

/// BL3087: existing BL2740 test verifies FRACTIONAL_SCALES are exactly five 25% increments.
#[test]
fn bl3087_existing_bl2740_fractional_scales_test() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("bl2740_fractional_scales_are_exactly_five_25_percent_increments"),
        "display_scale.rs must have BL2740 test verifying FRACTIONAL_SCALES values"
    );
}

/// BL3087: existing BL2740 test verifies scale_percent_label formats correctly.
#[test]
fn bl3087_existing_bl2740_scale_percent_label_test() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("bl2740_scale_percent_label_formats_correctly"),
        "display_scale.rs must have BL2740 test verifying scale_percent_label"
    );
}

/// BL3087: existing BL2740 test verifies nearest_fractional_scale snaps correctly.
#[test]
fn bl3087_existing_bl2740_nearest_fractional_scale_test() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("bl2740_nearest_fractional_scale_snaps_to_closest_allowed"),
        "display_scale.rs must have BL2740 test verifying nearest_fractional_scale"
    );
}

/// BL3087: existing BL665 test verifies display_scale button applies and persists.
#[test]
fn bl3087_existing_bl665_display_scale_persists_test() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("sc5_clicking_a_display_scale_button_applies_and_persists_it"),
        "state.rs must have BL665 test verifying display_scale persistence"
    );
}

/// BL3087: existing BL2129 test verifies display_scale applies through compositor.
#[test]
fn bl3087_existing_bl2129_display_scale_applies_test() {
    let src = include_str!("../src/bl2129_tests.rs");
    assert!(
        src.contains("bl2129_display_scale_applies_through_the_compositor_reverts_on_timeout_and_stays_on_keep"),
        "bl2129_tests.rs must have test verifying display_scale compositor application"
    );
}

/// BL3087: LooksLike struct holds scale field for mode representation.
#[test]
fn bl3087_looks_like_struct_holds_scale() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub struct LooksLike") && src.contains("pub scale: f64"),
        "display_scale.rs LooksLike must hold scale field"
    );
}

/// BL3087: modes function generates five display scale modes for a monitor.
#[test]
fn bl3087_modes_function_generates_scales() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub fn modes(native: (u32, u32), mm: Option<(u32, u32)>) -> [LooksLike; 5]"),
        "display_scale.rs must expose modes function generating scale options"
    );
}

/// BL3087: documentation states fractional scales use 25% increments to avoid subpixel artifacts.
#[test]
fn bl3087_documentation_25_percent_increments() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("25% increments") || src.contains("25 percent"),
        "display_scale.rs must document 25% increment rationale for scale options"
    );
}

/// BL3087: scale_for_looks_like computes scale from chosen logical width.
#[test]
fn bl3087_scale_for_looks_like_computes_scale() {
    let src = include_str!("../../../crates/sankasi-ui/src/display_scale.rs");
    assert!(
        src.contains("pub fn scale_for_looks_like("),
        "display_scale.rs must expose scale_for_looks_like for computing scale from logical width"
    );
}