//! BL1161: System tray icons — legacy tray apps render in top bar tray area;
//! headless test asserts tray icon presence via non-background pixels.
use super::*;
use tiny_skia::Pixmap;

/// BL1161: a tray item's own pixmap renders visible non-background pixels
/// at the expected centred position within the 18 px slot. This exercises
/// the same scaled_tray_pixmap + blit path that draw_tray_icon uses when
/// an SNI item provides an IconPixmap.
#[test]
fn bl1161_tray_icon_pixmap_renders_non_background_pixels() {
    // Build a 4×4 solid-green RGBA pixmap (premultiplied).
    let green: Vec<u8> = std::iter::repeat([0u8, 200, 0, 255])
        .take(16)
        .flatten()
        .collect();
    let px = 18u32;
    let dst = scaled_tray_pixmap(4, 4, &green, px)
        .expect("BL1161: valid 4×4 RGBA must produce an 18×18 pixmap");

    // The fitted pixmap must contain non-transparent pixels in its centre.
    let mut non_bg = 0u32;
    for y in 0..px {
        for x in 0..px {
            if let Some(p) = dst.pixel(x, y) {
                if p.alpha() > 0 {
                    non_bg += 1;
                }
            }
        }
    }
    assert!(
        non_bg >= 100,
        "BL1161: tray icon pixmap must render ≥100 non-background pixels, got {non_bg}"
    );

    // Centre pixel must be the green we supplied (aspect-preserving fit of a
    // square source into a square destination fills the entire target).
    let centre = dst.pixel(px / 2, px / 2).expect("centre pixel must exist");
    assert_eq!(
        [centre.red(), centre.green(), centre.blue(), centre.alpha()],
        [0, 200, 0, 255],
        "BL1161: centre pixel must match source pixmap colour"
    );
}

/// BL1161: a wide tray pixmap is letterboxed (transparent bars top/bottom)
/// and still renders visible content in the horizontal band. Legacy tray
/// apps often supply non-square icons; the bar must display them without
/// distortion and with visible ink.
#[test]
fn bl1161_wide_tray_icon_renders_visible_content_with_letterbox() {
    // 8×2 red strip → fitted into 18×18 with transparent letterbox bands.
    let red: Vec<u8> = std::iter::repeat([255u8, 0, 0, 255])
        .take(16)
        .flatten()
        .collect();
    let px = 18u32;
    let dst = scaled_tray_pixmap(8, 2, &red, px)
        .expect("BL1161: valid 8×2 RGBA must produce an 18×18 pixmap");

    // Top row must be transparent (letterbox).
    let top_alpha = dst.pixel(px / 2, 0).map(|p| p.alpha()).unwrap_or(255);
    assert_eq!(
        top_alpha, 0,
        "BL1161: wide icon must have transparent letterbox at top"
    );

    // Centre row must contain visible red pixels.
    let mut visible = 0u32;
    for x in 0..px {
        if let Some(p) = dst.pixel(x, px / 2) {
            if p.alpha() > 0 && p.red() > 200 {
                visible += 1;
            }
        }
    }
    assert!(
        visible >= 8,
        "BL1161: wide icon centre row must have ≥8 visible red pixels, got {visible}"
    );
}

/// BL1161: blitting a tray pixmap onto a bar-sized canvas produces
/// non-background pixels at the expected icon position, simulating what
/// draw_tray_icon does after scaling. This verifies the full render path
/// from pixmap → bar canvas without requiring a live State/LoopHandle.
#[test]
fn bl1161_blit_places_tray_icon_onto_bar_canvas() {
    // 4×4 blue pixmap → scaled to 18×18 → blitted at (100, 5) on a 400×28 bar.
    let blue: Vec<u8> = std::iter::repeat([0u8, 0, 220, 255])
        .take(16)
        .flatten()
        .collect();
    let icon_px = 18u32;
    let icon = scaled_tray_pixmap(4, 4, &blue, icon_px)
        .expect("BL1161: must scale 4×4 to 18×18");

    let bar_w = 400u32;
    let bar_h = 28u32;
    let mut bar = Pixmap::new(bar_w, bar_h).expect("BL1161: bar pixmap");

    let ix = 100i32;
    let iy = 5i32;
    crate::app_icons::blit(&mut bar, &icon, ix, iy);

    // Count non-transparent pixels in the blit region.
    let mut ink = 0u32;
    for dy in 0..icon_px {
        for dx in 0..icon_px {
            let px = ix as u32 + dx;
            let py = iy as u32 + dy;
            if px < bar_w && py < bar_h {
                if let Some(p) = bar.pixel(px, py) {
                    if p.alpha() > 0 {
                        ink += 1;
                    }
                }
            }
        }
    }
    assert!(
        ink >= 100,
        "BL1161: blitted tray icon must produce ≥100 visible pixels on bar canvas, got {ink}"
    );

    // A pixel outside the blit region must remain transparent.
    let outside = bar.pixel(0, 0).map(|p| p.alpha()).unwrap_or(255);
    assert_eq!(
        outside, 0,
        "BL1161: bar canvas outside tray icon must remain transparent"
    );
}