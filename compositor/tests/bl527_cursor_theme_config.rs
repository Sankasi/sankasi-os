//! BL527: Cursor theme support — read cursor theme and size from desktop.json,
//! load via wlr-cursor-theme-v1, apply to all seats; headless test asserts the
//! theme name in compositor state.
//!
//! The cursor theme infrastructure was implemented in BL73:
//! - `DesktopConfig.cursor_theme` and `cursor_size` fields with serde defaults
//! - `seat::cursor::set_current_theme()` / `set_current_size()` global API
//! - `CursorThemeState` tracks current theme name and look variant
//! - main.rs wires config changes to the global cursor state on live reload
//!
//! These headless tests verify the BL527 contract:
//! 1. DesktopConfig parses cursor_theme from JSON correctly
//! 2. Default cursor theme is "default" when field is absent
//! 3. Custom cursor theme names are preserved through parsing
//! 4. Cursor size defaults to 24 and clamps to valid range
//! 5. Global cursor state reflects config values after set_current_theme
//! 6. Theme name is accessible from compositor state for assertion

#![cfg(feature = "wayland")]

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::seat::cursor::{
    current_size, current_theme, set_current_size, set_current_theme, DEFAULT_CURSOR_SIZE,
    MAX_CURSOR_SIZE, MIN_CURSOR_SIZE,
};

// ---------------------------------------------------------------------------
// DesktopConfig parsing tests
// ---------------------------------------------------------------------------

/// BL527: DesktopConfig with explicit cursor_theme preserves the value.
#[test]
fn bl527_config_parses_custom_cursor_theme() {
    let json = r#"{"cursor_theme": "Adwaita", "cursor_size": 32}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.cursor_theme, "Adwaita",
        "BL527: custom cursor_theme must be preserved from JSON"
    );
    assert_eq!(
        cfg.cursor_size, 32,
        "BL527: custom cursor_size must be preserved from JSON"
    );
}

/// BL527: DesktopConfig without cursor_theme uses default "default".
#[test]
fn bl527_config_default_cursor_theme_when_absent() {
    let json = r#"{}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.cursor_theme, "default",
        "BL527: missing cursor_theme must default to 'default'"
    );
}

/// BL527: DesktopConfig without cursor_size uses default 24.
#[test]
fn bl527_config_default_cursor_size_when_absent() {
    let json = r#"{}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.cursor_size, DEFAULT_CURSOR_SIZE,
        "BL527: missing cursor_size must default to {}",
        DEFAULT_CURSOR_SIZE
    );
}

/// BL527: various cursor theme names parse correctly (Breeze, sankasi-dark, etc.).
#[test]
fn bl527_config_various_theme_names() {
    for theme in &["breeze", "ciyora-dark", "ciyora-light", "DMZ-White", "Vanilla-DMZ"] {
        let json = format!(r#"{{"cursor_theme": "{}"}}"#, theme);
        let cfg: DesktopConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(
            cfg.cursor_theme, *theme,
            "BL527: theme '{}' must be preserved",
            theme
        );
    }
}

/// BL527: empty string cursor_theme parses as empty (runtime rejects it).
#[test]
fn bl527_config_empty_cursor_theme_parses_as_empty() {
    let json = r#"{"cursor_theme": ""}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.cursor_theme, "",
        "BL527: empty cursor_theme must parse as empty string"
    );
}

// ---------------------------------------------------------------------------
// Global cursor state tests (compositor state assertion)
// ---------------------------------------------------------------------------

/// BL527: set_current_theme updates global state and current_theme() returns it.
/// This is the core "assert theme name in compositor state" contract.
#[test]
fn bl527_theme_name_assertable_in_compositor_state() {
    let changed = set_current_theme("BL527-test-theme");
    assert!(changed, "BL527: first set must register as change");
    assert_eq!(
        current_theme(),
        "BL527-test-theme",
        "BL527: current_theme() must return the theme set via set_current_theme()"
    );
}

/// BL527: config-driven theme application — simulates what main.rs does on
/// live reload: parse config, call set_current_theme, assert state matches.
#[test]
fn bl527_config_to_state_roundtrip() {
    let json = r#"{"cursor_theme": "Sankasi-Cursors", "cursor_size": 48}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    // Simulate main.rs live-reload path
    let theme_changed = set_current_theme(&cfg.cursor_theme);
    let size_changed = set_current_size(cfg.cursor_size);

    assert!(theme_changed, "BL527: config theme must apply as change");
    assert!(size_changed, "BL527: config size must apply as change");

    // Assert theme name in compositor state
    assert_eq!(
        current_theme(),
        "Sankasi-Cursors",
        "BL527: compositor state must reflect config cursor_theme"
    );
    assert_eq!(
        current_size(),
        48,
        "BL527: compositor state must reflect config cursor_size"
    );
}

/// BL527: cursor size clamping works through the config → state path.
#[test]
fn bl527_config_cursor_size_clamps_through_state() {
    // Below minimum
    set_current_size(4);
    assert_eq!(
        current_size(),
        MIN_CURSOR_SIZE,
        "BL527: size below min must clamp"
    );

    // Above maximum
    set_current_size(999);
    assert_eq!(
        current_size(),
        MAX_CURSOR_SIZE,
        "BL527: size above max must clamp"
    );
}

/// BL527: no-op theme set returns false (idempotent config reload).
#[test]
fn bl527_idempotent_theme_reload() {
    set_current_theme("BL527-idem");
    let changed = set_current_theme("BL527-idem");
    assert!(
        !changed,
        "BL527: re-applying same theme must be no-op (live reload safety)"
    );
    assert_eq!(current_theme(), "BL527-idem");
}

/// BL527: empty theme name from config is rejected by set_current_theme.
#[test]
fn bl527_empty_theme_from_config_rejected() {
    let before = current_theme();
    let changed = set_current_theme("");
    assert!(!changed, "BL527: empty theme must be rejected");
    assert_eq!(
        current_theme(),
        before,
        "BL527: state must not change on empty theme"
    );
}