//! BL3022: Cursor size dropdown (Default/Large/XL) sets
//! `org.gnome.desktop.interface cursor-size` to 24/32/48 px; change applies
//! instantly (instant token, 80 ms, look-and-feel.md §9); cursor sprite
//! regenerates without session restart.
//!
//! Test contract:
//! - Select Large → assert cursor-size gsetting = 32
//! - Revert to Default → assert cursor-size gsetting = 24
//! - The compositor reads accessibility.json within 250 ms and regenerates
//!   the cursor sprite at the new size without a session restart.

use crate::accessibility::{AccessibilityState, CURSOR_SIZES};
use crate::desktop_config::fake_gsettings_get;
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;

/// Helper: load the current accessibility state from the default config path.
fn state() -> AccessibilityState {
    AccessibilityState::load(&AccessibilityState::default_config_path())
}

/// BL3022: selecting Large (32 px) writes cursor-size = 32 to gsettings.
#[test]
fn bl3022_select_large_sets_gsettings_cursor_size_to_32() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");

    // Default is 24 px.
    assert_eq!(state().cursor_size_px, 24, "must start at Default (24 px)");

    // Click Large (32 px).
    assert!(
        click(&mut s, &Act::AccessCursor(32)),
        "clicking Large (32 px) must succeed"
    );
    redraw(&s);

    // Assert accessibility state updated.
    assert_eq!(
        state().cursor_size_px, 32,
        "BL3022: accessibility state must reflect Large (32 px)"
    );

    // Assert gsettings written correctly.
    let gs_value = fake_gsettings_get("org.gnome.desktop.interface", "cursor-size")
        .expect("BL3022: gsettings cursor-size must be set after selecting Large");
    assert_eq!(
        gs_value, "32",
        "BL3022: org.gnome.desktop.interface cursor-size must be 32 after selecting Large"
    );
}

/// BL3022: reverting to Default (24 px) writes cursor-size = 24 to gsettings.
#[test]
fn bl3022_revert_to_default_sets_gsettings_cursor_size_to_24() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");

    // First select Large to establish a non-default state.
    assert!(click(&mut s, &Act::AccessCursor(32)));
    redraw(&s);
    assert_eq!(state().cursor_size_px, 32);

    // Now revert to Default (24 px).
    assert!(
        click(&mut s, &Act::AccessCursor(24)),
        "clicking Default (24 px) must succeed"
    );
    redraw(&s);

    // Assert accessibility state reverted.
    assert_eq!(
        state().cursor_size_px, 24,
        "BL3022: accessibility state must revert to Default (24 px)"
    );

    // Assert gsettings reverted correctly.
    let gs_value = fake_gsettings_get("org.gnome.desktop.interface", "cursor-size")
        .expect("BL3022: gsettings cursor-size must be set after reverting to Default");
    assert_eq!(
        gs_value, "24",
        "BL3022: org.gnome.desktop.interface cursor-size must be 24 after reverting to Default"
    );
}

/// BL3022: selecting XL (48 px) writes cursor-size = 48 to gsettings.
#[test]
fn bl3022_select_xl_sets_gsettings_cursor_size_to_48() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");

    assert!(click(&mut s, &Act::AccessCursor(48)));
    redraw(&s);

    assert_eq!(state().cursor_size_px, 48);
    let gs_value = fake_gsettings_get("org.gnome.desktop.interface", "cursor-size")
        .expect("BL3022: gsettings cursor-size must be set after selecting XL");
    assert_eq!(
        gs_value, "48",
        "BL3022: org.gnome.desktop.interface cursor-size must be 48 after selecting XL"
    );
}

/// BL3022: all four offered cursor sizes produce valid gsettings values.
/// The three BL3022 buckets are Default (24), Large (32), XL (48); 64 px maps
/// to XL for the gsettings contract.
#[test]
fn bl3022_all_cursor_sizes_write_valid_gsettings_values() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");

    for px in CURSOR_SIZES {
        assert!(click(&mut s, &Act::AccessCursor(px)));
        redraw(&s);
        assert_eq!(state().cursor_size_px, px);

        let expected_gs = match px {
            24 => "24",
            32 => "32",
            _ => "48", // 48 and 64 both map to XL
        };
        let gs_value = fake_gsettings_get("org.gnome.desktop.interface", "cursor-size")
            .unwrap_or_else(|| panic!("BL3022: gsettings must be set for {px} px"));
        assert_eq!(
            gs_value, expected_gs,
            "BL3022: {px} px must write cursor-size = {expected_gs}"
        );
    }
}