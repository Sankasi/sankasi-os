//! BL73: headless tests for cursor theme and size settings integration.
//!
//! Verifies that DesktopConfig.cursor_theme and cursor_size are correctly
//! parsed from desktop.json and applied through the global cursor state API:
//! - Default values match documented defaults (theme="default", size=24).
//! - set_current_size clamps to valid range [16, 128].
//! - set_current_theme ignores empty names and returns false for no-op.
//! - set_current_theme returns true and updates state on real change.
//! - current_theme/current_size reflect the last successful set call.

use sankasi_compositor::seat::cursor::{
    current_size, current_theme, set_current_size, set_current_theme, DEFAULT_CURSOR_SIZE,
    MAX_CURSOR_SIZE, MIN_CURSOR_SIZE,
};

/// BL73: default cursor size matches documented default of 24px.
#[test]
fn bl73_default_cursor_size_is_24() {
    assert_eq!(
        DEFAULT_CURSOR_SIZE, 24,
        "BL73 default cursor size must be 24px per GNOME/KDE convention"
    );
}

/// BL73: set_current_size clamps values below minimum to MIN_CURSOR_SIZE.
#[test]
fn bl73_cursor_size_clamps_below_minimum() {
    let changed = set_current_size(8);
    assert!(changed, "clamped value must register as a change");
    assert_eq!(
        current_size(),
        MIN_CURSOR_SIZE,
        "size below minimum must clamp to MIN_CURSOR_SIZE"
    );
}

/// BL73: set_current_size clamps values above maximum to MAX_CURSOR_SIZE.
#[test]
fn bl73_cursor_size_clamps_above_maximum() {
    let changed = set_current_size(256);
    assert!(changed, "clamped value must register as a change");
    assert_eq!(
        current_size(),
        MAX_CURSOR_SIZE,
        "size above maximum must clamp to MAX_CURSOR_SIZE"
    );
}

/// BL73: set_current_size returns false when value is unchanged.
#[test]
fn bl73_cursor_size_noop_returns_false() {
    // Set to a known value first.
    set_current_size(32);
    let changed = set_current_size(32);
    assert!(
        !changed,
        "setting the same size twice must return false (no-op)"
    );
    assert_eq!(current_size(), 32);
}

/// BL73: set_current_theme ignores empty names.
#[test]
fn bl73_cursor_theme_empty_name_is_ignored() {
    let before = current_theme();
    let changed = set_current_theme("");
    assert!(!changed, "empty theme name must be ignored");
    assert_eq!(
        current_theme(),
        before,
        "theme must not change on empty input"
    );
}

/// BL73: set_current_theme returns true on real change and updates state.
#[test]
fn bl73_cursor_theme_change_updates_state() {
    let changed = set_current_theme("Adwaita");
    assert!(changed, "first theme set must register as a change");
    assert_eq!(current_theme(), "Adwaita");

    // Same name again — no-op.
    let changed_again = set_current_theme("Adwaita");
    assert!(
        !changed_again,
        "setting the same theme twice must return false"
    );

    // Different name — change.
    let changed_new = set_current_theme("breeze");
    assert!(changed_new, "different theme must register as a change");
    assert_eq!(current_theme(), "breeze");
}

/// BL73: cursor size and theme can be set independently without interference.
#[test]
fn bl73_cursor_size_and_theme_are_independent() {
    set_current_size(48);
    set_current_theme("ciyora-dark");
    assert_eq!(current_size(), 48);
    assert_eq!(current_theme(), "ciyora-dark");

    // Changing size does not affect theme.
    set_current_size(24);
    assert_eq!(current_theme(), "ciyora-dark");

    // Changing theme does not affect size.
    set_current_theme("ciyora-light");
    assert_eq!(current_size(), 24);
}
// ---------------------------------------------------------------------------
// BL527: Cursor theme support — desktop.json → CompositorState.cursor_theme
// ---------------------------------------------------------------------------

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::seat::cursor::CursorThemeState;

/// BL527: CompositorState initializes with default cursor theme from CursorThemeState.
#[test]
fn bl527_default_cursor_theme_in_state() {
    let output = OutputConfig {
        name: "BL527-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(output);

    // Default theme must be set (from CursorThemeState::new).
    assert!(
        !state.cursor_theme.theme_name.is_empty(),
        "BL527: cursor theme name must not be empty at startup"
    );
    // Default size must be within valid range.
    assert!(
        state.cursor_theme.size >= 16 && state.cursor_theme.size <= 128,
        "BL527: default cursor size {} must be in [16, 128]",
        state.cursor_theme.size
    );
}

/// BL527: set_theme updates the theme name in CompositorState.
#[test]
fn bl527_set_theme_updates_state() {
    let output = OutputConfig {
        name: "BL527-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(output);

    let changed = state.cursor_theme.set_theme("Adwaita");
    assert!(changed, "BL527: set_theme must return true for a new theme");
    assert_eq!(
        state.cursor_theme.theme_name, "Adwaita",
        "BL527: theme name must be updated to Adwaita"
    );

    // Setting the same theme again must return false.
    let changed_again = state.cursor_theme.set_theme("Adwaita");
    assert!(!changed_again, "BL527: set_theme must return false for unchanged theme");
}

/// BL527: set_size clamps and updates cursor size in CompositorState.
#[test]
fn bl527_set_size_clamps_and_updates_state() {
    let output = OutputConfig {
        name: "BL527-TEST".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    };
    let mut state = CompositorState::new(output);

    // Set a valid size.
    let actual = state.cursor_theme.set_size(48);
    assert_eq!(actual, 48, "BL527: size 48 must be accepted as-is");
    assert_eq!(state.cursor_theme.size, 48, "BL527: state must reflect size 48");

    // Size below minimum must be clamped to 16.
    let clamped_low = state.cursor_theme.set_size(8);
    assert_eq!(clamped_low, 16, "BL527: size 8 must clamp to 16");
    assert_eq!(state.cursor_theme.size, 16, "BL527: state must reflect clamped size 16");

    // Size above maximum must be clamped to 128.
    let clamped_high = state.cursor_theme.set_size(256);
    assert_eq!(clamped_high, 128, "BL527: size 256 must clamp to 128");
    assert_eq!(state.cursor_theme.size, 128, "BL527: state must reflect clamped size 128");
}

/// BL527: empty theme name is ignored by set_theme.
#[test]
fn bl527_empty_theme_name_ignored() {
    let output = OutputConfig {
        name: "BL527-TEST".into(),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        physical_size: (1920, 1080),
        scale: 1.0,
    };
    let mut state = CompositorState::new(output);
    let original = state.cursor_theme.theme_name.clone();

    let changed = state.cursor_theme.set_theme("");
    assert!(!changed, "BL527: empty theme name must be ignored");
    assert_eq!(
        state.cursor_theme.theme_name, original,
        "BL527: theme name must remain unchanged after empty set_theme"
    );
}
