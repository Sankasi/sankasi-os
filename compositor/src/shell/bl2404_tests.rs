//! BL2404 (rewritten to depth-text-glass.md §1.1 / §1.2): the popover (e2) shadow has two layers, a contact layer y=1 blur=2 α=0.36 and an ambient
//! layer y=6 blur=14 α=0.26 (dark theme). The test renders an e2 shadow over a mid-tone background and measures the luminance profile at the
//! perimeter: a clear darkening in the contact zone, a softer one in the ambient zone, falling off with distance. (BL2404 first applied the
//! Settings e4 dark override of depth-text-glass-rev1 §4.1 to e2; that was a mis-citation and is reverted.)

use super::*;
use crate::windows::motion::{draw_shadow, FRect, ShadowStyle};

/// Render an e2 shadow for a standard popover (320×240) into a buffer large enough
/// to capture the full ambient extent (ambient blur=14 → ~42 px reach). Returns (pixels, w, h, panel_rect).
fn render_e2_popover_shadow() -> (Vec<u8>, u32, u32, FRect) {
    let layers = elevation_layers_for(2, true);
    let style = ShadowStyle {
        layers,
        radius: 10.0, // md radius for popovers per look-and-feel.md
    };
    let pw: u32 = 320;
    let ph: u32 = 240;
    // Ambient blur=14 → 3σ ≈ 42 px; pad generously
    let pad: u32 = 96;
    let buf_w = pw + 2 * pad;
    let buf_h = ph + 2 * pad;
    // Mid-tone wallpaper background (#808080 = 128 per channel)
    let mut pixels = vec![128u8; (buf_w * buf_h * 4) as usize];
    // Set alpha to 255 for all pixels
    for i in (3..pixels.len()).step_by(4) {
        pixels[i] = 255;
    }
    let r = FRect {
        x: pad as f64,
        y: pad as f64,
        w: pw as f64,
        h: ph as f64,
    };
    draw_shadow(
        &mut pixels,
        buf_w,
        buf_h,
        r,
        style,
        [0, 0, 0], // shadow tint: black (multiplied onto mid-tone)
        1,           // scale
        1.0,         // full strength
    );
    (pixels, buf_w, buf_h, r)
}

/// Measure average luminance in a horizontal band `offset` pixels below the panel bottom edge,
/// centred horizontally and avoiding corner regions. Returns the mean luminance (0–255).
fn luminance_at_offset(pixels: &[u8], buf_w: u32, buf_h: u32, panel: FRect, offset: i32) -> f64 {
    let y = panel.y as i32 + panel.h as i32 + offset;
    if y < 0 || y >= buf_h as i32 {
        return 128.0; // mid-tone baseline
    }
    let y = y as u32;
    let margin = 40u32;
    let x_start = panel.x as u32 + margin;
    let x_end = (panel.x as u32 + panel.w as u32).saturating_sub(margin);
    if x_start >= x_end {
        return 128.0;
    }
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for x in x_start..x_end {
        let i = ((y * buf_w + x) * 4) as usize;
        let luma = 0.2126 * pixels[i] as f64 + 0.7152 * pixels[i + 1] as f64 + 0.0722 * pixels[i + 2] as f64;
        sum += luma;
        count += 1;
    }
    if count == 0 { 128.0 } else { sum / count as f64 }
}

/// The contact layer (blur 2) darkens right at the edge: at 2 px below it the mid-tone is clearly darker.
#[test]
fn bl2404_popover_contact_shadow_is_visible_at_2px_offset() {
    let (pixels, bw, bh, panel) = render_e2_popover_shadow();
    let darkening = 128.0 - luminance_at_offset(&pixels, bw, bh, panel, 2);
    assert!(darkening > 8.0, "BL2404: the contact zone darkens at 2 px (got {darkening:.2} luma units)");
}

/// The ambient layer (y 6, blur 14) is the soft separation beyond the contact line: at 8 px it still darkens measurably.
#[test]
fn bl2404_popover_ambient_shadow_visible_at_8px_offset() {
    let (pixels, bw, bh, panel) = render_e2_popover_shadow();
    let luma_8 = luminance_at_offset(&pixels, bw, bh, panel, 8);
    let darkening = 128.0 - luma_8;
    assert!(darkening > 2.0, "BL2404: shadow at 8 px offset must darken mid-tone by >2 luma units (got {darkening:.2}, luma={luma_8:.2}); the ambient layer (y 6, blur 14, α 0.26) is missing or too weak");
}

/// BL3763 (addendum 2): the profile falls off outward; the new e2 ambient (blur 20) is spent by 32 px.
#[test]
fn bl2404_popover_shadow_falloff_is_monotonic() {
    let (pixels, bw, bh, panel) = render_e2_popover_shadow();
    let l = |o| luminance_at_offset(&pixels, bw, bh, panel, o);
    let (l2, l8, l32) = (l(2), l(8), l(32));
    assert!(l2 <= l8 && l8 <= l32, "BL2404: the shadow fades outward: {l2:.2} {l8:.2} {l32:.2}");
    assert!(128.0 - l32 < 1.0, "BL2404: the ambient layer does not reach 32 px (got {:.2})", 128.0 - l32);
}

/// BL3763 (addendum 2): e2 dark layers are contact y=1 blur=2 α=0.22, ambient y=8 blur=20 α=0.22.
#[test]
fn bl2404_e2_token_values_match_spec() {
    let layers = elevation_layers_for(2, true);
    assert_eq!(layers.len(), 2, "BL2404: e2 must have exactly two layers (contact + ambient)");
    let (cy, cb, ca) = layers[0];
    assert!((cy - 1.0).abs() < 0.01 && (cb - 2.0).abs() < 0.01, "BL2404: contact y/blur must be 1/2 (got {cy}/{cb})");
    assert!((ca - 0.22).abs() < 0.001, "BL2404: contact α must be 0.22 (got {ca})");
    let (ay, ab, aa) = layers[1];
    assert!((ay - 8.0).abs() < 0.01 && (ab - 20.0).abs() < 0.01, "BL2404: ambient y/blur must be 8/20 (got {ay}/{ab})");
    assert!((aa - 0.22).abs() < 0.001, "BL2404: ambient α must be 0.22 (got {aa})");
}
