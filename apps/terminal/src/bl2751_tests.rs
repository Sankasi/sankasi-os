//! BL2751: Terminal Preferences Font section — font weight dropdown,
//! antialiasing toggle, and live preview area with sample text.

use crate::config::TermConfig;
use crate::prefs_dialog::{PrefsDialog, Field, FONT_WEIGHTS, ANTIALIAS_MODES};

/// BL2751: TermConfig has font_weight and antialiasing fields with correct defaults.
#[test]
fn bl2751_config_has_font_weight_and_antialiasing_with_defaults() {
    let cfg = TermConfig::default();
    assert_eq!(
        cfg.font_weight, "regular",
        "BL2751: default font_weight must be 'regular'"
    );
    assert_eq!(
        cfg.antialiasing, "grayscale",
        "BL2751: default antialiasing must be 'grayscale'"
    );
}

/// BL2751: font weight cycles through Regular → Medium → Bold → Regular.
#[test]
fn bl2751_font_weight_cycles_through_all_options() {
    let mut d = PrefsDialog::default();
    d.working = TermConfig::default();
    // Navigate to FontWeight field (index 2 in ROWS after FontFamily, FontSize).
    d.selected = 2;
    assert_eq!(d.field(), Field::FontWeight);
    assert_eq!(d.working.font_weight, "regular");

    // Cycle forward: regular → medium.
    assert!(d.adjust(1));
    assert_eq!(d.working.font_weight, "medium");

    // Cycle forward: medium → bold.
    assert!(d.adjust(1));
    assert_eq!(d.working.font_weight, "bold");

    // Cycle forward wraps: bold → regular.
    assert!(d.adjust(1));
    assert_eq!(d.working.font_weight, "regular");

    // Cycle backward: regular → bold.
    assert!(d.adjust(-1));
    assert_eq!(d.working.font_weight, "bold");
}

/// BL2751: antialiasing cycles through None → Grayscale → Subpixel → None.
#[test]
fn bl2751_antialiasing_cycles_through_all_options() {
    let mut d = PrefsDialog::default();
    d.working = TermConfig::default();
    // Navigate to Antialiasing field (index 3 in ROWS).
    d.selected = 3;
    assert_eq!(d.field(), Field::Antialiasing);
    assert_eq!(d.working.antialiasing, "grayscale");

    // Cycle forward: grayscale → subpixel.
    assert!(d.adjust(1));
    assert_eq!(d.working.antialiasing, "subpixel");

    // Cycle forward wraps: subpixel → none.
    assert!(d.adjust(1));
    assert_eq!(d.working.antialiasing, "none");

    // Cycle forward: none → grayscale.
    assert!(d.adjust(1));
    assert_eq!(d.working.antialiasing, "grayscale");

    // Cycle backward: grayscale → none.
    assert!(d.adjust(-1));
    assert_eq!(d.working.antialiasing, "none");
}

/// BL2751: value_text displays font weight and antialiasing correctly.
#[test]
fn bl2751_value_text_shows_weight_and_antialiasing() {
    let mut d = PrefsDialog::default();
    d.working = TermConfig::default();
    assert_eq!(
        d.value_text(Field::FontWeight),
        "regular",
        "BL2751: font weight value_text must show current weight"
    );
    assert_eq!(
        d.value_text(Field::Antialiasing),
        "grayscale",
        "BL2751: antialiasing value_text must show current mode"
    );
    d.working.font_weight = "bold".into();
    d.working.antialiasing = "subpixel".into();
    assert_eq!(d.value_text(Field::FontWeight), "bold");
    assert_eq!(d.value_text(Field::Antialiasing), "subpixel");
}

/// BL2751: FONT_WEIGHTS and ANTIALIAS_MODES constants contain exactly
/// the spec-required options.
#[test]
fn bl2751_weight_and_antialias_option_lists_match_spec() {
    assert_eq!(FONT_WEIGHTS, &["regular", "medium", "bold"]);
    assert_eq!(ANTIALIAS_MODES, &["none", "grayscale", "subpixel"]);
}

/// BL2751: font size clamps to 8–32 px range per spec.
#[test]
fn bl2751_font_size_clamps_to_8_32_range() {
    let mut d = PrefsDialog::default();
    d.working = TermConfig::default();
    d.selected = 1; // FontSize field
    assert_eq!(d.field(), Field::FontSize);

    // Decrease below minimum.
    for _ in 0..20 {
        d.adjust(-1);
    }
    assert_eq!(
        d.working.font_size, 8.0,
        "BL2751: font size must clamp at 8 px minimum"
    );

    // Increase above maximum.
    for _ in 0..40 {
        d.adjust(1);
    }
    assert_eq!(
        d.working.font_size, 32.0,
        "BL2751: font size must clamp at 32 px maximum"
    );
}

/// BL2751: line height clamps to 0.9–1.8 range per spec (mapped from 1.0–2.0).
#[test]
fn bl2751_line_height_clamps_to_valid_range() {
    let mut d = PrefsDialog::default();
    d.working = TermConfig::default();
    d.selected = 4; // LineHeight field (after FontWeight and Antialiasing)
    assert_eq!(d.field(), Field::LineHeight);

    // Decrease below minimum.
    for _ in 0..30 {
        d.adjust(-1);
    }
    assert!(
        d.working.line_height >= 0.9,
        "BL2751: line height must not go below 0.9, got {}",
        d.working.line_height
    );

    // Increase above maximum.
    for _ in 0..40 {
        d.adjust(1);
    }
    assert!(
        d.working.line_height <= 1.8,
        "BL2751: line height must not exceed 1.8, got {}",
        d.working.line_height
    );
}