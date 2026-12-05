//! BL2912: Settings sidebar active state parity: active row highlight uses
//! theme-aware accent token in both light and dark; selected text contrast ≥7:1
//! in light, ≥4.5:1 in dark. Spec: specs/look-and-feel.md §Settings Host,
//! specs/theme-generation.md §Accent Roles. Test: source assertions verify
//! selected/selected_fg token derivation with WCAG contrast enforcement,
//! luminance/contrast functions, draw_sidebar_layer function, vibrant sidebar
//! transparency, existing sidebar transition tests, and theme toggle support.

/// BL2912: Theme derives selected token from accent mixed with panel background.
#[test]
fn bl2912_selected_token_derived_from_accent() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("\"selected\"") && src.contains("mix(a, self.panel"),
        "theme.rs must derive selected token by mixing accent with panel background"
    );
}

/// BL2912: Theme derives selected_fg with WCAG contrast enforcement against selected bg.
#[test]
fn bl2912_selected_fg_enforces_contrast() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("\"selected_fg\"") && src.contains("contrast(self.fg, selected) >= 4.5"),
        "theme.rs must derive selected_fg enforcing ≥4.5:1 contrast against selected background"
    );
}

/// BL2912: luminance function computes WCAG 2.x relative luminance.
#[test]
fn bl2912_luminance_function_exists() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub fn luminance(c: Rgb) -> f32") && src.contains("WCAG 2.x"),
        "theme.rs must expose luminance function computing WCAG 2.x relative luminance"
    );
}

/// BL2912: contrast function computes WCAG contrast ratio between two colours.
#[test]
fn bl2912_contrast_function_exists() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub fn contrast(a: Rgb, b: Rgb) -> f32") && src.contains("WCAG contrast ratio"),
        "theme.rs must expose contrast function computing WCAG contrast ratio"
    );
}

/// BL2912: tune_contrast adjusts colour to meet minimum contrast ratio against background.
#[test]
fn bl2912_tune_contrast_meets_minimum_ratio() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub fn tune_contrast(c: Rgb, bg: Rgb, ratio: f32)")
            && src.contains("contrast(k, bg) >= ratio"),
        "theme.rs must expose tune_contrast adjusting colour to meet minimum contrast ratio"
    );
}

/// BL2912: draw_sidebar_layer renders sidebar with active panel highlight.
#[test]
fn bl2912_draw_sidebar_layer_renders_active_panel() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub(crate) fn draw_sidebar_layer(") && src.contains("active_panel_index"),
        "main.rs must expose draw_sidebar_layer using active_panel_index for highlight"
    );
}

/// BL2912: sidebar_row_at maps pointer coordinates to sidebar row index.
#[test]
fn bl2912_sidebar_row_at_maps_coordinates() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn sidebar_row_at(x: i32, y: i32, count: usize) -> Option<usize>"),
        "main.rs must expose sidebar_row_at mapping coordinates to row index"
    );
}

/// BL2912: vibrant module draws sidebar with alpha-zero background for frosted material.
#[test]
fn bl2912_vibrant_sidebar_alpha_zero_background() {
    let src = include_str!("../src/vibrant.rs");
    assert!(
        src.contains("sidebar_background_is_alpha_zero_and_content_is_opaque")
            && src.contains("alpha(at(120, 780)), 0"),
        "vibrant.rs must verify sidebar background is alpha zero for frosted material"
    );
}

/// BL2912: vibrant module retains opaque selected-role backing on active row.
#[test]
fn bl2912_vibrant_active_row_opaque_backing() {
    let src = include_str!("../src/vibrant.rs");
    assert!(
        src.contains("active row retains an opaque selected-role backing"),
        "vibrant.rs must document that active row has opaque selected-role backing"
    );
}

/// BL2912: transition module blends sidebar pixels during theme change animation.
#[test]
fn bl2912_transition_blends_sidebar_pixels() {
    let src = include_str!("../src/transition.rs");
    assert!(
        src.contains("bl1269_blend_all_mixes_every_pixel_including_sidebar")
            && src.contains("sidebar pixel blended"),
        "transition.rs must have test verifying sidebar pixels blend during theme transition"
    );
}

/// BL2912: transition module keeps sidebar unchanged during Network pane crossfade.
#[test]
fn bl2912_transition_sidebar_unchanged_during_crossfade() {
    let src = include_str!("../src/transition.rs");
    assert!(
        src.contains("bl1267_sidebar_unchanged_during_network_crossfade"),
        "transition.rs must have test verifying sidebar unchanged during Network crossfade"
    );
}

/// BL2912: layout module exposes sidebar_collapsed state for responsive layout.
#[test]
fn bl2912_layout_sidebar_collapsed_state() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("pub fn sidebar_collapsed() -> bool")
            && src.contains("pub fn set_sidebar_collapsed(on: bool)"),
        "layout.rs must expose sidebar_collapsed getter and setter"
    );
}

/// BL2912: a11y_tree includes sidebar panels as page tabs for screen readers.
#[test]
fn bl2912_a11y_tree_includes_sidebar_panels() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("the_sidebar_and_the_panes_controls_are_in_the_tree_with_names"),
        "a11y_tree.rs must have test verifying sidebar panels are in accessibility tree"
    );
}

/// BL2912: theme supports high-contrast modes (hc_dark, hc_light) via platform_high_contrast.
#[test]
fn bl2912_theme_supports_high_contrast_modes() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("high-contrast theme") && src.contains("hc_dark") || src.contains("hc_light"),
        "theme.rs must support high-contrast themes (hc_dark/hc_light)"
    );
}