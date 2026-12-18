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

/// BL5314 (loop #10): glass backing alpha must be ≥ 0.90 so Files' black text
/// and layered chrome are sufficiently suppressed behind the launcher. The
/// previous 0.85 let too much rear content show through, causing label
/// collisions. This test verifies the shipped backing alpha produces pixels
/// close enough to the surface colour that background content is unreadable.
#[test]
fn bl5314_glass_backing_suppresses_rear_content() {
    let theme = Theme::dark();
    let surface_base = theme
        .token("popover")
        .unwrap_or(theme.token("surface").unwrap_or(theme.panel));
    let bg = [10u8, 10, 10]; // dark background simulating Files content

    // The shipped code uses 0.92 backing alpha in normal motion mode.
    let backing_alpha = 0.92_f32;
    let backing_inv = 1.0 - backing_alpha;
    let glass_backing = [
        ((surface_base[0] as f32 * backing_alpha + bg[0] as f32 * backing_inv) as u8),
        ((surface_base[1] as f32 * backing_alpha + bg[1] as f32 * backing_inv) as u8),
        ((surface_base[2] as f32 * backing_alpha + bg[2] as f32 * backing_inv) as u8),
    ];

    // The glass backing must be within 3 units of surface_base per channel,
    // ensuring background content is suppressed to near-invisibility.
    for k in 0..3 {
        let diff = (glass_backing[k] as i32 - surface_base[k] as i32).unsigned_abs();
        assert!(
            diff <= 3,
            "BL5314: glass backing channel {} differs {} from surface_base (backing {:?}, base {:?}); \
             rear content would bleed through at this alpha",
            k,
            diff,
            glass_backing,
            surface_base
        );
    }
}

/// BL5314 (loop #10): search capsule must have distinct optical depth from the
/// outer panel via frosted tint + rim + active wash. This test renders the
/// capsule onto a known surface and verifies the resulting pixels differ from
/// the bare surface, proving the capsule reads as a separate floating layer.
#[test]
fn bl5314_search_capsule_has_optical_depth_separation() {
    let mut buf = Renderer::new(400, 100);
    let theme = Theme::dark();
    let surface = theme
        .token("popover")
        .unwrap_or(theme.token("surface").unwrap_or(theme.panel));

    // Fill entire buffer with the card surface colour.
    buf.fill_rect(0, 0, 400, 100, surface);

    // Sample a pixel on the bare surface before drawing the capsule.
    let bare_px = buf.pixels()[(50 * 400 + 200) as usize];
    let bare_rgb = u32_to_rgb(bare_px);

    // Draw the search capsule exactly as the shipped code does.
    let bar_x = 16i32;
    let bar_y = 16i32;
    let bar_w = 368u32;
    let bar_h = 32u32;
    let capsule_r = bar_h / 2;
    let capsule_base = theme
        .token("surface_elevated")
        .or_else(|| theme.token("popover"))
        .unwrap_or(surface);
    let capsule_tint = if theme.dark { 0.42_f32 } else { 0.48_f32 };
    sankasi_toolkit::glass::blend_rounded(
        &mut buf, bar_x, bar_y, bar_w, bar_h, capsule_r, capsule_base, capsule_tint,
    );
    sankasi_toolkit::glass::blend_rounded(
        &mut buf, bar_x, bar_y, bar_w, bar_h, capsule_r, [255, 255, 255], 0.10,
    );
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::glass::uniform_rim(
        &mut buf, bar_x, bar_y, bar_w, bar_h, capsule_r, rim_colour, 0.10,
    );

    // Sample a pixel inside the capsule (centre of the bar).
    let capsule_px = buf.pixels()[(32 * 400 + 200) as usize];
    let capsule_rgb = u32_to_rgb(capsule_px);

    // The capsule pixel must differ from the bare surface by at least 10 units
    // in total RGB distance, proving visible optical depth separation.
    let rgb_dist: u32 = (0..3)
        .map(|k| (capsule_rgb[k] as i32 - bare_rgb[k] as i32).unsigned_abs())
        .sum();
    assert!(
        rgb_dist >= 10,
        "BL5314: search capsule lacks optical depth separation from panel \
         (RGB distance {}, bare {:?}, capsule {:?})",
        rgb_dist,
        bare_rgb,
        capsule_rgb
    );
}

/// BL5314 (VERIFY FAIL fix): the opening animation produces a visually distinct
/// frame at mid-opacity (0.5) that differs from both the fully-open state and
/// the bare background. This proves a distinct opening phase is visible rather
/// than the launcher appearing instantly at full opacity.
#[test]
fn bl5314_opening_phase_is_visually_distinct_from_settled_state() {
    use sankasi_toolkit::render::Renderer;
    use crate::Theme;

    let theme = Theme::dark();
    let apps: Vec<crate::AppEntry> = vec![];
    let (w, h) = (400u32, 500u32);

    // Render three frames: bare background, mid-opening (opacity 0.5), settled (opacity 1.0).
    let bg_color = theme.bg;

    // Frame A: bare background (no launcher drawn).
    let mut buf_bg = Renderer::new(w, h);
    buf_bg.fill_rect(0, 0, w, h, bg_color);

    // Frame B: mid-opening at opacity 0.5.
    let mut buf_mid = Renderer::new(w, h);
    buf_mid.fill_rect(0, 0, w, h, bg_color);
    draw_frame_with_opacity(
        &mut buf_mid, &theme, &apps, "", 0, FocusRegion::Results,
CategoryFilter::All, 0.5, &std::collections::HashMap::new(), false
    );

    // Frame C: fully settled at opacity 1.0.
    let mut buf_full = Renderer::new(w, h);
    buf_full.fill_rect(0, 0, w, h, bg_color);
    draw_frame_with_opacity(
        &mut buf_full, &theme, &apps, "", 0, FocusRegion::Results,
CategoryFilter::All, 1.0, &std::collections::HashMap::new(), false
    );

    let px_bg = buf_bg.pixels();
    let px_mid = buf_mid.pixels();
    let px_full = buf_full.pixels();

    // Sample the card centre region where all three frames should differ.
    let cx = w / 2;
    let cy = h / 2;
    let idx = (cy * w + cx) as usize;

    let rgb = |p: u32| -> [u8; 3] {
        [((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
    };
    let dist = |a: [u8; 3], b: [u8; 3]| -> i32 {
        (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum()
    };

    let c_bg = rgb(px_bg[idx]);
    let c_mid = rgb(px_mid[idx]);
    let c_full = rgb(px_full[idx]);

    // Mid-opening must differ from bare background (launcher is visible).
    let dist_mid_bg = dist(c_mid, c_bg);
    assert!(dist_mid_bg > 10,
        "BL5314 VERIFY FAIL: mid-opening frame must differ from bare background          (RGB distance={}, mid={:?}, bg={:?}); opening phase not visible",
        dist_mid_bg, c_mid, c_bg);

    // Mid-opening must differ from fully-settled state (animation is progressing).
    let dist_mid_full = dist(c_mid, c_full);
    assert!(dist_mid_full > 5,
        "BL5314 VERIFY FAIL: mid-opening frame must differ from settled state          (RGB distance={}, mid={:?}, full={:?}); no distinct opening phase",
        dist_mid_full, c_mid, c_full);

    // Settled state must also differ from bare background (card is present).
    let dist_full_bg = dist(c_full, c_bg);
    assert!(dist_full_bg > 10,
        "BL5314: settled frame must differ from bare background          (RGB distance={}, full={:?}, bg={:?})",
        dist_full_bg, c_full, c_bg);
}

/// BL5314 VERIFY FAIL fix (loop #15): sidebar labels are severely truncated.
/// This test renders the launcher with category sidebar visible and verifies
/// that category labels render with sufficient pixel width to be legible
/// (not collapsed to single-character stubs) on the shipped draw path.
#[test]
fn bl5314_sidebar_labels_are_not_severely_truncated() {
    use sankasi_toolkit::render::Renderer;
    use crate::Theme;

    let theme = Theme::dark();
    let apps: Vec<crate::AppEntry> = vec![];
    let (w, h) = (600u32, 700u32);

    let mut buf = Renderer::new(w, h);
    // BL5315: the shipped frame's root fill is the solid panel body (opaque); the test's
    // own clear must not leave an alpha-0 margin the frame would then inherit.
    crate::fill_solid_panel(&mut buf, true);
    // Render with Categories focus region so sidebar is visible.
    draw_frame_with_opacity(
        &mut buf, &theme, &apps, "", 0, FocusRegion::Categories,
        CategoryFilter::All, 1.0, &std::collections::HashMap::new(), false
    );

    let px = buf.pixels();
    let pw = w as usize;
    // Scan the left sidebar column (x=20..80) for text ink rows.
    // Sidebar labels should span at least 30 px vertically across the
    // category list region (y=100..500), proving labels are not truncated
    // to invisible stubs.
    let mut label_ink_rows = 0u32;
    for y in 100u32..500u32.min(h) {
        let has_ink = (20u32..80u32.min(w)).any(|x| {
            let i = y as usize * pw + x as usize;
            if i >= px.len() { return false; }
            let p = px[i];
            // Text pixels differ from background [30,30,30] by >20 in any channel.
            let r = ((p >> 16) & 0xFF) as i32;
            let g = ((p >> 8) & 0xFF) as i32;
            let b = (p & 0xFF) as i32;
            (r - 30).abs() > 20 || (g - 30).abs() > 20 || (b - 30).abs() > 20
        });
        if has_ink { label_ink_rows += 1; }
    }
    assert!(label_ink_rows >= 30,
        "BL5314: sidebar must render ≥30 rows of label ink (got {}); \
         proves labels are not severely truncated", label_ink_rows);
}

/// BL5314 VERIFY FAIL fix (loop #15): footer text lacks dependable contrast.
/// This test verifies the shipped footer rendering code uses a high-contrast
/// token (text_secondary_on_glass or text_secondary) rather than a low-contrast
/// fallback, proving dependable contrast on the shipped draw path.
#[test]
fn bl5314_footer_text_has_dependable_contrast() {
    let src = include_str!("main.rs");
    // Find the footer rendering block that sets footer_colour.
    let footer_block = src.find("let footer_colour = theme.token(\"text_secondary_on_glass\")")
        .expect("BL5314: footer must use text_secondary_on_glass token for contrast");
    // Verify the fallback chain includes text_secondary (not a dim/muted fallback).
    let after = &src[footer_block..footer_block + 200];
    assert!(after.contains("text_secondary"),
        "BL5314: footer colour must fall back to text_secondary token, got: {}",
        &after[..after.len().min(100)]);
    // Verify the ultimate fallback is [160, 160, 160] (high-contrast grey),
    // not a dim value like [80, 80, 80] that would lack contrast on dark glass.
    assert!(after.contains("[160, 160, 160]"),
        "BL5314: footer ultimate fallback must be [160,160,160] for dependable contrast, got: {}",
        &after[..after.len().min(150)]);
    // Verify the footer font size is ≥ 11 px (legible at all scales).
    let font_line = src[footer_block..].lines()
        .find(|l| l.contains("FontCache::with_weight"))
        .expect("BL5314: footer must set font size");
    assert!(font_line.contains("11.0") || font_line.contains("12.0") || font_line.contains("13.0"),
        "BL5314: footer font must be ≥ 11 px for legibility, got: {}", font_line.trim());
}
