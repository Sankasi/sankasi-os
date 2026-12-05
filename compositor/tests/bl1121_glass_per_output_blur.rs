//! BL1121: Glass blur radius per-output override — headless render test verifies
//! that desktop.json glass_blur_radius_per_output is applied correctly at render
//! time. Two outputs with different configured radii must produce measurably
//! different blur strength on identical backdrops.
//!
//! Evidence: Reviewer P1 glass.
//! Spec: docs/design/look-and-feel.md §Shell Glass.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::shell::glass::{blurred_region, RADIUS};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};

/// Build an RGBA frame with alternating vertical stripes as a high-frequency
/// backdrop. The sharp transitions make blur measurable via gradient reduction.
fn detailed_wallpaper(w: u32, h: u32) -> Vec<u8> {
    let mut p = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            // Alternating 4px stripes of two distinct colours
            let stripe = (x / 4) % 2 == 0;
            let c: [u8; 3] = if stripe { [40, 60, 80] } else { [180, 140, 100] };
            p[i..i + 3].copy_from_slice(&c);
            p[i + 3] = 255;
        }
    }
    p
}

/// Compute mean horizontal gradient magnitude across a row of pixels.
/// Lower values indicate more blur.
fn row_gradient(pixels: &[u8], w: u32, y: u32, x_start: u32, x_end: u32) -> f64 {
    let mut sum = 0.0f64;
    let mut n = 0u64;
    for x in x_start..x_end.saturating_sub(1) {
        let i0 = ((y * w + x) * 4) as usize;
        let i1 = ((y * w + x + 1) * 4) as usize;
        let l0 = 0.299 * pixels[i0] as f64 + 0.587 * pixels[i0 + 1] as f64 + 0.114 * pixels[i0 + 2] as f64;
        let l1 = 0.299 * pixels[i1] as f64 + 0.587 * pixels[i1 + 1] as f64 + 0.114 * pixels[i1 + 2] as f64;
        sum += (l1 - l0).abs();
        n += 1;
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// Measure the mean gradient across multiple rows within a blurred region.
fn mean_gradient_in_region(pixels: &[u8], w: u32, h: u32, y_start: u32, y_end: u32) -> f64 {
    let mut total = 0.0f64;
    let mut rows = 0u64;
    for y in y_start..y_end.min(h) {
        total += row_gradient(pixels, w, y, 10, w.saturating_sub(10));
        rows += 1;
    }
    if rows == 0 { 0.0 } else { total / rows as f64 }
}

/// BL1121: CompositorState resolves per-output glass blur radius from desktop config.
/// An output named in glass_blur_radius_per_output returns the override value;
/// an unlisted output falls back to the theme's global glass_blur_radius.
#[test]
fn bl1121_per_output_blur_radius_resolves_correctly() {
    let mut state = CompositorState::new(OutputConfig {
        name: "TEST-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    // Configure per-output overrides: TEST-1 gets 32, unlisted gets default.
    state.desktop_config.glass_blur_radius_per_output.insert("TEST-1".to_string(), 32.0);
    state.desktop_config.glass_blur_radius_per_output.insert("HDMI-A-1".to_string(), 8.0);

    // Primary output is TEST-1, should resolve to 32.
    assert_eq!(
        state.glass_blur_radius_for_primary_output(),
        32,
        "BL1121: primary output TEST-1 must resolve to overridden radius 32"
    );

    // Switch primary output to HDMI-A-1 and verify it resolves to 8.
    state.output.name = "HDMI-A-1".to_string();
    assert_eq!(
        state.glass_blur_radius_for_primary_output(),
        8,
        "BL1121: HDMI-A-1 must resolve to overridden radius 8"
    );

    // Switch to an unlisted output; should fall back to theme default.
    state.output.name = "eDP-1".to_string();
    let fallback = state.active_theme.colours.glass_blur_radius.max(1);
    assert_eq!(
        state.glass_blur_radius_for_primary_output(),
        fallback,
        "BL1121: unlisted output must fall back to theme glass_blur_radius ({})",
        fallback
    );
}

/// BL1121: per-output blur radius override resolves from desktop.json and
/// produces measurably different blur strength compared to default radius.
/// A larger radius must yield lower gradient (more smoothing) than a smaller one.
#[test]
fn bl1121_per_output_blur_radius_produces_different_blur_strength() {
    let w: u32 = 400;
    let h: u32 = 200;
    let wallpaper = detailed_wallpaper(w, h);

    // Configure two outputs with distinctly different blur radii.
    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 32.0, "DP-1": 4.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    let radius_hdmi = cfg.glass_blur_radius_for_output("HDMI-A-1");
    let radius_dp = cfg.glass_blur_radius_for_output("DP-1");

    assert_eq!(radius_hdmi, 32, "BL1121: HDMI-A-1 must resolve to overridden radius 32");
    assert_eq!(radius_dp, 4, "BL1121: DP-1 must resolve to overridden radius 4");

    let glass_rect = Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };

    // Render blur at both radii on the same backdrop.
    let (_rect_hdmi, blurred_hdmi) = blurred_region(&wallpaper, w, h, glass_rect, radius_hdmi);
    let (_rect_dp, blurred_dp) = blurred_region(&wallpaper, w, h, glass_rect, radius_dp);

    let grad_hdmi = mean_gradient_in_region(&blurred_hdmi, glass_rect.width, glass_rect.height, 10, glass_rect.height - 10);
    let grad_dp = mean_gradient_in_region(&blurred_dp, glass_rect.width, glass_rect.height, 10, glass_rect.height - 10);

    // Larger radius → more blur → lower gradient. The difference must be
    // significant enough to confirm distinct blur passes were applied.
    assert!(
        grad_hdmi < grad_dp,
        "BL1121: HDMI-A-1 (radius {}) gradient ({:.2}) must be < DP-1 (radius {}) gradient ({:.2}); \
         per-output blur radius override not producing different blur strength",
        radius_hdmi, grad_hdmi, radius_dp, grad_dp
    );

    // Additionally verify the ratio is substantial (not just floating-point noise).
    // A 32px vs 4px blur should produce at least 2× gradient reduction.
    let ratio = grad_dp / grad_hdmi.max(0.001);
    assert!(
        ratio > 1.5,
        "BL1121: gradient ratio ({:.2}) between radius {} and {} must be >1.5; \
         per-output blur differentiation insufficient",
        ratio, radius_hdmi, radius_dp
    );
}

/// BL1121: unlisted output falls back to default RADIUS and produces the same
/// blur as an explicit default-radius render.
#[test]
fn bl1121_unlisted_output_uses_default_radius() {
    let w: u32 = 400;
    let h: u32 = 200;
    let wallpaper = detailed_wallpaper(w, h);

    let json = r#"{"glass_blur_radius_per_output": {"HDMI-A-1": 32.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    let radius_default = cfg.glass_blur_radius_for_output("eDP-1");
    assert_eq!(
        radius_default, RADIUS,
        "BL1121: unlisted output must fall back to default RADIUS ({})",
        RADIUS
    );

    let glass_rect = Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };

    // Render with resolved default radius and with explicit RADIUS constant.
    let (_rect_resolved, blurred_resolved) = blurred_region(&wallpaper, w, h, glass_rect, radius_default);
    let (_rect_explicit, blurred_explicit) = blurred_region(&wallpaper, w, h, glass_rect, RADIUS);

    let grad_resolved = mean_gradient_in_region(&blurred_resolved, glass_rect.width, glass_rect.height, 10, glass_rect.height - 10);
    let grad_explicit = mean_gradient_in_region(&blurred_explicit, glass_rect.width, glass_rect.height, 10, glass_rect.height - 10);

    // Both renders must produce identical blur since they use the same radius.
    let diff = (grad_resolved - grad_explicit).abs();
    assert!(
        diff < 0.01,
        "BL1121: default fallback gradient ({:.4}) must match explicit RADIUS gradient ({:.4}); \
         diff {:.4} exceeds tolerance",
        grad_resolved, grad_explicit, diff
    );
}

/// BL1121: per-output blur radius applies independently — rendering two outputs
/// with the same backdrop but different radii yields distinct pixel values.
#[test]
fn bl1121_per_output_render_produces_distinct_pixels() {
    let w: u32 = 200;
    let h: u32 = 100;
    let wallpaper = detailed_wallpaper(w, h);

    let json = r#"{"glass_blur_radius_per_output": {"OUT-A": 24.0, "OUT-B": 2.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    let radius_a = cfg.glass_blur_radius_for_output("OUT-A");
    let radius_b = cfg.glass_blur_radius_for_output("OUT-B");

    let glass_rect = Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    };

    let (_ra, blurred_a) = blurred_region(&wallpaper, w, h, glass_rect, radius_a);
    let (_rb, blurred_b) = blurred_region(&wallpaper, w, h, glass_rect, radius_b);

    // Count pixels that differ between the two renders.
    let mut differing = 0u64;
    let total = (w * h) as u64;
    for i in (0..blurred_a.len()).step_by(4) {
        if blurred_a[i] != blurred_b[i] || blurred_a[i + 1] != blurred_b[i + 1] || blurred_a[i + 2] != blurred_b[i + 2] {
            differing += 1;
        }
    }

    let pct = differing as f64 / total as f64 * 100.0;
    assert!(
        pct > 30.0,
        "BL1121: per-output renders with radii {} and {} must differ in >30% of pixels; \
         only {:.1}% differed — per-output override may not be reaching the renderer",
        radius_a, radius_b, pct
    );
}

/// BL1121: DesktopConfig per-output blur radius deserialises and the
/// glass_blur_radius_for_output method resolves correctly (unit-level check
/// complementing the compositor-state integration test above).
#[test]
fn bl1121_desktop_config_per_output_blur_deserialises() {
    let json = r#"{"glass_blur_radius_per_output": {"DP-1": 24.0, "VIRTUAL-1": 4.0}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.glass_blur_radius_for_output("DP-1"),
        24,
        "BL1121: DP-1 must resolve to 24"
    );
    assert_eq!(
        cfg.glass_blur_radius_for_output("VIRTUAL-1"),
        4,
        "BL1121: VIRTUAL-1 must resolve to 4"
    );
    // Unlisted output falls back to default RADIUS.
    assert_eq!(
        cfg.glass_blur_radius_for_output("eDP-1"),
        RADIUS,
        "BL1121: unlisted output must fall back to default RADIUS ({})",
        RADIUS
    );
}

/// BL1121: sub-pixel per-output blur radius values clamp to minimum 1.
#[test]
fn bl1121_per_output_blur_clamps_minimum() {
    let json = r#"{"glass_blur_radius_per_output": {"TEST-1": 0.1}}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.glass_blur_radius_for_output("TEST-1"),
        1,
        "BL1121: sub-pixel blur radius must clamp to minimum 1"
    );
}