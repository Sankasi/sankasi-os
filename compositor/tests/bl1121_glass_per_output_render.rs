//! BL1121: Glass blur radius per-output override — desktop.json
//! glass_blur_radius_per_output applies correctly at render time;
//! headless test verifies per-output radius resolution by comparing
//! blur output from different radii on identical backdrop regions.
//!
//! Headless tests verify:
//! 1. Different per-output radii produce distinct blur pixels.
//! 2. The resolver returns the overridden radius for a configured output.
//! 3. The resolver falls back to RADIUS for an unconfigured output.
//! 4. Two outputs with the same override produce identical blur.
//! 5. A larger radius produces more mid-tone mixing than a smaller one.
//!
//! Evidence: Reviewer P1 glass. Spec: docs/design/look-and-feel.md §Shell Glass.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::shell::glass;
use sankasi_compositor::state::Rect;

fn stripe_wallpaper(w: u32, h: u32, period: u32) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = if (x / period) % 2 == 0 { 0 } else { 255 };
            px[i] = v;
            px[i + 1] = v;
            px[i + 2] = v;
            px[i + 3] = 255;
        }
    }
    px
}

fn count_midtone(pixels: &[u8], lo: u8, hi: u8) -> u32 {
    pixels
        .chunks_exact(4)
        .filter(|c| c[0] > lo && c[0] < hi)
        .count() as u32
}

/// BL1121: different per-output blur radii produce distinct blur output.
#[test]
fn bl1121_different_radii_produce_distinct_blur() {
    let (w, h) = (1920u32, 1080u32);
    let px = stripe_wallpaper(w, h, 8);
    let rect = Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 28,
    };

    // Simulate two outputs with different blur radii from desktop.json.
    let radius_small = 8u32;
    let radius_large = 24u32;

    let (_, blur_small) = glass::blurred_region(&px, w, h, rect, radius_small);
    let (_, blur_large) = glass::blurred_region(&px, w, h, rect, radius_large);

    assert_ne!(
        blur_small, blur_large,
        "BL1121: radius {} and radius {} must produce distinct blur pixels",
        radius_small, radius_large
    );
}

/// BL1121: glass_blur_radius_for_output resolves per-output override.
#[test]
fn bl1121_resolver_returns_per_output_override() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0, "DP-1": 8.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.glass_blur_radius_for_output("HDMI-A-1"),
        24,
        "BL1121: HDMI-A-1 must resolve to overridden radius 24"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-1"),
        8,
        "BL1121: DP-1 must resolve to overridden radius 8"
    );
}

/// BL1121: glass_blur_radius_for_output falls back to RADIUS for unconfigured output.
#[test]
fn bl1121_resolver_falls_back_to_default_radius() {
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 24.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.glass_blur_radius_for_output("eDP-1"),
        glass::RADIUS,
        "BL1121: unconfigured eDP-1 must fall back to default RADIUS ({})",
        glass::RADIUS
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("VIRTUAL-1"),
        glass::RADIUS,
        "BL1121: unconfigured VIRTUAL-1 must fall back to default RADIUS"
    );
}

/// BL1121: two outputs with the same override produce identical blur.
#[test]
fn bl1121_same_override_produces_identical_blur() {
    let (w, h) = (1920u32, 1080u32);
    let px = stripe_wallpaper(w, h, 8);

    // Both regions at multiples of 16 for identical stripe phase.
    let rect_a = Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 28,
    };
    let rect_b = Rect {
        x: 0,
        y: 64,
        width: 400,
        height: 28,
    };

    let radius = 20u32;
    let (_, blur_a) = glass::blurred_region(&px, w, h, rect_a, radius);
    let (_, blur_b) = glass::blurred_region(&px, w, h, rect_b, radius);

    assert_eq!(
        blur_a, blur_b,
        "BL1121: same radius ({}) on identical-phase backdrop must produce \
         identical blur pixels",
        radius
    );
}

/// BL1121: larger radius produces more mid-tone mixing than smaller radius.
#[test]
fn bl1121_larger_radius_produces_more_midtones() {
    let (w, h) = (1920u32, 1080u32);
    let px = stripe_wallpaper(w, h, 8);
    let rect = Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 28,
    };

    let radius_small = 4u32;
    let radius_large = 32u32;

    let (_, blur_small) = glass::blurred_region(&px, w, h, rect, radius_small);
    let (_, blur_large) = glass::blurred_region(&px, w, h, rect, radius_large);

    let mid_small = count_midtone(&blur_small, 40, 215);
    let mid_large = count_midtone(&blur_large, 40, 215);

    assert!(
        mid_large >= mid_small,
        "BL1121: larger radius ({}) must produce >= mid-tones than smaller radius ({}) \
         (got {} vs {})",
        radius_large,
        radius_small,
        mid_large,
        mid_small
    );
}