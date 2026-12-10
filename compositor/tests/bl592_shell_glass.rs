//! BL592: Shell glass — frosted chrome with backdrop blur on top bar, popovers
//! and window decorations per look-and-feel.md §1 Aurora Glass spec.
//!
//! Verifies:
//! - Glass blur radius matches spec (16 logical pixels)
//! - TopBar shell kind is classified as glass
//! - Translucent pixels (alpha != 0 && alpha != 255) trigger frost weight > 0
//! - Opaque pixels (alpha == 255) produce zero frost weight
//! - Fully transparent pixels (alpha == 0) produce zero frost weight

use sankasi_compositor::shell::glass::{frost_weight, has_translucency, is_glass, RADIUS};
use sankasi_compositor::state::ShellKind;

/// BL592: glass blur radius must match look-and-feel.md §1 spec of 16.
#[test]
fn bl592_glass_radius_matches_spec() {
    assert_eq!(
        RADIUS, 16,
        "BL592: glass blur radius must be 16 per look-and-feel.md §1 Aurora Glass chrome material"
    );
}

/// BL592: TopBar must be classified as a glass surface kind.
#[test]
fn bl592_top_bar_is_glass_kind() {
    assert!(
        is_glass(ShellKind::TopBar),
        "BL592: TopBar must be classified as glass for backdrop blur"
    );
}

/// BL592: Dock and Launcher must also be glass kinds.
#[test]
fn bl592_dock_and_launcher_are_glass_kinds() {
    assert!(is_glass(ShellKind::Dock), "Dock must be glass");
    assert!(is_glass(ShellKind::Launcher), "Launcher must be glass");
    assert!(
        is_glass(ShellKind::ControlCentre),
        "ControlCentre must be glass"
    );
}

/// BL592: Wallpaper must NOT be glass (it's the backdrop, not a frosted surface).
#[test]
fn bl592_wallpaper_is_not_glass() {
    assert!(
        !is_glass(ShellKind::Wallpaper),
        "Wallpaper must not be glass — it is the backdrop"
    );
}

/// BL592: translucent pixels (alpha between 1 and 254) must trigger frost.
#[test]
fn bl592_translucent_pixels_trigger_frost() {
    // Simulate a 4-pixel buffer with alpha=224 (≈0.88 tint alpha from spec)
    let pixels: Vec<u8> = vec![
        25, 29, 35, 224, // title_bar #191D23 at alpha 0.88
        25, 29, 35, 224,
        25, 29, 35, 224,
        25, 29, 35, 224,
    ];
    assert!(
        has_translucency(&pixels),
        "BL592: pixels with alpha=224 must be detected as translucent"
    );
}

/// BL592: opaque pixels (alpha=255) must NOT trigger frost.
#[test]
fn bl592_opaque_pixels_do_not_trigger_frost() {
    let pixels: Vec<u8> = vec![
        25, 29, 35, 255, // fully opaque
        25, 29, 35, 255,
        25, 29, 35, 255,
        25, 29, 35, 255,
    ];
    assert!(
        !has_translucency(&pixels),
        "BL592: fully opaque pixels must not trigger glass blur"
    );
}

/// BL592: fully transparent pixels (alpha=0) must NOT trigger frost.
#[test]
fn bl592_transparent_pixels_do_not_trigger_frost() {
    let pixels: Vec<u8> = vec![
        25, 29, 35, 0, // fully transparent
        25, 29, 35, 0,
        25, 29, 35, 0,
        25, 29, 35, 0,
    ];
    assert!(
        !has_translucency(&pixels),
        "BL592: fully transparent pixels must not trigger glass blur"
    );
}

/// BL592: frost_weight must be zero for faint pixels (alpha <= lo threshold).
/// BL5035: re-anchored to the BL4918 Liquid Glass endpoints FROST_ALPHA_LOW=24 /
/// FROST_ALPHA_FULL=80 (was 60/114) so the 34% material tint is fully covered.
#[test]
fn bl592_frost_weight_zero_for_faint_pixels() {
    assert_eq!(frost_weight(0), 0, "alpha=0 must have zero frost");
    assert_eq!(frost_weight(12), 0, "alpha=12 (faint shadow) must have zero frost");
    assert_eq!(frost_weight(24), 0, "alpha=24 (lo threshold) must have zero frost");
}

/// BL592: frost_weight must be full (256) for glass-material pixels (alpha >= hi threshold).
#[test]
fn bl592_frost_weight_full_for_glass_pixels() {
    assert_eq!(
        frost_weight(80),
        256,
        "alpha=80 (hi threshold, 34% tint) must have full frost"
    );
    assert_eq!(frost_weight(224), 256, "alpha=224 (0.88 tint) must have full frost");
    assert_eq!(frost_weight(255), 256, "alpha=255 must have full frost");
}

/// BL592: frost_weight must smoothly interpolate between lo and hi thresholds.
#[test]
fn bl592_frost_weight_smoothstep_interpolation() {
    let mid_alpha = (24u32 + 80u32) / 2; // midpoint between lo and hi
    let mid_weight = frost_weight(mid_alpha as u8);
    assert!(
        mid_weight > 0 && mid_weight < 256,
        "BL592: midpoint alpha={} must have partial frost weight {} (0 < w < 256)",
        mid_alpha,
        mid_weight
    );
    // Monotonically increasing in the interpolation range
    for a in 25..80 {
        assert!(
            frost_weight(a) >= frost_weight(a - 1),
            "BL592: frost_weight must be monotonically increasing at alpha={a}"
        );
    }
}

/// BL592: mixed buffer with some translucent pixels triggers has_translucency.
#[test]
fn bl592_mixed_buffer_with_translucent_pixel_triggers() {
    // Mostly opaque but one translucent pixel (simulating anti-aliased edge).
    // Build a 100-pixel RGBA buffer (400 bytes), all opaque, then poke one.
    let mut pixels: Vec<u8> = vec![0u8; 100 * 4];
    for chunk in pixels.chunks_exact_mut(4) {
        chunk[0] = 25;
        chunk[1] = 29;
        chunk[2] = 35;
        chunk[3] = 255;
    }
    pixels[7 * 4 + 3] = 180; // one translucent pixel at sample stride position
    assert!(
        has_translucency(&pixels),
        "BL592: buffer with any translucent pixel must trigger glass"
    );
}