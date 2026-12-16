//! BL2917: icon borders snap to the physical pixel grid at 2x. The launcher's folder glyph is the icon with a drawn border (a 1 px ring
//! round a glass fill): rendered at scale 2 its 32 px square must start on an even physical pixel, measure exactly 64 x 64 physical
//! pixels (its four mini icons used to spill ten logical pixels outside it), and its ring must be two whole physical pixels with no
//! half-covered row or column outside it. The tile geometry that
//! places every icon (the launcher's columns and the dock's slots) is whole logical pixels, so every icon origin is even at 2x.
use super::*;
use sankasi_ui::theme::Theme;

fn folder_launcher(theme: &Theme, apps: &[sankasi_app_discovery::DiscoveredApp], scale: f32) -> Pixmap {
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut pm = Pixmap::new((584.0 * scale) as u32, (480.0 * scale) as u32).unwrap();
    let mut ctx = LauncherCtx {
        text: &mut text,
        icons: &mut icons,
        apps,
        query: "",
        tab: 0,
        recents: &[],
        scroll: 0.0,
        scrolling: false, scroll_to: None,
        hover: None,
        press: None,
        selected_raw: -1,
        running: vec![],
        reduce_motion: true,
        fg: theme.fg,
        mut_: theme.mut_,
        accent: theme.accent,
        hover_c: theme.hover,
        sel: SelectionSpec::from_theme(theme),
        menu_edge_alpha: material_value("popover", "edge_alpha", theme.dark, 0.12),
        menu: None,
        menu_hover: None,
        menu_pinned: false,
        info: None,
        panel: theme.panel,
        line: theme.token("border").unwrap_or(theme.line),
        rows: vec![],
        drag: None,
        combine: None,
        folders: vec![("Work".to_string(), vec![(String::new(), "a".to_string()), (String::new(), "b".to_string())])],
        folder: None,
        shelf: None,
        shelf_hover: None,
        shelf_press: None,
        shelf_focus: None,
        launching: None,
        error: None,
        danger: [200, 60, 60],
        updates_badge: None,
                hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, scale);
    pm
}

fn app(id: &str) -> sankasi_app_discovery::DiscoveredApp {
    sankasi_app_discovery::DiscoveredApp { app_id: id.into(), name: id.into(), generic_name: None, icon: String::new(), exec: "true".into(), actions: vec![], categories: vec![] }
}

#[test]
fn bl2917_every_launcher_tile_places_its_icon_on_a_whole_physical_pixel_at_2x() {
    // the spec's 584 px popup, the seven columns and their rows: every icon origin is a whole logical pixel, so an even physical one at 2x
    let pw = 584.0;
    for vi in 0..28 {
        let (tx, ty, tw, _) = crate::launcher_grid::tile_rect(vi, pw);
        let (ix, iy) = (tx + (tw - crate::launcher_grid::ICON_PX) / 2.0, ty + crate::launcher_grid::ICON_TOP);
        for (v, what) in [(ix, "x"), (iy, "y"), (tx, "tile x"), (ty, "tile y")] {
            assert_eq!(v, v.round(), "tile {vi}: the icon's {what} is {v}, not a whole logical pixel");
            assert_eq!((v * 2.0) as i64 % 2, 0, "tile {vi}: {what} is odd at 2x");
        }
    }
}

#[test]
fn bl2917_the_folder_icon_border_is_two_whole_physical_pixels_at_2x() {
    let apps = vec![app("folder:Work")];
    for theme in [Theme::dark(), Theme::light()] {
        let pm = folder_launcher(&theme, &apps, 2.0);
        let (tx, ty, tw, _) = crate::launcher_grid::tile_rect(0, 584.0);
        let (ix, iy) = (tx + (tw - crate::launcher_grid::ICON_PX) / 2.0, ty + crate::launcher_grid::ICON_TOP);
        let (px, py) = ((ix * 2.0) as i32, (iy * 2.0) as i32);
        assert_eq!((px % 2, py % 2), (0, 0), "the icon starts on an even physical pixel: ({px}, {py})");
        // the glyph's alpha bounding box inside the tile's icon area (the label is far below it)
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in (py - 6)..(py + 70) {
            for x in (px - 6)..(px + 70) {
                if pm.pixel(x as u32, y as u32).unwrap().alpha() > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        assert_eq!((x0, y0), (px, py), "the folder glyph's top-left is the whole physical pixel ({px}, {py})");
        assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (64, 64), "and it measures 64 x 64 physical pixels at 2x");
        // the ring: the two outermost physical columns (one logical pixel) at the glyph's vertical middle are the line colour, fully covered
        let line = theme.token("border").unwrap_or(theme.line);
        let at = |x: i32, y: i32| {
            let p = pm.pixel(x as u32, y as u32).unwrap();
            let a = p.alpha() as f32 / 255.0;
            ([p.red(), p.green(), p.blue()], a)
        };
        let mid = py + 32;
        for dx in [0, 1] {
            let (c, a) = at(px + dx, mid);
            assert!(a > 0.99, "ring column {dx} is fully covered, alpha {a}");
            assert!((0..3).all(|i| (c[i] as i32 - line[i] as i32).abs() <= 2), "ring column {dx} is the line colour: {c:?} vs {line:?}");
        }
        let (inner, a) = at(px + 3, mid);
        assert!(a > 0.99, "the fill inside the ring is opaque, alpha {a}");
        assert!(inner != line, "the fill inside the ring is not the line colour");
        // and nothing half-covers the pixel outside the ring: the column just left of the glyph is empty
        assert_eq!(pm.pixel((px - 1) as u32, mid as u32).unwrap().alpha(), 0, "no bleed outside the border");
    }
}
