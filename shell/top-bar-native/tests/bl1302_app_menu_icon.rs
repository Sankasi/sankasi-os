//! BL1302: exercise the same icon painter as both native bar paths.
use sankasi_top_bar_native::glyphs;

#[test]
fn bl1302_registered_vector_matches_the_supplied_svg_pixels() {
    let svg = include_str!("../../../design/icons/topbar/app-menu.svg")
        .replace("currentColor", "#FFFFFF");
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).unwrap();
    for size in [24, 48, 80] {
        let mut source = tiny_skia::Pixmap::new(size, size).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(size as f32 / 20.0, size as f32 / 20.0),
            &mut source.as_mut(),
        );
        let mut actual = tiny_skia::Pixmap::new(size, size).unwrap();
        sankasi_ui::fx::icon(
            &mut actual,
            sankasi_ui::node::Rect {
                x: 0.0,
                y: 0.0,
                w: size as f32,
                h: size as f32,
            },
            &sankasi_ui::fx::Icon {
                name: "app-menu".into(),
                color: [255; 3],
                // 20-unit SVG normalised to the registry's 24-unit canvas.
                stroke: 1.5 * 24.0 / 20.0,
            },
            None,
        );
        assert!(source.pixels().iter().any(|p| p.alpha() > 0));
        let difference = source
            .pixels()
            .iter()
            .zip(actual.pixels())
            .map(|(a, b)| a.alpha().abs_diff(b.alpha()))
            .max()
            .unwrap();
        assert!(difference <= 2, "registered path and round caps must match the actual SVG raster at {size}px, alpha difference {difference}");
    }
}

fn bands(pm: &tiny_skia::Pixmap, threshold: u8) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = None;
    for y in 0..pm.height() {
        let ink = (0..pm.width()).any(|x| pm.pixel(x, y).unwrap().alpha() >= threshold);
        match (start, ink) {
            (None, true) => start = Some(y),
            (Some(top), false) => {
                out.push((top, y));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(top) = start {
        out.push((top, pm.height()));
    }
    out
}

#[test]
fn bl1302_app_menu_renders_the_asset_three_bars_without_a_square_fallback() {
    assert!(
        sankasi_ui::fx::icon_exists("app-menu"),
        "register the explicit app-menu asset"
    );
    let svg = include_str!("../../../design/icons/topbar/app-menu.svg")
        .replace("currentColor", "#FFFFFF");
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).unwrap();
    let mut source = tiny_skia::Pixmap::new(80, 80).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(4.0, 4.0),
        &mut source.as_mut(),
    );
    let source_bands = bands(&source, 128);
    assert_eq!(
        source_bands.len(),
        3,
        "the assigned SVG is three horizontal strokes"
    );
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for colour in [[240, 242, 248], [24, 28, 36]] {
            for opacity in [1.0, 0.5] {
                let size = (40.0 * scale).ceil() as u32;
                let mut frame = tiny_skia::Pixmap::new(size, size).unwrap();
                assert!(glyphs::draw_app_menu_glyph(
                    &mut frame, 20.0, 20.0, colour, opacity, scale
                ));
                // Compare the same intrinsic half-coverage mask in both states.
                let threshold = (128.0 * opacity).round() as u8;
                let actual = bands(&frame, threshold);
                assert_eq!(
                    actual.len(),
                    source_bands.len(),
                    "three distinct bars at scale {scale}, opacity {opacity}"
                );
                let centres: Vec<_> = actual.iter().map(|(a, b)| (a + b) as f32 / 2.0).collect();
                assert!(
                    ((centres[1] - centres[0]) - (centres[2] - centres[1])).abs() <= 1.0,
                    "the source's evenly spaced bars retain their geometry"
                );
                let mut left = size;
                let mut right = 0;
                for &(top, bottom) in &actual {
                    for y in top..bottom {
                        let xs: Vec<_> = (0..size)
                            .filter(|&x| frame.pixel(x, y).unwrap().alpha() >= threshold)
                            .collect();
                        if let (Some(a), Some(b)) = (xs.first(), xs.last()) {
                            left = left.min(*a);
                            right = right.max(*b + 1);
                        }
                    }
                }
                assert!(
                    ((right - left) as f32 / scale - 18.0).abs() <= 1.0,
                    "retain native bar optical size"
                );
                assert!(
                    ((left + right) as f32 / 2.0 - 20.0 * scale).abs() <= 1.0,
                    "horizontal centring"
                );
                assert!(
                    ((centres[0] + centres[2]) / 2.0 - 20.0 * scale).abs() <= 1.0,
                    "vertical centring"
                );
            }
        }
    }
}
