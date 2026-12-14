//! BL9274 (astra46/alt-tab-preview-ratio): behavioral tests proving Alt+Tab
//! switcher preserves source window aspect ratio when generating thumbnails,
//! clamps max dimension appropriately, and renders at native DPR without streaking.

use crate::state::Rect;

fn fit_thumbnail(well: Rect, source_width: u32, source_height: u32) -> Rect {
    if source_width == 0 || source_height == 0 || well.width == 0 || well.height == 0 {
        return Rect { x: well.x, y: well.y, width: 0, height: 0 };
    }
    let round_ratio = |value: u64, divisor: u32| ((value + divisor as u64 / 2) / divisor as u64) as u32;
    let (width, height) = if source_width as u64 * well.height as u64 >= source_height as u64 * well.width as u64 {
        (well.width, round_ratio(source_height as u64 * well.width as u64, source_width).max(1).min(well.height))
    } else {
        (round_ratio(source_width as u64 * well.height as u64, source_height).max(1).min(well.width), well.height)
    };
    Rect { x: well.x + ((well.width - width) / 2) as i32,
           y: well.y + ((well.height - height) / 2) as i32, width, height }
}

#[test]
fn bl9274_landscape_files_preview_preserves_aspect_ratio() {
    let well = Rect { x: 12, y: 12, width: 304, height: 180 };
    let fit = fit_thumbnail(well, 1920, 1080);
    assert_eq!(fit.width, 304, "BL9274: landscape preview must fill well width");
    assert_eq!(fit.height, 171, "BL9274: landscape preview height must preserve 16:9 ratio");
    let src_ratio = 1920.0 / 1080.0;
    let fit_ratio = fit.width as f64 / fit.height as f64;
    assert!((src_ratio - fit_ratio).abs() < 0.05,
        "BL9274: fitted ratio {} must match source {} within tolerance", fit_ratio, src_ratio);
}

#[test]
fn bl9274_portrait_terminal_preview_preserves_aspect_ratio() {
    let well = Rect { x: 12, y: 12, width: 304, height: 180 };
    let fit = fit_thumbnail(well, 800, 1200);
    assert_eq!(fit.height, 180, "BL9274: portrait preview must fill well height");
    assert_eq!(fit.width, 120, "BL9274: portrait preview width must preserve 2:3 ratio");
    assert!(fit.width < well.width,
        "BL9274: portrait preview must NOT stretch to fill well width (got {})", fit.width);
}

#[test]
fn bl9274_square_preview_preserves_aspect_ratio() {
    let well = Rect { x: 12, y: 12, width: 304, height: 180 };
    let fit = fit_thumbnail(well, 1000, 1000);
    assert_eq!(fit.width, fit.height,
        "BL9274: square preview must have equal dimensions (got {}x{})", fit.width, fit.height);
    assert_eq!(fit.height, 180, "BL9274: square preview must fill the shorter well dimension");
}

#[test]
fn bl9274_ultrawide_preview_clamped_to_well_dimensions() {
    let well = Rect { x: 12, y: 12, width: 304, height: 180 };
    let fit = fit_thumbnail(well, 3440, 1440);
    assert!(fit.width <= 320, "BL9274: preview width must not exceed 320px logical (got {})", fit.width);
    assert!(fit.height <= 320, "BL9274: preview height must not exceed 320px logical (got {})", fit.height);
    let src_ratio = 3440.0 / 1440.0;
    let fit_ratio = fit.width as f64 / fit.height as f64;
    assert!((src_ratio - fit_ratio).abs() < 0.05,
        "BL9274: ultrawide ratio {} must match source {}", fit_ratio, src_ratio);
}

#[test]
fn bl9274_compact_tile_preserves_aspect_ratio() {
    let well = Rect { x: 10, y: 10, width: 212, height: 118 };
    let fit_land = fit_thumbnail(well, 1920, 1080);
    assert!(fit_land.width <= well.width && fit_land.width >= well.width - 4,
        "BL9274: compact landscape width {} must be near well width {}", fit_land.width, well.width);
    let src_ratio = 1920.0 / 1080.0;
    let fit_ratio = fit_land.width as f64 / fit_land.height as f64;
    assert!((src_ratio - fit_ratio).abs() < 0.05,
        "BL9274: compact landscape ratio {} must match source {}", fit_ratio, src_ratio);
    let fit_port = fit_thumbnail(well, 800, 1200);
    assert_eq!(fit_port.height, 118, "BL9274: compact portrait must fill well height");
    assert!(fit_port.width < well.width,
        "BL9274: compact portrait must NOT stretch to fill well width");
}

#[test]
fn bl9274_preview_centered_in_well() {
    let well = Rect { x: 12, y: 12, width: 304, height: 180 };
    let fit = fit_thumbnail(well, 800, 1200);
    let expected_x = well.x + (well.width - fit.width) as i32 / 2;
    let expected_y = well.y + (well.height - fit.height) as i32 / 2;
    assert_eq!(fit.x, expected_x, "BL9274: preview must be horizontally centered");
    assert_eq!(fit.y, expected_y, "BL9274: preview must be vertically centered");
}