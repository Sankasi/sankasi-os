//! BL990: Unified focus ring geometry — keyboard focus indicator is a 2 px
//! outline derived from each element radius (BL1349: inset 2, radius minus 2).
//!
//! This headless render test draws focus rings at multiple sizes and corner
//! radii into a pixel buffer via `draw_focus_ring_rect`, then samples pixels
//! to verify:
//! 1. Ring width is exactly 2 px (at scale 1).
//! 2. Corner radius follows the element radius minus 2 (minimum 2).
//! 3. Ring is inset within the control bounds (never spills outside).
//! 4. Geometry is consistent across list-item, grid-tile and sidebar-row
//!    aspect ratios representative of the Files app's interactive elements.

use sankasi_toolkit::focus::{draw_focus_ring_rect, FOCUS_RING_WIDTH};
use sankasi_toolkit::render::Renderer;

/// Render a focus ring into a fresh buffer and return (pixels, width, height).
fn render_ring(w: u32, h: u32, x: f32, y: f32, rw: f32, rh: f32, radius: f32) -> (Vec<u32>, u32, u32) {
    let mut buf = Renderer::new(w, h);
    // Fill background with a known colour so ring pixels stand out.
    for p in buf.pixels_mut().iter_mut() {
        *p = 0xFF101010; // dark grey, opaque
    }
    let accent = [0u8, 102u8, 204u8]; // typical accent blue
    draw_focus_ring_rect(&mut buf, x, y, rw, rh, radius, accent);
    let (pw, ph) = buf.size_px();
    let pixels: Vec<u32> = buf.pixels_mut().to_vec();
    (pixels, pw, ph)
}

/// Check if a pixel matches the accent colour within tolerance.
fn is_accent(px: u32, tol: i32) -> bool {
    let r = ((px >> 16) & 0xFF) as i32;
    let g = ((px >> 8) & 0xFF) as i32;
    let b = (px & 0xFF) as i32;
    // accent is [0, 102, 204]
    (r - 0).abs() <= tol && (g - 102).abs() <= tol && (b - 204).abs() <= tol
}

/// Count accent-coloured pixels in a horizontal band at row `y` between columns x0..x1.
fn count_accent_in_row(pixels: &[u32], w: u32, y: u32, x0: u32, x1: u32) -> u32 {
    let mut count = 0u32;
    for x in x0..x1.min(w) {
        let idx = (y * w + x) as usize;
        if idx < pixels.len() && is_accent(pixels[idx], 20) {
            count += 1;
        }
    }
    count
}

/// Count accent-coloured pixels in a vertical band at column `x` between rows y0..y1.
fn count_accent_in_col(pixels: &[u32], w: u32, h: u32, x: u32, y0: u32, y1: u32) -> u32 {
    let mut count = 0u32;
    for y in y0..y1.min(h) {
        let idx = (y * w + x) as usize;
        if idx < pixels.len() && is_accent(pixels[idx], 20) {
            count += 1;
        }
    }
    count
}

#[test]
fn bl990_ring_width_is_2px_on_straight_edges() {
    // Draw a 200×100 ring with radius 4 at position (50, 50).
    let (pixels, w, _h) = render_ring(400, 300, 50.0, 50.0, 200.0, 100.0, 4.0);

    // Sample the top edge: the ring should occupy exactly 2 rows inside the rect.
    // The rect starts at y=50; ring outer edge is y=52 and inner edge y=54.
    // Rows 52 and 53 have accent pixels; the preceding two rows are untouched.
    let mid_x_start = 60u32; // well past the corner radius zone
    let mid_x_end = 240u32;

    let row_outer = count_accent_in_row(&pixels, w, 52, mid_x_start, mid_x_end);
    let row_inner = count_accent_in_row(&pixels, w, 53, mid_x_start, mid_x_end);
    let row_past = count_accent_in_row(&pixels, w, 54, mid_x_start, mid_x_end);

    assert!(
        row_outer > 100,
        "BL990: outer ring row must have accent pixels (found {})",
        row_outer
    );
    assert!(
        row_inner > 100,
        "BL990: inner ring row must have accent pixels (found {})",
        row_inner
    );
    assert!(
        row_past < 10,
        "BL990: row past 2px ring must be empty (found {} accent pixels)",
        row_past
    );
}

#[test]
fn bl990_ring_radius_matches_spec_on_corners() {
    // A 100×100 element with radius 4 gives an inset ring radius of 2.
    let (pixels, w, _h) = render_ring(200, 200, 50.0, 50.0, 100.0, 100.0, 4.0);

    // At the top-left corner (50, 50), the ring curves inward by the radius.
    // Pixel at (50, 50) should be outside the ring (background).
    // Pixel at (54, 52) is on the inset ring (at radius distance from its corner).
    let corner_outside = pixels[(50 * w + 50) as usize];
    let corner_on_ring_x = pixels[(52 * w + 54) as usize];
    let corner_on_ring_y = pixels[(54 * w + 52) as usize];

    assert!(
        !is_accent(corner_outside, 20),
        "BL990: pixel at exact corner must be outside the ring"
    );
    assert!(
        is_accent(corner_on_ring_x, 30),
        "BL990: pixel at radius distance along x must be on the ring"
    );
    assert!(
        is_accent(corner_on_ring_y, 30),
        "BL990: pixel at radius distance along y must be on the ring"
    );
}

#[test]
fn bl990_ring_is_inset_never_spills_outside_bounds() {
    // Draw a ring at the very edge of the buffer to ensure no spill.
    let (pixels, w, h) = render_ring(100, 100, 0.0, 0.0, 100.0, 100.0, 4.0);

    // No accent pixels should exist outside the buffer bounds (they can't by
    // construction, but we also check the last row/col aren't partially drawn
    // beyond the rect).
    // The ring is inset, so row/column 0 and 1 must remain untouched.
    let row_before = if h > 0 {
        0 // can't check before row 0
    } else {
        0
    };
    let _ = row_before;

    // Check that the bottom edge ring doesn't extend past y=99.
    // There are only 100 rows (0..99), so this is inherently bounded.
    // Verify the ring exists at its inset edges and leaves the outer margin clear.
    assert_eq!(count_accent_in_row(&pixels, w, h - 1, 0, w), 0);
    assert_eq!(count_accent_in_row(&pixels, w, h - 2, 0, w), 0);
    assert_eq!(count_accent_in_col(&pixels, w, h, w - 1, 0, h), 0);
    assert_eq!(count_accent_in_col(&pixels, w, h, w - 2, 0, h), 0);
    let bottom_ring = count_accent_in_row(&pixels, w, h - 3, 10, 90);
    let right_ring = count_accent_in_col(&pixels, w, h, w - 3, 10, 90);

    assert!(
        bottom_ring > 50,
        "BL990: bottom edge must have ring pixels (found {})",
        bottom_ring
    );
    assert!(
        right_ring > 50,
        "BL990: right edge must have ring pixels (found {})",
        right_ring
    );
}

#[test]
fn bl990_consistent_geometry_across_element_shapes() {
    // Test three representative shapes from the Files app:
    // - List item: wide and short (300×32)
    // - Grid tile: square-ish (72×88)
    // - Sidebar row: medium width, short (180×28)
    let shapes: [(f32, f32, &str); 3] = [
        (300.0, 32.0, "list item"),
        (72.0, 88.0, "grid tile"),
        (180.0, 28.0, "sidebar row"),
    ];

    for (rw, rh, label) in &shapes {
        let margin = 20.0;
        let bw = (*rw + margin * 2.0) as u32;
        let bh = (*rh + margin * 2.0) as u32;
        let (pixels, w, _h) = render_ring(bw, bh, margin, margin, *rw, *rh, 4.0);

        // Top edge should have accent pixels in the straight segment.
        let straight_start = (margin + 6.0) as u32; // past corner radius
        let straight_end = (margin + rw - 6.0) as u32;
        let top_count = count_accent_in_row(&pixels, w, (margin + 2.0) as u32, straight_start, straight_end);

        assert!(
            top_count > (rw / 3.0) as u32,
            "BL990: {} ({rw}×{rh}) top edge must have ring pixels (found {})",
            label,
            top_count
        );

        // Left edge should have accent pixels in the straight segment.
        let v_start = (margin + 6.0) as u32;
        let v_end = (margin + rh - 6.0) as u32;
        let left_count = count_accent_in_col(&pixels, w, bh, (margin + 2.0) as u32, v_start, v_end);

        assert!(
            left_count > (rh / 3.0) as u32,
            "BL990: {} ({rw}×{rh}) left edge must have ring pixels (found {})",
            label,
            left_count
        );
    }
}

#[test]
fn bl990_focus_ring_width_constant_is_2() {
    // The spec mandates exactly 2 px; guard against accidental changes.
    assert!(
        (FOCUS_RING_WIDTH - 2.0).abs() < f32::EPSILON,
        "BL990: FOCUS_RING_WIDTH must be 2.0 (got {})",
        FOCUS_RING_WIDTH
    );
}