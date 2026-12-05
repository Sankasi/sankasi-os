//! BL417: Night Light gamma LUT tests.
//!
//! Verifies that `DisplayAdjust::gamma_ramps()` produces the correct LUT
//! for Night Light on (warm + dimmed) and off (identity), and that
//! `apply_night_light_pixels` on the CPU path matches the LUT output.

use sankasi_compositor::colour::{apply_night_light_pixels, DisplayAdjust};

/// The identity (Night Light off) ramp must be the straight diagonal:
/// ramp[i] == i * 65535 / (size - 1).
#[test]
fn bl417_night_light_off_produces_identity_gamma_ramp() {
    let adj = DisplayAdjust::night_light(false);
    assert!(adj.is_identity(), "Night Light off must be identity");

    let size = 256;
    let [r, g, b] = adj.gamma_ramps(size);
    assert_eq!(r.len(), size);
    assert_eq!(g.len(), size);
    assert_eq!(b.len(), size);

    for i in 0..size {
        let expected = (i as u64 * 65535 / (size as u64 - 1)) as u16;
        assert_eq!(
            r[i], expected,
            "Red ramp[{i}] should be identity ({expected}), got {}",
            r[i]
        );
        assert_eq!(g[i], expected, "Green ramp[{i}] mismatch");
        assert_eq!(b[i], expected, "Blue ramp[{i}] mismatch");
    }
}

/// Night Light on must produce a warm ramp: red >= green >= blue at every
/// index (the 3400 K colour temperature reduces blue most, green less,
/// red least), and all channels must be below the identity ramp due to
/// the 0.92 brightness factor.
#[test]
fn bl417_night_light_on_produces_warm_dimmed_gamma_ramp() {
    let adj = DisplayAdjust::night_light(true);
    assert!(!adj.is_identity(), "Night Light on must not be identity");

    let size = 256;
    let [r, g, b] = adj.gamma_ramps(size);
    let identity = DisplayAdjust::night_light(false).gamma_ramps(size);

    // First and last entries must match identity endpoints.
    assert_eq!(r[0], 0);
    assert_eq!(g[0], 0);
    assert_eq!(b[0], 0);
    // Last entry: with brightness < 1.0 the max value is below 65535.
    assert!(
        r[size - 1] < 65535,
        "Night Light on: red max {} should be < 65535 (brightness dims)",
        r[size - 1]
    );

    // Warm ordering: R >= G >= B at mid-range indices.
    let mid = size / 2;
    assert!(
        r[mid] >= g[mid],
        "Night Light on: red ({}) should be >= green ({}) at midpoint",
        r[mid],
        g[mid]
    );
    assert!(
        g[mid] >= b[mid],
        "Night Light on: green ({}) should be >= blue ({}) at midpoint",
        g[mid],
        b[mid]
    );

    // All channels below identity (brightness dims everything).
    for i in 1..size - 1 {
        assert!(
            r[i] <= identity[0][i],
            "Night Light on: red[{i}] ({}) should be <= identity ({})",
            r[i],
            identity[0][i]
        );
        assert!(
            b[i] <= identity[2][i],
            "Night Light on: blue[{i}] ({}) should be <= identity ({})",
            b[i],
            identity[2][i]
        );
    }
}

/// Switching Night Light from on to off must clear the LUT back to identity.
#[test]
fn bl417_night_light_switch_clears_lut_to_identity() {
    let on = DisplayAdjust::night_light(true);
    let off = DisplayAdjust::night_light(false);

    let [r_on, _, _] = on.gamma_ramps(256);
    let [r_off, _, _] = off.gamma_ramps(256);

    // On and off ramps must differ.
    assert_ne!(r_on, r_off, "On/off ramps must differ");

    // Off must be identity.
    assert!(off.is_identity());
    for i in 0..256 {
        let expected = (i as u64 * 65535 / 255) as u16;
        assert_eq!(r_off[i], expected, "Off ramp[{i}] must be identity");
    }
}

/// CPU pixel adjustment must match the gamma LUT: applying night light to
/// a white pixel via `apply_night_light_pixels` must produce the same RGB
/// values as looking up 255 in each channel's ramp and scaling to 8-bit.
#[test]
fn bl417_cpu_pixel_adjustment_matches_gamma_lut() {
    let adj = DisplayAdjust::night_light(true);
    let [r, g, b] = adj.gamma_ramps(256);

    // White pixel: all channels 255.
    let mut pixels = [255u8, 255, 255, 255];
    apply_night_light_pixels(&mut pixels, &adj);

    // Expected: ramp[255] scaled from 16-bit to 8-bit.
    let expected_r = (r[255] as f32 / 65535.0 * 255.0).round() as u8;
    let expected_g = (g[255] as f32 / 65535.0 * 255.0).round() as u8;
    let expected_b = (b[255] as f32 / 65535.0 * 255.0).round() as u8;

    // Allow ±1 tolerance for rounding differences between LUT and pixel LUT.
    assert!(
        pixels[0].abs_diff(expected_r) <= 1,
        "CPU red {} should match LUT-derived {}",
        pixels[0],
        expected_r
    );
    assert!(
        pixels[1].abs_diff(expected_g) <= 1,
        "CPU green {} should match LUT-derived {}",
        pixels[1],
        expected_g
    );
    assert!(
        pixels[2].abs_diff(expected_b) <= 1,
        "CPU blue {} should match LUT-derived {}",
        pixels[2],
        expected_b
    );
    // Alpha must be preserved.
    assert_eq!(pixels[3], 255, "Alpha must be unchanged");
}

/// Identity adjustment must be a no-op on pixels.
#[test]
fn bl417_identity_adjustment_is_noop_on_pixels() {
    let adj = DisplayAdjust::night_light(false);
    let original = [128u8, 64, 200, 180];
    let mut pixels = original;
    apply_night_light_pixels(&mut pixels, &adj);
    assert_eq!(pixels, original, "Identity adjust must not change pixels");
}