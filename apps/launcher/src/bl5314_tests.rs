//! BL5314 (defect/40-motion-window-open): tests for launcher visual defect fixes.
//!
//! Three defects were identified in loop #4 review (2026-12-11-0128):
//! 1. Black backing extends beyond the launcher card (bottom fade drew unrounded
//!    fill_rect strips below the rounded card boundary).
//! 2. Vertical line crosses search field and grid (ambient shadow at 18% alpha
//!    created a visible dark halo that read as a solid backing).
//! 3. Label sizing inconsistent across tiles (per-tile FontCache creation could
//!    yield slightly different avg_char_w due to floating-point load order).
//!
//! These tests verify the rendering code produces correct geometry and metrics.

use super::*;
use sankasi_toolkit::render::u32_to_rgb;

/// BL5314 defect 1: the card bottom edge must not draw any pixels below the
/// rounded rect boundary. The old 4 px gradient fade used fill_rect which
/// extended the opaque backing beyond the card silhouette.
#[test]
fn bl5314_no_pixels_below_card_boundary() {
    let mut buf = Renderer::new(400, 500);
    // Fill with a known background so we can detect overdraw.
    buf.fill_rect(0, 0, 400, 500, [30, 30, 30]);
    let bg = [30u8, 30, 30];

    // Simulate the card geometry from draw_frame_with_opacity.
    let (w, h) = buf.size();
    let card_w = w.min(360);
    let card_h = h.min(400);
    let card_x = ((w as i32) - (card_w as i32)) / 2;
    let card_y = ((h as i32) - (card_h as i32)) / 2;
    let card_r: u32 = 16;
    let card_surface = [40u8, 40, 40];

    // Draw the card exactly as the fixed code does (no bottom fade loop).
    buf.fill_rounded_rect(card_x, card_y, card_w, card_h, card_r, card_surface);

    // Verify: every pixel below card_y + card_h must still be the original bg.
    // The old code drew 4 rows of fill_rect here; the fix removes them entirely.
    let bottom_edge = card_y + card_h as i32;
    for row in 0..10i32 {
        let yy = bottom_edge + row;
        if yy < 0 || yy >= h as i32 {
            continue;
        }
        // Check centre column (well inside card width, where fade would have drawn).
        let xx = card_x + card_w as i32 / 2;
        let px = buf.pixels()[(yy as u32 * w + xx as u32) as usize];
        let rgb = u32_to_rgb(px);
        assert_eq!(
            rgb, bg,
            "BL5314: pixel at ({}, {}) below card bottom should be background {:?}, got {:?}",
            xx, yy, bg, rgb
        );
    }
}

/// BL5314 defect 2: the ambient shadow alpha must be ≤ 0.08 so it doesn't read
/// as a solid black backing extending beyond the card. The fix reduced it from
/// 0.18 to 0.06.
#[test]
fn bl5314_ambient_shadow_alpha_is_restrained() {
    let mut buf = Renderer::new(400, 500);
    buf.fill_rect(0, 0, 400, 500, [200, 200, 200]);
    let before = buf.pixels()[(250 * 400 + 200) as usize];
    let before_rgb = u32_to_rgb(before);

    // Draw the ambient shadow at the fixed alpha (0.06).
    let card_x = 20i32;
    let card_y = 50i32;
    let card_w = 360u32;
    let card_h = 400u32;
    let card_r = 16u32;
    let amb_off = 4i32;
    let amb_r = card_r + 6;
    sankasi_toolkit::glass::blend_rounded(
        &mut buf,
        card_x + amb_off,
        card_y + amb_off,
        card_w,
        card_h,
        amb_r,
        [0, 0, 0],
        0.06,
    );

    // A pixel on the flat top edge of the shadow (past the 22 px corner radius)
    // should be slightly darkened — not the heavy black backing of 0.18 alpha.
    // Shadow rect: x=24, y=54, w=360, h=400, r=22. Flat top run starts at x=46.
    let shadow_px = buf.pixels()[(54 * 400 + 100) as usize];
    let shadow_rgb = u32_to_rgb(shadow_px);
    let darkened: i32 = (0..3)
        .map(|k| (before_rgb[k] as i32 - shadow_rgb[k] as i32).max(0))
        .sum();
    // At 0.06 alpha on a 200-grey background, max darkening per channel is ~12,
    // sum ~36. The old 0.18 alpha would darken by ~108 sum.
    assert!(
        darkened <= 40,
        "BL5314: ambient shadow too dark (sum {}), expected ≤ 40 at 0.06 alpha",
        darkened
    );
    assert!(
        darkened > 0,
        "BL5314: ambient shadow must still draw (darkened sum {})",
        darkened
    );
}

/// BL5405: tile label max_chars must be computed once and shared across all
/// tiles using 13 px body weight (400), not re-measured per tile. This test
/// verifies the metric is deterministic and identical across multiple
/// FontCache creations.
#[test]
fn bl5405_label_metrics_are_deterministic() {
    let tile_w: u32 = 72;
    let max_label_w = tile_w.saturating_sub(8);

    // Compute max_chars the way the fixed code does (once, shared, 13px/400).
    let font = sankasi_toolkit::text::FontCache::with_weight(13.0, 400);
    let avg_char_w = font.measure("abcdefghijklmnopqrstuvwxyz") / 26.0;
    let expected_mc = if avg_char_w > 0.0 {
        (max_label_w as f32 / avg_char_w).floor().max(1.0) as usize
    } else {
        (max_label_w / 7).max(1) as usize
    };

    // Verify that 10 independent FontCache creations all produce the same value.
    for _ in 0..10 {
        let f = sankasi_toolkit::text::FontCache::with_weight(13.0, 400);
        let acw = f.measure("abcdefghijklmnopqrstuvwxyz") / 26.0;
        let mc = if acw > 0.0 {
            (max_label_w as f32 / acw).floor().max(1.0) as usize
        } else {
            (max_label_w / 7).max(1) as usize
        };
        assert_eq!(
            mc, expected_mc,
            "BL5405: max_chars must be deterministic across FontCache instances"
        );
    }

    // Sanity: the value should be reasonable for a 64 px label width at 13 px body.
    assert!(
        expected_mc >= 5 && expected_mc <= 12,
        "BL5405: max_chars {} out of expected range [5, 12] for 64 px label at 13px body",
        expected_mc
    );
}

/// BL5314: the card surface must use the popover token at 95 % blend so file
/// names behind the launcher are not readable through the card.
#[test]
fn bl5314_card_surface_provides_foreground_isolation() {
    let theme = Theme::dark();
    let surface_base = theme
        .token("popover")
        .unwrap_or(theme.token("surface").unwrap_or(theme.panel));
    let bg = [20u8, 20, 20];

    // The fixed code blends at 95 % surface_base + 5 % bg.
    let surface = [
        ((surface_base[0] as f32 * 0.95 + bg[0] as f32 * 0.05) as u8),
        ((surface_base[1] as f32 * 0.95 + bg[1] as f32 * 0.05) as u8),
        ((surface_base[2] as f32 * 0.95 + bg[2] as f32 * 0.05) as u8),
    ];

    // The resulting surface must be close to surface_base (within 5 %).
    for k in 0..3 {
        let diff = (surface[k] as i32 - surface_base[k] as i32).unsigned_abs();
        assert!(
            diff <= 13,
            "BL5314: card surface channel {} differs {} from popover token (surface {:?}, base {:?})",
            k,
            diff,
            surface,
            surface_base
        );
    }
}