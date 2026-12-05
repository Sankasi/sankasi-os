//! BL3403: all shipped apps use 28 px title bar height per look-and-feel.md §3.
//! The SSD constants are the single source of truth; unified-titlebar apps inherit
//! them via the toolkit's `Buttons { row_height: 28 }` default. No app can override
//! the compositor-drawn chrome dimensions without forking the SSD module.

use super::{MACOS_BTN_DIAMETER, MACOS_BTN_GAP, MACOS_BTN_STEP, TITLEBAR_HEIGHT};

/// BL3403: SSD title bar height is exactly 28 logical px (look-and-feel.md §3).
#[test]
fn bl3403_titlebar_height_is_28px() {
    assert_eq!(TITLEBAR_HEIGHT, 28, "BL3403: TITLEBAR_HEIGHT must be 28 px per look-and-feel.md §3");
}

/// BL3403: traffic-light buttons are 12×12 px (look-and-feel.md §3.1).
#[test]
fn bl3403_button_diameter_is_12px() {
    assert_eq!(MACOS_BTN_DIAMETER, 12, "BL3403: button diameter must be 12 px per look-and-feel.md §3.1");
}

/// BL3403: centre-to-centre button spacing is 28 px (12 px disc + 16 px gap).
#[test]
fn bl3403_button_centre_to_centre_is_28px() {
    assert_eq!(MACOS_BTN_STEP, 28, "BL3403: centre-to-centre must be 28 px per look-and-feel.md §3.1");
    assert_eq!(MACOS_BTN_DIAMETER + MACOS_BTN_GAP, MACOS_BTN_STEP,
        "BL3403: step must equal diameter + gap ({} + {} = {})",
        MACOS_BTN_DIAMETER, MACOS_BTN_GAP, MACOS_BTN_STEP);
}

/// BL3403: visible gap between 12 px discs is 16 px so centres land at 28 px intervals.
#[test]
fn bl3403_button_visible_gap_is_16px() {
    assert_eq!(MACOS_BTN_GAP, 16, "BL3403: visible gap must be 16 px per look-and-feel.md §3.1");
}

/// BL3403: toolkit Buttons default row_height matches SSD TITLEBAR_HEIGHT so unified
/// titlebar apps cannot diverge from the compositor's chrome height.
#[test]
fn bl3403_toolkit_buttons_default_row_height_matches_ssd() {
    let buttons = sankasi_toolkit::titlebar::Buttons::default();
    assert_eq!(buttons.row_height, TITLEBAR_HEIGHT,
        "BL3403: toolkit Buttons::default().row_height ({}) must equal SSD TITLEBAR_HEIGHT ({})",
        buttons.row_height, TITLEBAR_HEIGHT);
}