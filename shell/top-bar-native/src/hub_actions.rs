//! BL1327: Hub quick actions use their own 20 logical px SVG role.
use crate::popover_data::Tile;
use sankasi_ui::theme::Rgb;
use std::{cell::RefCell, collections::HashMap};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

const SOURCES: [&str; 5] = [
    include_str!("../../../design/icons/topbar/nine-dots.svg"),
    include_str!("../../../design/icons/topbar/folder.svg"),
    include_str!("../../../design/icons/topbar/terminal.svg"),
    include_str!("../../../design/icons/topbar/settings.svg"),
    include_str!("../../../design/icons/topbar/shopping-bag.svg"),
];

const GLYPH_PX: f32 = 20.0;
thread_local! {
    static GLYPHS: RefCell<HashMap<(usize, u32, Rgb), Option<Pixmap>>> = RefCell::new(HashMap::new());
}

fn raster(index: usize, side: u32, color: Rgb) -> Option<Pixmap> {
    GLYPHS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > 128 {
            cache.clear();
        }
        cache
            .entry((index, side, color))
            .or_insert_with(|| {
                let source = SOURCES.get(index)?;
                let hex = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
                let tree = usvg::Tree::from_data(
                    source.replace("currentColor", &hex).as_bytes(),
                    &usvg::Options::default(),
                )
                .ok()?;
                let mut glyph = Pixmap::new(side, side)?;
                resvg::render(
                    &tree,
                    Transform::from_scale(
                        side as f32 / tree.size().width(),
                        side as f32 / tree.size().height(),
                    ),
                    &mut glyph.as_mut(),
                );
                Some(glyph)
            })
            .clone()
    })
}

/// Paint in the same centred 24 px slot used by the Hub layout, with a fixed
/// 20 px glyph. This does not apply the status bar's 16 px optical normalization.
/// Embedded assets keep packaged rendering independent of the working directory.
pub fn draw(pm: &mut Pixmap, index: usize, tile: Tile, color: Rgb, scale: f32) {
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let side = (GLYPH_PX * scale).round() as u32;
    let Some(glyph) = raster(index, side, color) else {
        log::warn!("missing Hub quick-action SVG {index}");
        return;
    };
    let x = ((tile.x + tile.w / 2.0 - GLYPH_PX / 2.0) * scale).round() as i32;
    let y = ((tile.y + 18.0 - GLYPH_PX / 2.0) * scale).round() as i32;
    pm.draw_pixmap(
        x,
        y,
        glyph.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

#[cfg(test)]
mod bl1411_tests {
    use super::*;
    #[allow(unused_imports)] // BL4845 warnings sweep
    use tiny_skia::Pixmap;

    /// BL1411: each hub quick-action icon rasterises to exactly 20×20 px at
    /// scale 1, sourced from design/icons/topbar/. Verifies all five icons
    /// produce visible pixels within the expected bounding box.
    #[test]
    fn bl1411_hub_quick_action_icons_are_20px_at_scale1() {
        let color: Rgb = [200, 200, 200];
        let scale = 1.0_f32;
        let side = (GLYPH_PX * scale).round() as u32; // 20

        for index in 0..SOURCES.len() {
            let glyph = raster(index, side, color)
                .unwrap_or_else(|| panic!("BL1411: icon {} must rasterise", index));

            assert_eq!(glyph.width(), side,
                "BL1411: icon {} pixmap width must be {} px, got {}",
                index, side, glyph.width());
            assert_eq!(glyph.height(), side,
                "BL1411: icon {} pixmap height must be {} px, got {}",
                index, side, glyph.height());

            // Collect non-transparent pixels to measure actual ink bounding box.
            let points: Vec<(u32, u32)> = (0..glyph.height())
                .flat_map(|y| (0..glyph.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| glyph.pixel(x, y).unwrap().alpha() > 0)
                .collect();

            assert!(!points.is_empty(),
                "BL1411: icon {} must produce visible pixels", index);

            let minx = points.iter().map(|p| p.0).min().unwrap();
            let maxx = points.iter().map(|p| p.0).max().unwrap();
            let miny = points.iter().map(|p| p.1).min().unwrap();
            let maxy = points.iter().map(|p| p.1).max().unwrap();

            let ink_w = maxx - minx + 1;
            let ink_h = maxy - miny + 1;

            // The SVG viewBox is 20×20, so ink should fill most of the canvas.
            // Allow ±2 px tolerance for anti-aliasing and stroke positioning.
            assert!(ink_w >= 16 && ink_w <= 20,
                "BL1411: icon {} ink width must be ~20 px, got {}", index, ink_w);
            assert!(ink_h >= 16 && ink_h <= 20,
                "BL1411: icon {} ink height must be ~20 px, got {}", index, ink_h);
        }
    }

    /// BL1411: hub quick-action icons scale correctly at scale 2, producing
    /// 40×40 physical pixmaps (20 logical × 2).
    #[test]
    fn bl1411_hub_quick_action_icons_scale_to_40px_at_scale2() {
        let color: Rgb = [200, 200, 200];
        let scale = 2.0_f32;
        let side = (GLYPH_PX * scale).round() as u32; // 40

        for index in 0..SOURCES.len() {
            let glyph = raster(index, side, color)
                .unwrap_or_else(|| panic!("BL1411: icon {} must rasterise at scale 2", index));

            assert_eq!(glyph.width(), side,
                "BL1411: icon {} pixmap width at scale 2 must be {} px, got {}",
                index, side, glyph.width());
            assert_eq!(glyph.height(), side,
                "BL1411: icon {} pixmap height at scale 2 must be {} px, got {}",
                index, side, glyph.height());

            // Verify visible pixels exist (icon rendered successfully).
            let has_pixels = glyph.pixels().iter().any(|p| p.alpha() > 0);
            assert!(has_pixels,
                "BL1411: icon {} must produce visible pixels at scale 2", index);
        }
    }

    /// BL1411: all five hub quick-action SVG sources exist and are valid
    /// 20×20 viewBox documents from design/icons/topbar/.
    #[test]
    fn bl1411_all_five_hub_icon_sources_exist_and_are_20px_svg() {
        assert_eq!(SOURCES.len(), 5,
            "BL1411: must have exactly 5 hub quick-action icons");

        for (index, source) in SOURCES.iter().enumerate() {
            // Each source must be valid SVG that parses successfully.
            let tree = usvg::Tree::from_data(
                source.as_bytes(),
                &usvg::Options::default(),
            ).unwrap_or_else(|_| panic!("BL1411: icon {} must be valid SVG", index));

            // SVG viewBox must be 20×20 per spec.
            assert_eq!((tree.size().width(), tree.size().height()), (20.0, 20.0),
                "BL1411: icon {} SVG must have 20×20 viewBox, got {}×{}",
                index, tree.size().width(), tree.size().height());
        }
    }
}
