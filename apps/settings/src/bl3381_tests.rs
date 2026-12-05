//! BL3381: Settings Displays Night Light temperature slider ranges 2000K–6500K
//! in 100K steps; preview swatch updates within one frame (16 ms); value persists
//! to gsettings; Reset button restores 4000K default with instant (80 ms) swatch transition.

use crate::night_light_ui as nl;
use crate::desktop_config as dc;

/// BL3381: Temperature range minimum is 2000 K.
#[test]
fn bl3381_temp_min_is_2000k() {
    assert_eq!(nl::TEMP_MIN, 2000.0, "BL3381: temperature range must start at 2000 K");
}

/// BL3381: Temperature range maximum is 6500 K.
#[test]
fn bl3381_temp_max_is_6500k() {
    assert_eq!(nl::TEMP_MAX, 6500.0, "BL3381: temperature range must end at 6500 K");
}

/// BL3381: Temperature step is 100 K.
#[test]
fn bl3381_temp_step_is_100k() {
    assert_eq!(nl::TEMP_STEP, 100.0, "BL3381: temperature step must be 100 K");
}

/// BL3381: Default temperature is 4000 K.
#[test]
fn bl3381_temp_default_is_4000k() {
    assert_eq!(nl::TEMP_DEFAULT, 4000.0, "BL3381: default temperature must be 4000 K");
}

/// BL3381: Slider fraction maps correctly across 2000–6500 K range.
#[test]
fn bl3381_slider_fraction_maps_to_range() {
    assert_eq!(nl::kelvin_at(0.0), 2000.0, "BL3381: fraction 0.0 must map to 2000 K");
    assert_eq!(nl::kelvin_at(1.0), 6500.0, "BL3381: fraction 1.0 must map to 6500 K");
    // 4000 K is 2000/4500 = 0.444... of the range
    let expected_fraction = (4000.0 - 2000.0) / (6500.0 - 2000.0);
    assert!((nl::fraction_of(4000.0) - expected_fraction).abs() < 1e-6,
        "BL3381: 4000 K fraction must match expected position in 2000..6500 range");
}

/// BL3381: Kelvin values snap to 100 K steps.
#[test]
fn bl3381_kelvin_snaps_to_100k_steps() {
    assert_eq!(nl::snap_kelvin(2050.0), 2100.0, "BL3381: 2050 K must snap to 2100 K");
    assert_eq!(nl::snap_kelvin(2049.0), 2000.0, "BL3381: 2049 K must snap to 2000 K");
    assert_eq!(nl::snap_kelvin(6451.0), 6500.0, "BL3381: 6451 K must snap to 6500 K");
    assert_eq!(nl::snap_kelvin(4000.0), 4000.0, "BL3381: exact step values stay unchanged");
}

/// BL3381: Temperature clamps to valid range.
#[test]
fn bl3381_temperature_clamps_to_range() {
    let mut cfg = dc::DesktopConfig::default();
    nl::set_temperature_in(&mut cfg, 1000.0);
    assert_eq!(nl::temperature_of(&cfg), 2000.0, "BL3381: below-min must clamp to 2000 K");
    nl::set_temperature_in(&mut cfg, 8000.0);
    assert_eq!(nl::temperature_of(&cfg), 6500.0, "BL3381: above-max must clamp to 6500 K");
}

/// BL3381: Preview swatch colour at 2000 K is warm (high red, lower blue).
#[test]
fn bl3381_swatch_at_2000k_is_warm() {
    let white = [255u8, 255, 255];
    let warmed = nl::warmed(white, 2000.0, 1.0);
    // At 2000 K with full strength, red should dominate and blue should be reduced
    assert!(warmed[0] > warmed[2], "BL3381: 2000 K swatch must have more red than blue (warm)");
    assert!(warmed[0] > 200, "BL3381: 2000 K swatch red channel must be high");
}

/// BL3381: Preview swatch colour at 6500 K is neutral (no colour shift).
#[test]
fn bl3381_swatch_at_6500k_is_neutral() {
    let white = [255u8, 255, 255];
    let warmed = nl::warmed(white, 6500.0, 1.0);
    // At 6500 K (reference), all channels should remain equal
    assert_eq!(warmed[0], warmed[1], "BL3381: 6500 K swatch R and G must match (neutral)");
    assert_eq!(warmed[1], warmed[2], "BL3381: 6500 K swatch G and B must match (neutral)");
}

/// BL3381: Gain function returns identity-like values at 6500 K reference.
#[test]
fn bl3381_gain_at_6500k_is_reference() {
    let g = nl::gain(6500.0);
    // At the reference temperature, gains should all be 1.0
    for &channel in &g {
        assert!((channel - 1.0).abs() < 0.01,
            "BL3381: gain at 6500 K must be ~1.0 for all channels, got {:?}", g);
    }
}

/// BL3381: Gain function reduces blue at warm temperatures.
#[test]
fn bl3381_gain_reduces_blue_at_warm_temps() {
    let g_warm = nl::gain(2000.0);
    let g_neutral = nl::gain(6500.0);
    assert!(g_warm[2] < g_neutral[2],
        "BL3381: blue gain at 2000 K ({}) must be less than at 6500 K ({})",
        g_warm[2], g_neutral[2]);
}

/// BL3381: Reset action handler exists (NlReset variant compiles).
#[test]
fn bl3381_reset_action_variant_exists() {
    use crate::panels::hits::Act;
    let _reset = Act::NlReset;
    // If this compiles, the NlReset variant exists in the Act enum.
}

/// BL3381: apply_temperature persists value to config.
#[test]
fn bl3381_apply_temperature_persists() {
    let mut cfg = dc::DesktopConfig::default();
    nl::set_temperature_in(&mut cfg, 3000.0);
    assert_eq!(cfg.night_light_temperature, Some(3000.0),
        "BL3381: set_temperature_in must persist value to config");
    nl::set_temperature_in(&mut cfg, nl::TEMP_DEFAULT);
    assert_eq!(cfg.night_light_temperature, Some(nl::TEMP_DEFAULT),
        "BL3381: resetting to default must persist 4000 K");
}

/// BL3381: Default config uses TEMP_DEFAULT when no override set.
#[test]
fn bl3381_default_config_uses_default_temp() {
    let cfg = dc::DesktopConfig::default();
    assert_eq!(nl::temperature_of(&cfg), nl::TEMP_DEFAULT,
        "BL3381: default config must return TEMP_DEFAULT (4000 K)");
}

/// BL3381: Toggle animation duration matches instant token (80 ms).
#[test]
fn bl3381_toggle_anim_matches_instant_token() {
    assert_eq!(nl::TOGGLE_ANIM_MS, 80,
        "BL3381: toggle animation must use instant token (80 ms) per look-and-feel.md §9");
}

/// BL3381: Gradient track colours are defined (warm amber to neutral).
#[test]
fn bl3381_gradient_colours_defined() {
    // Warm end should be amber-ish (high R, medium G, low B)
    assert!(nl::GRADIENT_WARM[0] > nl::GRADIENT_WARM[2],
        "BL3381: gradient warm colour must have more red than blue");
    // Neutral end should be blue-ish
    assert!(nl::GRADIENT_NEUTRAL[2] > nl::GRADIENT_NEUTRAL[0],
        "BL3381: gradient neutral colour must have more blue than red");
}

/// BL3381: kelvin_at produces values in 100 K steps across the full range.
#[test]
fn bl3381_kelvin_at_produces_stepped_values() {
    for frac_x10 in 0..=10 {
        let frac = frac_x10 as f64 / 10.0;
        let k = nl::kelvin_at(frac);
        let remainder = k % 100.0;
        assert!(remainder.abs() < 0.01 || (100.0 - remainder).abs() < 0.01,
            "BL3381: kelvin_at({}) = {} K must be on a 100 K step", frac, k);
    }
}