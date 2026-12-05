//! BL1446: the app-menu icon is registered from design/icons/topbar/app-menu.svg, and no fallback square renders.
//! (The painter itself is covered by bl1302_app_menu_icon.rs; this test pins the registry entry to the asset file and
//! checks the rendered bar button against the solid-square fallback.)
use sankasi_top_bar_native::glyphs;

/// Centre-line extents (x0, y0, x1, y1) of the `<line>` elements in the SVG, in its 20-unit viewBox.
fn svg_line_extents(svg: &str) -> (f32, f32, f32, f32) {
    let attr = |tag: &str, name: &str| -> f32 {
        let key = format!("{name}=\"");
        let i = tag.find(&key).unwrap_or_else(|| panic!("{name} in {tag}")) + key.len();
        tag[i..i + tag[i..].find('"').unwrap()].parse().unwrap()
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut n = 0;
    for tag in svg.split("<line").skip(1) {
        let tag = &tag[..tag.find("/>").unwrap()];
        for (xk, yk) in [("x1", "y1"), ("x2", "y2")] {
            let (x, y) = (attr(tag, xk), attr(tag, yk));
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
        }
        n += 1;
    }
    assert_eq!(n, 3, "app-menu.svg is the three-line hamburger");
    (x0, y0, x1, y1)
}

#[test]
fn bl1446_registered_app_menu_geometry_is_the_svg_files_geometry() {
    assert!(sankasi_ui::fx::icon_exists("app-menu"), "app-menu is registered, so the bar never falls back");
    let svg = include_str!("../../../design/icons/topbar/app-menu.svg");
    let (x0, y0, x1, y1) = svg_line_extents(svg);
    let k = 24.0 / 20.0; // the registry's 24-unit canvas
    let (l, t, r, b) = sankasi_ui::fx::icon_bounds("app-menu").expect("registered path has bounds");
    for (got, want, what) in [(l, x0 * k, "left"), (t, y0 * k, "top"), (r, x1 * k, "right"), (b, y1 * k, "bottom")] {
        assert!((got - want).abs() <= 0.3, "registered {what} {got} vs the SVG file's {want}");
    }
}

#[test]
fn bl1446_bar_glyph_is_three_thin_bars_not_a_filled_square() {
    for scale in [1.0f32, 1.5, 2.0] {
        let size = (40.0 * scale).ceil() as u32;
        let mut pm = tiny_skia::Pixmap::new(size, size).unwrap();
        assert!(glyphs::draw_app_menu_glyph(&mut pm, 20.0, 20.0, [240, 242, 248], 1.0, scale));
        let ink: Vec<(u32, u32)> = (0..size).flat_map(|y| (0..size).map(move |x| (x, y)))
            .filter(|&(x, y)| pm.pixel(x, y).unwrap().alpha() >= 128).collect();
        assert!(!ink.is_empty(), "something is drawn at {scale}x");
        let (minx, maxx) = (ink.iter().map(|p| p.0).min().unwrap(), ink.iter().map(|p| p.0).max().unwrap());
        let (miny, maxy) = (ink.iter().map(|p| p.1).min().unwrap(), ink.iter().map(|p| p.1).max().unwrap());
        let area = ((maxx - minx + 1) * (maxy - miny + 1)) as f32;
        assert!(ink.len() as f32 / area < 0.45, "ink fills {:.0}% of its box at {scale}x: a solid square fallback", 100.0 * ink.len() as f32 / area);
        // rows without ink between the bars: three bars, not one block
        let rows: std::collections::BTreeSet<u32> = ink.iter().map(|p| p.1).collect();
        let gaps = (miny..=maxy).filter(|y| !rows.contains(y)).count();
        assert!(gaps as f32 >= 4.0 * scale, "gaps between the bars at {scale}x: {gaps}");
    }
}
