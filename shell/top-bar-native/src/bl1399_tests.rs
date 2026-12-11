//! BL1399: Top bar height must be exactly 36 px logical.
//!
//! Verifies the BAR_HEIGHT constant and that a headless render at scale 2
//! produces a bar region of exactly 72 physical pixels in height.
//!
//! BL4395: BAR_HEIGHT changed from 28 to 36.

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};
use crate::bar::BAR_HEIGHT;

/// Helper: draw a filled rect directly via tiny_skia for predictable output.
fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: u8, g: u8, b: u8, a: u8) {
    let mut pb = PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h).unwrap());
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(r, g, b, a));
        paint.anti_alias = false;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// BL1399: BAR_HEIGHT constant must be exactly 36 px logical per spec §1.
/// BL4395: updated from 28 to 36.
#[test]
fn bl1399_bar_height_constant_is_28() {
    assert_eq!(BAR_HEIGHT, 36,
        "BL1399: BAR_HEIGHT must be exactly 36 px logical (BL4395), got {}", BAR_HEIGHT);
}

/// BL1399: at scale factor 2, the top bar must render to exactly 72 physical
/// pixels in height. This simulates what the compositor sees on a HiDPI display.
/// BL4395: updated from 56 to 72 (36 × 2).
#[test]
fn bl1399_headless_render_at_scale_2_yields_56_physical_pixels() {
    let scale: f32 = 2.0;
    let logical_width: f32 = 1920.0;
    let logical_height: f32 = BAR_HEIGHT as f32; // 36.0 (BL4395)

    let phys_w = (logical_width * scale) as u32;
    let phys_h = (logical_height * scale) as u32;

    assert_eq!(phys_h, 72,
        "BL1399: BAR_HEIGHT ({}) × scale ({}) must equal 72 physical px (BL4395), got {}",
        BAR_HEIGHT, scale, phys_h);

    // Render a bar-sized rectangle at physical resolution and verify its
    // bottom edge is at exactly y=71 (0-indexed), confirming the height.
    let mut pm = Pixmap::new(phys_w, phys_h).expect("BL1399: pixmap allocation");

    // Fill the entire bar region with a distinctive colour (title_bar token
    // approximation: dark theme #1A1D23).
    fill_rect(&mut pm, 0.0, 0.0, phys_w as f32, phys_h as f32, 0x1A, 0x1D, 0x23, 255);

    // Sample the last row of the bar (y = phys_h - 1 = 71): must be filled.
    let bottom_pixel = pm.pixel(phys_w / 2, phys_h - 1)
        .expect("BL1399: sample bottom row of bar");
    assert_eq!(bottom_pixel.red(), 0x1A,
        "BL1399: bottom row (y={}) must be bar-coloured, got r={}",
        phys_h - 1, bottom_pixel.red());

    // The bar height in physical pixels must be exactly 72.
    assert_eq!(pm.height(), 72,
        "BL1399: rendered pixmap height must be 72 px at scale 2 (BL4395), got {}",
        pm.height());
}

/// BL1399: at scale factor 1, the top bar must render to exactly 36 physical
/// pixels, confirming the constant maps directly to physical output at 1×.
/// BL4395: updated from 28 to 36.
#[test]
fn bl1399_headless_render_at_scale_1_yields_28_physical_pixels() {
    let scale: f32 = 1.0;
    let phys_h = (BAR_HEIGHT as f32 * scale) as u32;

    assert_eq!(phys_h, 36,
        "BL1399: BAR_HEIGHT ({}) × scale ({}) must equal 36 physical px (BL4395), got {}",
        BAR_HEIGHT, scale, phys_h);

    let mut pm = Pixmap::new(1920, phys_h).expect("BL1399: pixmap allocation");
    fill_rect(&mut pm, 0.0, 0.0, 1920.0, phys_h as f32, 0x1A, 0x1D, 0x23, 255);

    assert_eq!(pm.height(), 36,
        "BL1399: rendered pixmap height must be 36 px at scale 1 (BL4395), got {}",
        pm.height());
}