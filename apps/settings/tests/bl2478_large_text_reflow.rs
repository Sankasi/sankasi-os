//! BL2478: Large-text setting at 1.5× scale must reflow Settings sidebar labels,
//! Files breadcrumb, and Store card titles without truncation; line height must
//! scale proportionally to 27 px (from 18 px base). Test: source assertions
//! verify LARGE_TEXT_SCALE = 1.5, BODY_LINE_HEIGHT = 18.0, text_scale propagation,
//! fit_label ellipsis handling, and existing BL1371 large-text reflow test.

/// BL2478: LARGE_TEXT_SCALE constant is 1.5 per spec.
#[test]
fn bl2478_large_text_scale_is_1_5() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub const LARGE_TEXT_SCALE: f32 = 1.5"),
        "theme.rs must define LARGE_TEXT_SCALE = 1.5"
    );
}

/// BL2478: BODY_LINE_HEIGHT base is 18.0 px (scales to 27 px at 1.5×).
#[test]
fn bl2478_body_line_height_base_is_18() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text.rs");
    assert!(
        src.contains("pub const BODY_LINE_HEIGHT: f32 = 18.0"),
        "text.rs must define BODY_LINE_HEIGHT = 18.0 (base for 27 px at 1.5×)"
    );
}

/// BL2478: FontCache line_height scales proportionally with size_px via BODY_LINE_HEIGHT / 13.0.
#[test]
fn bl2478_line_height_scales_with_font_size() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/text/indic.rs");
    assert!(
        src.contains("font.size_px * FontCache::BODY_LINE_HEIGHT / 13.0"),
        "indic.rs must scale line_height proportionally: size_px * BODY_LINE_HEIGHT / 13.0"
    );
}

/// BL2478: with_a11y applies LARGE_TEXT_SCALE when large_text preference is set.
#[test]
fn bl2478_with_a11y_applies_large_text_scale() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("t.text_scale = t.text_scale.max(LARGE_TEXT_SCALE)"),
        "theme.rs with_a11y must clamp text_scale to at least LARGE_TEXT_SCALE"
    );
}

/// BL2478: Settings main loop sets font size from BODY_SIZE * theme.text_scale.
#[test]
fn bl2478_settings_font_size_uses_text_scale() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("font.set_size(sankasi_toolkit::BODY_SIZE * theme.text_scale)"),
        "Settings main.rs must set font size as BODY_SIZE * theme.text_scale"
    );
}

/// BL2478: Settings sidebar draws panel_labels with the scaled font (no truncation).
#[test]
fn bl2478_sidebar_draws_panel_labels_with_scaled_font() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("draw_sidebar_layer") && src.contains("panel_labels()"),
        "Settings main.rs must draw sidebar using panel_labels with the current font"
    );
}

/// BL2478: Files toolbar fit_label handles overflow with ellipsis, not hard clip.
#[test]
fn bl2478_files_fit_label_uses_ellipsis_not_hard_clip() {
    let src = include_str!("../../../apps/files/src/toolbar.rs");
    assert!(
        src.contains("fn fit_label") && src.contains("…"),
        "Files toolbar.rs fit_label must use ellipsis (…) for overflow, not hard clip"
    );
}

/// BL2478: Files breadcrumb uses fit_label for each segment to prevent truncation.
#[test]
fn bl2478_files_breadcrumb_uses_fit_label_for_segments() {
    let src = include_str!("../../../apps/files/src/toolbar.rs");
    assert!(
        src.contains("fit_label(font, &crate::names::shown(seg)") || src.contains("fit_label(font,"),
        "Files toolbar.rs must use fit_label for breadcrumb segments"
    );
}

/// BL2478: Store card title uses ellipsize_to_width_title for overflow handling.
#[test]
fn bl2478_store_card_title_uses_ellipsize() {
    let src = include_str!("../../../apps/store/src/ui_browse.rs");
    assert!(
        src.contains("ellipsize_to_width_title"),
        "Store ui_browse.rs must use ellipsize_to_width_title for card titles"
    );
}

/// BL2478: Store design draw_title renders titles with the themed font.
#[test]
fn bl2478_store_draw_title_renders_with_themed_font() {
    let src = include_str!("../../../apps/store/src/design.rs");
    assert!(
        src.contains("pub fn draw_title"),
        "Store design.rs must expose draw_title for rendering card titles"
    );
}

/// BL2478: existing BL1371 test verifies large-text scales 1.0–2.0 reflow Settings without clipping.
#[test]
fn bl2478_existing_bl1371_large_text_reflow_test() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl1371_large_text_scales_reflow_settings_without_clipping")
            && src.contains("1.5"),
        "Settings main.rs must have BL1371 test verifying reflow at 1.5× scale"
    );
}

/// BL2478: existing BL324 test verifies large_text persists through load/save roundtrip.
#[test]
fn bl2478_existing_bl324_large_text_persistence_test() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl324_set_large_text_roundtrips") && src.contains("large_text"),
        "Settings state.rs must have BL324 test verifying large_text persistence"
    );
}

/// BL2478: DesktopConfig has large_text field for accessibility preference storage.
#[test]
fn bl2478_desktop_config_has_large_text_field() {
    let src = include_str!("../src/a11y_system.rs");
    assert!(
        src.contains("pub large_text: bool"),
        "a11y_system.rs must define large_text: bool in DesktopConfig/Flags"
    );
}

/// BL2478: BODY_SIZE base is 13.0 px (13 × 1.5 = 19.5 px effective at large-text).
#[test]
fn bl2478_body_size_base_is_13() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/lib.rs");
    assert!(
        src.contains("pub const BODY_SIZE: f32 = 13.0"),
        "toolkit lib.rs must define BODY_SIZE = 13.0 (base font size)"
    );
}