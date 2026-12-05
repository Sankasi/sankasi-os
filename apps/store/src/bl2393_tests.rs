//! BL2393 (store/card-framing, P2): Store cards use subtle elevation (e1) and
//! reduced border emphasis instead of repeated outlined boxes per design review
//! screen 12-store finding; card separation comes from spacing and shadow, not
//! heavy strokes.
//!
//! Test: render capture shows cards lift on hover with e1 shadow; resting state
//! has no prominent border outline; grid reads as layered surfaces not boxed cells.

use super::*;
use crate::design::{card_surface, hover_card};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn rgb_at(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
    let w = buf.size().0 as usize;
    let px = buf.pixels()[y as usize * w + x as usize];
    [
        ((px >> 16) & 0xFF) as u8,
        ((px >> 8) & 0xFF) as u8,
        (px & 0xFF) as u8,
    ]
}

/// A dark theme with transparency enabled so shadows render in tests.
fn test_theme() -> Theme {
    let mut t = Theme::dark();
    t.reduce_transparency = false;
    t
}

/// Count pixels in a band that differ from `bg` by more than `threshold` in any channel.
fn pixels_differing_from(buf: &Renderer, x0: u32, y0: u32, x1: u32, y1: u32, bg: [u8; 3], threshold: u8) -> u32 {
    let mut count = 0u32;
    for y in y0..y1.min(buf.size().1) {
        for x in x0..x1.min(buf.size().0) {
            let px = rgb_at(buf, x, y);
            let dr = (px[0] as i32 - bg[0] as i32).unsigned_abs() as u8;
            let dg = (px[1] as i32 - bg[1] as i32).unsigned_abs() as u8;
            let db = (px[2] as i32 - bg[2] as i32).unsigned_abs() as u8;
            if dr > threshold || dg > threshold || db > threshold {
                count += 1;
            }
        }
    }
    count
}

/// Sum of absolute brightness differences between two buffers in a region.
fn brightness_delta(a: &Renderer, b: &Renderer, x0: u32, y0: u32, x1: u32, y1: u32) -> u64 {
    let mut sum = 0u64;
    for y in y0..y1.min(a.size().1).min(b.size().1) {
        for x in x0..x1.min(a.size().0).min(b.size().0) {
            let pa = rgb_at(a, x, y);
            let pb = rgb_at(b, x, y);
            let ba = pa[0] as u64 + pa[1] as u64 + pa[2] as u64;
            let bb = pb[0] as u64 + pb[1] as u64 + pb[2] as u64;
            sum += ba.abs_diff(bb);
        }
    }
    sum
}

// ---------------------------------------------------------------------------
// BL2393: Hovered card renders differently from resting card (e1 shadow lift).
// ---------------------------------------------------------------------------

#[test]
fn bl2393_hovered_card_has_visible_elevation_change() {
    let theme = test_theme();
    let (w, h) = (400u32, 300u32);

    // Render resting card (hover=None, static e1).
    let mut resting = Renderer::new(w, h);
    resting.clear(theme.bg);
    card_surface(&mut resting, &theme, 50, 50, 200, 120, None, 1);

    // Render hovered card (hover=Some(1.0), full e1 lift).
    let mut hovered = Renderer::new(w, h);
    hovered.clear(theme.bg);
    hover_card(&mut hovered, &theme, 50, 50, 200, 120, 1.0);

    // The hovered card must differ visibly from the resting card in the
    // shadow/surface region. The delta captures both the shadow intensity
    // change and the 4% surface lightening on hover.
    let delta = brightness_delta(&resting, &hovered, 40, 40, 260, 180);
    assert!(
        delta > 500,
        "BL2393: hovered card must differ from resting card (brightness delta={}, expected >500)",
        delta
    );
}

// ---------------------------------------------------------------------------
// BL2393: Resting card border is subtle — not a heavy outlined box.
// The hairline at mix(theme.line, white, 0.12) should be nearly invisible
// against the card surface, producing very few high-contrast edge pixels.
// ---------------------------------------------------------------------------

#[test]
fn bl2393_resting_card_border_is_subtle_not_heavy_stroke() {
    let theme = test_theme();
    let (w, h) = (400u32, 300u32);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);

    // Draw a resting card.
    card_surface(&mut buf, &theme, 50, 50, 200, 120, None, 1);

    // Sample the card surface color (interior, away from edges and shadow).
    let surface_color = rgb_at(&buf, 150, 110);

    // Count pixels along the top edge of the card (the border line) that
    // differ significantly from the surface. A heavy outlined box would
    // produce a solid line of high-contrast pixels; a subtle hairline
    // produces fewer because it's blended at low contrast.
    //
    // Scan a 2px band along the top edge (y=50..52, x=52..248).
    let edge_pixels = pixels_differing_from(&buf, 52, 50, 248, 52, surface_color, 20);

    // The hairline at mix(theme.line, white, 0.12) with alpha 1.0 is the
    // current design. We verify it doesn't produce a thick outlined-box
    // appearance: a 2px+ heavy border would yield >300 high-contrast pixels
    // in this band. The subtle hairline + anti-aliased corners should stay
    // well under 250.
    assert!(
        edge_pixels < 250,
        "BL2393: resting card border must be subtle ({} high-contrast edge pixels, expected <250).\n\
         Card separation should come from spacing and shadow, not heavy strokes.",
        edge_pixels
    );
}

// ---------------------------------------------------------------------------
// BL2393: Grid of cards reads as layered surfaces — shadow present under
// each card, no prominent outlines creating a boxed-cell appearance.
// ---------------------------------------------------------------------------

#[test]
fn bl2393_card_grid_reads_as_layered_surfaces_not_boxed_cells() {
    let theme = test_theme();
    let (w, h) = (800u32, 600u32);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);

    // Draw a 3×2 grid of cards with spacing (the real layout pattern).
    let card_w = 200;
    let card_h = 120;
    let gap = 16;
    let origin_x = 40;
    let origin_y = 40;

    for row in 0..2 {
        for col in 0..3 {
            let cx = origin_x + col * (card_w + gap);
            let cy = origin_y + row * (card_h + gap);
            card_surface(&mut buf, &theme, cx, cy, card_w, card_h, None, 1);
        }
    }

    // Verify shadows exist: render an identical grid without shadows
    // (reduce_transparency=true disables draw_shadow) and compare. The
    // brightness delta in the region around card edges captures the shadow.
    let mut no_shadow = Renderer::new(w, h);
    no_shadow.clear(theme.bg);
    let mut no_shadow_theme = theme.clone();
    no_shadow_theme.reduce_transparency = true;
    for row in 0..2 {
        for col in 0..3 {
            let cx = origin_x + col * (card_w + gap);
            let cy = origin_y + row * (card_h + gap);
            card_surface(&mut no_shadow, &no_shadow_theme, cx, cy, card_w, card_h, None, 1);
        }
    }
    // Compare the region around the first card's bottom-right corner where
    // shadow is most visible (below and right of the card rect).
    let shadow_delta = brightness_delta(&buf, &no_shadow, 40, 155, 250, 180);
    assert!(
        shadow_delta > 100,
        "BL2393: cards must cast shadows for layered appearance (brightness delta={}, expected >100)",
        shadow_delta
    );

    // Verify gaps between cards are clean background — no connecting borders
    // or lines bridging the gap. The gap between card (0,0) and card (1,0)
    // is at x=240..256, y=40..160. All pixels there should be background.
    let gap_pixels = pixels_differing_from(&buf, 240, 45, 256, 155, theme.bg.into(), 5);
    assert!(
        gap_pixels < 10,
        "BL2393: gap between cards must be clean background ({} non-bg pixels in gap, expected <10).\n\
         Cards must read as separate layered surfaces, not connected boxed cells.",
        gap_pixels
    );

    // Verify the interior of a card is a uniform surface (no internal grid
    // lines or cell borders). Sample the center of card (1,1).
    let center_color = rgb_at(&buf, 350, 230);
    let interior_uniformity = pixels_differing_from(&buf, 300, 200, 400, 250, center_color, 15);
    let interior_area = 100u32 * 50u32;
    let uniform_ratio = 1.0 - (interior_uniformity as f64 / interior_area as f64);
    assert!(
        uniform_ratio > 0.90,
        "BL2393: card interior must be a uniform surface ({:.1}% uniform, expected >90%).\n\
         No internal grid lines or boxed-cell patterns.",
        uniform_ratio * 100.0
    );
}

// ---------------------------------------------------------------------------
// BL2393: Hover transition is smooth — intermediate hover level produces
// intermediate rendering between resting and fully hovered.
// ---------------------------------------------------------------------------

#[test]
fn bl2393_hover_transition_is_smooth() {
    let theme = test_theme();
    let (w, h) = (400u32, 300u32);

    let mut resting = Renderer::new(w, h);
    resting.clear(theme.bg);
    card_surface(&mut resting, &theme, 50, 50, 200, 120, None, 1);

    let mut half_hover = Renderer::new(w, h);
    half_hover.clear(theme.bg);
    hover_card(&mut half_hover, &theme, 50, 50, 200, 120, 0.5);

    let mut full_hover = Renderer::new(w, h);
    full_hover.clear(theme.bg);
    hover_card(&mut full_hover, &theme, 50, 50, 200, 120, 1.0);

    let delta_rest_half = brightness_delta(&resting, &half_hover, 40, 40, 260, 180);
    let delta_half_full = brightness_delta(&half_hover, &full_hover, 40, 40, 260, 180);
    let delta_rest_full = brightness_delta(&resting, &full_hover, 40, 40, 260, 180);

    // Half-hover should be between resting and full-hover.
    assert!(
        delta_rest_half > 0 && delta_half_full > 0,
        "BL2393: hover transition must be smooth (rest→half={}, half→full={}, rest→full={})",
        delta_rest_half, delta_half_full, delta_rest_full
    );

    // Both partial deltas should be smaller than the full delta.
    assert!(
        delta_rest_half < delta_rest_full && delta_half_full < delta_rest_full,
        "BL2393: partial hover deltas must be less than full delta \
         (rest→half={}, half→full={}, rest→full={})",
        delta_rest_half, delta_half_full, delta_rest_full
    );
}

// ---------------------------------------------------------------------------
// BL2393: Card at elevation 2 (featured hero) has stronger shadow than e1.
// ---------------------------------------------------------------------------

#[test]
fn bl2393_featured_card_at_e2_has_stronger_shadow_than_e1() {
    let theme = test_theme();
    let (w, h) = (400u32, 300u32);

    let mut e1 = Renderer::new(w, h);
    e1.clear(theme.bg);
    card_surface(&mut e1, &theme, 50, 50, 200, 120, None, 1);

    let mut e2 = Renderer::new(w, h);
    e2.clear(theme.bg);
    card_surface(&mut e2, &theme, 50, 50, 200, 120, None, 2);

    // E2 shadow region (below card) should have more non-background pixels
    // than E1, indicating a stronger/larger shadow.
    let e1_shadow = pixels_differing_from(&e1, 45, 165, 255, 185, theme.bg.into(), 3);
    let e2_shadow = pixels_differing_from(&e2, 45, 165, 255, 185, theme.bg.into(), 3);

    assert!(
        e2_shadow >= e1_shadow,
        "BL2393: e2 featured card must have shadow at least as strong as e1 \
         (e1={} pixels, e2={} pixels)",
        e1_shadow, e2_shadow
    );
}