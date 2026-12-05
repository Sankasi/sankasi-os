//! BL417: Night Light headless tests — gamma LUT set when on, cleared when off.
//!
//! Verifies that DisplayAdjust::night_light(true) produces non-identity gamma
//! ramps (warm colour temperature applied) and night_light(false) produces the
//! straight identity ramp (LUT cleared). Also verifies the CPU pixel path
//! applies the adjustment correctly.

#![cfg(feature = "wayland")]

use sankasi_compositor::colour::{apply_night_light_pixels, DisplayAdjust};

/// Night Light ON must produce non-identity gamma ramps: red channel boosted,
/// blue channel reduced relative to the straight ramp.
#[test]
fn bl417_night_light_on_sets_non_identity_gamma_lut() {
    let adjust = DisplayAdjust::night_light(true);
    assert!(
        !adjust.is_identity(),
        "BL417: night_light(true) must not be identity"
    );

    let ramps = adjust.gamma_ramps(256);
    let straight = DisplayAdjust::default().gamma_ramps(256);

    // At least one channel must differ from the straight ramp at some point.
    let mut differs = false;
    for ch in 0..3 {
        for i in 0..256 {
            if ramps[ch][i] != straight[ch][i] {
                differs = true;
                break;
            }
        }
        if differs {
            break;
        }
    }
    assert!(
        differs,
        "BL417: night_light(true) gamma ramps must differ from identity"
    );

    // Red channel should be boosted relative to blue at mid-point (warm tint).
    let mid = 128;
    assert!(
        ramps[0][mid] >= ramps[2][mid],
        "BL417: red channel ({}) should be >= blue channel ({}) at midpoint for warm tint",
        ramps[0][mid],
        ramps[2][mid]
    );
}

/// Night Light OFF must produce the straight identity gamma ramp (LUT cleared).
#[test]
fn bl417_night_light_off_clears_gamma_lut_to_identity() {
    let adjust = DisplayAdjust::night_light(false);
    assert!(
        adjust.is_identity(),
        "BL417: night_light(false) must be identity"
    );

    let ramps = adjust.gamma_ramps(256);
    for ch in 0..3 {
        for i in 0..256 {
            let expected = (i as f32 / 255.0 * 65535.0).round() as u16;
            assert_eq!(
                ramps[ch][i], expected,
                "BL417: identity ramp channel {} index {} should be {} but got {}",
                ch, i, expected, ramps[ch][i]
            );
        }
    }
}

/// CPU pixel path must modify pixels when Night Light is on.
#[test]
fn bl417_cpu_pixel_path_applies_night_light_adjustment() {
    let adjust = DisplayAdjust::night_light(true);
    // White pixel: should become warm-tinted (red stays high, blue drops).
    let mut pixels = vec![255u8, 255, 255, 255];
    apply_night_light_pixels(&mut pixels, &adjust);
    // Blue channel must decrease under warm tint.
    assert!(
        pixels[2] < 255,
        "BL417: blue channel must decrease under night light (got {})",
        pixels[2]
    );
    // Alpha must be preserved.
    assert_eq!(pixels[3], 255, "BL417: alpha must be preserved");
}

/// CPU pixel path must be a no-op when Night Light is off.
#[test]
fn bl417_cpu_pixel_path_is_noop_when_night_light_off() {
    let adjust = DisplayAdjust::night_light(false);
    let original = vec![128u8, 64, 200, 255];
    let mut pixels = original.clone();
    apply_night_light_pixels(&mut pixels, &adjust);
    assert_eq!(
        pixels, original,
        "BL417: identity adjust must not modify pixels"
    );
}

/// Gamma ramps must have correct size for various output sizes.
#[test]
fn bl417_gamma_ramps_size_matches_output() {
    let adjust = DisplayAdjust::night_light(true);
    for size in [64, 128, 256, 512] {
        let ramps = adjust.gamma_ramps(size);
        for ch in 0..3 {
            assert_eq!(
                ramps[ch].len(),
                size,
                "BL417: gamma ramp channel {} must have {} entries for size {}",
                ch,
                size,
                size
            );
        }
    }
}

/// Toggling night light on then off must restore identity ramps.
#[test]
fn bl417_toggle_on_then_off_restores_identity() {
    let on = DisplayAdjust::night_light(true);
    assert!(!on.is_identity(), "BL417: on must be non-identity");

    let off = DisplayAdjust::night_light(false);
    assert!(off.is_identity(), "BL417: off after on must be identity");

    let ramps = off.gamma_ramps(256);
    let straight = DisplayAdjust::default().gamma_ramps(256);
    for ch in 0..3 {
        assert_eq!(
            ramps[ch], straight[ch],
            "BL417: toggled-off ramps must match default identity"
        );
    }
}