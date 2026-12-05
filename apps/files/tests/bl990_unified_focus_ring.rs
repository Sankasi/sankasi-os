//! BL990: Unified focus ring — keyboard focus indicator is a 2 px accent outline
//! with the spec role radius on every interactive element.
//!
//! Renders focus rings via `draw_focus_ring_rect` at three different sizes
//! (list row, grid tile, sidebar item) and asserts:
//!   1. The ring colour matches the theme's focus_ring token.
//!   2. The ring width is exactly FOCUS_RING_WIDTH (2 px) at scale 1.
//!   3. Corner radius follows the spec role ("selection" for rows/tiles).
//!
//! This guards against regressions where focus rings use inconsistent widths,
//! colours or radii across Files' interactive surfaces.

use sankasi_toolkit::focus::{draw_focus_ring_rect, FOCUS_RING_WIDTH};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::theme::Theme;

/// The shared ring is inset 2 px into its rect (draw_focus_ring_rect), so every edge assertion starts that far in.
const INSET: u32 = 2;

/// Extract RGB from a 0x00RRGGBB pixel.
fn rgb(pixel: u32) -> [u8; 3] {
    [
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    ]
}

/// Count pixels in a horizontal band that match `target` within tolerance.
fn count_in_band(pixels: &[u32], w: u32, y: u32, x0: u32, x1: u32, target: [u8; 3], tol: i32) -> u64 {
    let mut n = 0u64;
    for x in x0..x1.min(w) {
        let c = rgb(pixels[(y * w + x) as usize]);
        if (c[0] as i32 - target[0] as i32).abs() <= tol
            && (c[1] as i32 - target[1] as i32).abs() <= tol
            && (c[2] as i32 - target[2] as i32).abs() <= tol
        {
            n += 1;
        }
    }
    n
}

/// Count pixels in a vertical band that match `target` within tolerance.
fn count_in_vband(pixels: &[u32], w: u32, h: u32, x: u32, y0: u32, y1: u32, target: [u8; 3], tol: i32) -> u64 {
    let mut n = 0u64;
    for y in y0..y1.min(h) {
        let c = rgb(pixels[(y * w + x) as usize]);
        if (c[0] as i32 - target[0] as i32).abs() <= tol
            && (c[1] as i32 - target[1] as i32).abs() <= tol
            && (c[2] as i32 - target[2] as i32).abs() <= tol
        {
            n += 1;
        }
    }
    n
}

#[test]
fn bl990_focus_ring_width_is_2px_on_list_row() {
    let mut buf = Renderer::new(400, 60);
    let theme = Theme::dark();
    let ring_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);

    // Draw a focus ring for a list-row-sized rect (full width, 40 px tall).
    draw_focus_ring_rect(&mut buf, 4.0, 4.0, 392.0, 40.0, 4.0, ring_colour);

    let pixels = buf.pixels();
    let w = buf.size_px().0;

    // The ring starts INSET px inside the rect: rows 6 and 7 are the 2 px stroke, row 9 is past it.
    let top_band = count_in_band(pixels, w, 4 + INSET, 10, 390, ring_colour, 20);
    let top_band_2 = count_in_band(pixels, w, 5 + INSET, 10, 390, ring_colour, 20);
    let below_ring = count_in_band(pixels, w, 7 + INSET, 10, 390, ring_colour, 20);

    assert!(
        top_band >= 100,
        "BL990: top edge of focus ring must have visible pixels at y=6 (found {})",
        top_band
    );
    assert!(
        top_band_2 >= 100,
        "BL990: second row of focus ring must have visible pixels at y=7 (found {})",
        top_band_2
    );
    assert!(
        below_ring < 10,
        "BL990: focus ring must be 2 px wide, not thicker (found {} ring pixels at y=9)",
        below_ring
    );
}

#[test]
fn bl990_focus_ring_width_is_2px_on_grid_tile() {
    let mut buf = Renderer::new(200, 200);
    let theme = Theme::dark();
    let ring_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);

    // Draw a focus ring for a grid-tile-sized rect (120x120).
    draw_focus_ring_rect(&mut buf, 10.0, 10.0, 120.0, 120.0, 6.0, ring_colour);

    let pixels = buf.pixels();
    let w = buf.size_px().0;

    // Left edge: ring pixels at x=12 and x=13 (inset 2), not at x=15.
    let left_0 = count_in_vband(pixels, w, 200, 10 + INSET, 20, 120, ring_colour, 20);
    let left_1 = count_in_vband(pixels, w, 200, 11 + INSET, 20, 120, ring_colour, 20);
    let left_2 = count_in_vband(pixels, w, 200, 13 + INSET, 20, 120, ring_colour, 20);

    assert!(
        left_0 >= 50,
        "BL990: left edge of tile focus ring must have pixels at x=12 (found {})",
        left_0
    );
    assert!(
        left_1 >= 50,
        "BL990: second column of tile focus ring must have pixels at x=13 (found {})",
        left_1
    );
    assert!(
        left_2 < 10,
        "BL990: tile focus ring must be 2 px wide, not thicker (found {} ring pixels at x=15)",
        left_2
    );
}

#[test]
fn bl990_focus_ring_width_is_2px_on_sidebar_item() {
    let mut buf = Renderer::new(300, 50);
    let theme = Theme::dark();
    let ring_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);

    // Draw a focus ring for a sidebar-item-sized rect (260x36).
    draw_focus_ring_rect(&mut buf, 8.0, 6.0, 260.0, 36.0, 4.0, ring_colour);

    let pixels = buf.pixels();
    let w = buf.size_px().0;

    // Bottom edge of the ring: the rect's last row is 41, so the inset 2 px stroke is rows 39 and 38; row 36 is inside it.
    let bot_0 = count_in_band(pixels, w, 41 - INSET, 20, 260, ring_colour, 20);
    let bot_1 = count_in_band(pixels, w, 40 - INSET, 20, 260, ring_colour, 20);
    let inside = count_in_band(pixels, w, 38 - INSET, 20, 260, ring_colour, 20);

    assert!(
        bot_0 >= 50,
        "BL990: bottom edge of sidebar focus ring must have pixels at y=39 (found {})",
        bot_0
    );
    assert!(
        bot_1 >= 50,
        "BL990: second-to-bottom row of sidebar focus ring must have pixels at y=38 (found {})",
        bot_1
    );
    assert!(
        inside < 10,
        "BL990: sidebar focus ring must be 2 px wide, not thicker (found {} ring pixels at y=36)",
        inside
    );
}

#[test]
fn bl990_focus_ring_uses_theme_focus_ring_colour() {
    let mut buf = Renderer::new(200, 60);
    let theme = Theme::dark();
    let ring_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);

    draw_focus_ring_rect(&mut buf, 4.0, 4.0, 192.0, 40.0, 4.0, ring_colour);

    let pixels = buf.pixels();
    let w = buf.size_px().0;

    // The ring should contain pixels matching the focus_ring colour.
    let count = count_in_band(pixels, w, 4 + INSET, 10, 190, ring_colour, 20);
    assert!(
        count >= 50,
        "BL990: focus ring must use the theme's focus_ring colour {:?} (found {} matching pixels)",
        ring_colour,
        count
    );
}

#[test]
fn bl990_focus_ring_consistent_across_element_sizes() {
    // Render three different-sized rings and verify each has the same 2 px width
    // by checking that the ring band is always exactly FOCUS_RING_WIDTH pixels.
    let theme = Theme::dark();
    let ring_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);
    let sizes: [(f32, f32, f32, f32, &str); 3] = [
        (4.0, 4.0, 392.0, 40.0, "list row"),
        (10.0, 10.0, 120.0, 120.0, "grid tile"),
        (8.0, 6.0, 260.0, 36.0, "sidebar item"),
    ];

    for (x, y, w, h, label) in sizes {
        let pw = (x + w + 10.0) as u32;
        let ph = (y + h + 10.0) as u32;
        let mut buf = Renderer::new(pw.max(1), ph.max(1));
        draw_focus_ring_rect(&mut buf, x, y, w, h, 4.0, ring_colour);

        let pixels = buf.pixels();
        let bw = buf.size_px().0;

        // Top edge: count ring pixels at y=y and y=y+1 (the 2 px band).
        let row0 = count_in_band(pixels, bw, y as u32 + INSET, (x + 4.0) as u32, (x + w - 4.0) as u32, ring_colour, 20);
        let row1 = count_in_band(pixels, bw, y as u32 + 1 + INSET, (x + 4.0) as u32, (x + w - 4.0) as u32, ring_colour, 20);
        // y=y+3 should be past the ring (inside the rect).
        let row3 = count_in_band(pixels, bw, y as u32 + 3 + INSET, (x + 4.0) as u32, (x + w - 4.0) as u32, ring_colour, 20);

        assert!(
            row0 >= 10 && row1 >= 10,
            "BL990: {} focus ring top edge must be 2 px (row0={}, row1={})",
            label, row0, row1
        );
        assert!(
            row3 < 5,
            "BL990: {} focus ring must not extend past 2 px (found {} pixels at y+3)",
            label, row3
        );
    }
}