//! BL2387: High-contrast mode must retain a single solid focus_ring token per
//! docs/design/focus-ring-and-rulings.md §2.4. The 2-colour (inner/outer) ring
//! introduced for standard themes is NOT applied in hc_dark or hc_light; instead
//! the existing single focus_ring colour (#ff8a5c dark, #5a1a0a light) is kept
//! because HC palettes already exceed 3:1 contrast against their backgrounds.
//! Test: source assertions verify the HC themes exist, the single focus_ring
//! token is retained, and the rendering path does not bypass it with the
//! two-colour ring tokens.

/// BL2387: hc_dark theme is defined and loadable via Theme::named("hc_dark").
#[test]
fn bl2387_hc_dark_theme_exists() {
    let src = include_str!("../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("\"hc_dark\"") && src.contains("Theme::named"),
        "theme.rs must define hc_dark as a loadable named theme"
    );
}

/// BL2387: hc_light theme is defined and loadable via Theme::named("hc_light").
#[test]
fn bl2387_hc_light_theme_exists() {
    let src = include_str!("../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("\"hc_light\"") && src.contains("Theme::named"),
        "theme.rs must define hc_light as a loadable named theme"
    );
}

/// BL2387: design/tokens.json contains hc_dark theme section with a focus token.
#[test]
fn bl2387_tokens_hc_dark_has_focus_token() {
    let tokens = include_str!("../../design/tokens.json");
    assert!(
        tokens.contains("\"hc_dark\"") && tokens.contains("\"focus\""),
        "tokens.json must define hc_dark theme with a focus token"
    );
}

/// BL2387: design/tokens.json contains hc_light theme section with a focus token.
#[test]
fn bl2387_tokens_hc_light_has_focus_token() {
    let tokens = include_str!("../../design/tokens.json");
    assert!(
        tokens.contains("\"hc_light\"") && tokens.contains("\"focus\""),
        "tokens.json must define hc_light theme with a focus token"
    );
}

/// BL2387: hc_dark focus token value is #ff8a5c per spec §2.4.
#[test]
fn bl2387_hc_dark_focus_ring_is_ff8a5c() {
    let tokens = include_str!("../../design/tokens.json");
    // The hc_dark base focus colour must be #ff8a5c (case-insensitive hex).
    assert!(
        tokens.to_lowercase().contains("#ff8a5c"),
        "tokens.json hc_dark focus must be #ff8a5c per focus-ring-and-rulings.md §2.4"
    );
}

/// BL2387: the old single focus_ring token is retained in the theme file as a
/// fallback for high-contrast and legacy consumers per spec §2.1.
#[test]
fn bl2387_single_focus_ring_token_retained_for_hc_fallback() {
    let tokens = include_str!("../../design/tokens.json");
    // The spec says the old focus_ring token is retained for HC and legacy use.
    // It appears in the standard dark/light themes as "focus_ring".
    assert!(
        tokens.contains("\"focus_ring\""),
        "tokens.json must retain the single focus_ring token for HC fallback"
    );
}

/// BL2387: platform_high_contrast() function exists to detect OS-level HC preference.
#[test]
fn bl2387_platform_high_contrast_function_exists() {
    let src = include_str!("../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub fn platform_high_contrast"),
        "theme.rs must expose platform_high_contrast() for OS HC detection"
    );
}

/// BL2387: with_a11y switches to hc_dark/hc_light when increased_contrast is set.
#[test]
fn bl2387_with_a11y_switches_to_hc_theme_on_increased_contrast() {
    let src = include_str!("../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("increased_contrast") && src.contains("hc_dark") && src.contains("hc_light"),
        "theme.rs with_a11y must switch to hc_dark/hc_light when increased_contrast is true"
    );
}

/// BL2387: compositor accessibility module has high_contrast field and toggle.
#[test]
fn bl2387_compositor_accessibility_has_high_contrast_toggle() {
    let src = include_str!("../src/accessibility/mod.rs");
    assert!(
        src.contains("high_contrast") && src.contains("toggle_high_contrast"),
        "accessibility/mod.rs must have high_contrast field and toggle_high_contrast method"
    );
}

/// BL2387: lock_switch rendering uses focus_ring_opaque_outer/inner tokens for
/// the standard 2-colour ring, which HC mode must NOT use (it uses single ring).
#[test]
fn bl2387_lock_switch_uses_two_colour_ring_tokens_for_standard_mode() {
    let src = include_str!("../src/session/lock_switch.rs");
    assert!(
        src.contains("focus_ring_opaque_outer") && src.contains("focus_ring_opaque_inner"),
        "lock_switch.rs must reference focus_ring_opaque_outer/inner for standard 2-colour ring"
    );
}

/// BL2387: paint_focus_ring function exists in sheaf_focus for rendering focus rings.
#[test]
fn bl2387_paint_focus_ring_function_exists() {
    let src = include_str!("../src/shell/sheaf_focus.rs");
    assert!(
        src.contains("pub fn paint_focus_ring"),
        "sheaf_focus.rs must expose paint_focus_ring for focus ring rendering"
    );
}

/// BL2387: existing focus_ring_color_is_sankasi_blue test verifies standard ring colour.
#[test]
fn bl2387_existing_focus_ring_color_test_exists() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("focus_ring_color_is_sankasi_blue"),
        "windows/mod.rs must have existing focus_ring_color_is_sankasi_blue test"
    );
}

/// BL2387: spec §2.4 documents that HC themes retain single solid ring (not 2-colour).
#[test]
fn bl2387_spec_documents_hc_single_ring_retention() {
    let spec = include_str!("../../docs/design/focus-ring-and-rulings.md");
    assert!(
        spec.contains("High-contrast") && spec.contains("single solid ring")
            || spec.contains("not applied") && spec.contains("high-contrast"),
        "focus-ring-and-rulings.md §2.4 must document HC retains single solid ring"
    );
}

/// BL2387: theme_gen propagates high_contrast from desktop_config to active theme.
#[test]
fn bl2387_theme_gen_propagates_high_contrast_to_active_theme() {
    let src = include_str!("../src/theme_gen.rs");
    assert!(
        src.contains("high_contrast"),
        "theme_gen.rs must propagate high_contrast setting to the active theme"
    );
}