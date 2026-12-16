//! BL1328: measure the nested app menu's four corners from the full launcher raster.
use super::*;
use sankasi_ui::theme::Theme;

#[test]
fn bl1328_full_launcher_app_menu_has_four_md_corners() {
    let apps = vec![sankasi_app_discovery::DiscoveredApp {
        app_id: "bl1328-example".into(),
        name: "Example".into(), generic_name: None,
        icon: String::new(),
        exec: "true".into(),
        actions: vec![],
        categories: vec![],
    }];
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for hovered in [None, Some(0), Some(2)] {
                let mut text = crate::text::TextRenderer::new(13.0);
                let mut icons = crate::app_icons::IconCache::default();
                let mut pm = Pixmap::new((584.0 * scale) as u32, (480.0 * scale) as u32).unwrap();
                // The only app occupies the first tile. The menu at (300,200)
                // is over empty grid, so its actual alpha silhouette is measurable.
                let mut ctx = LauncherCtx {
                    text: &mut text,
                    icons: &mut icons,
                    apps: &apps,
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
                    sel: SelectionSpec::from_theme(&theme),
                    menu_edge_alpha: material_value("popover", "edge_alpha", theme.dark, 0.12),
                    menu: None,
                    menu_hover: hovered,
                    menu_pinned: false,
                    info: None,
                    panel: theme.panel,
                    line: theme.token("border").unwrap_or(theme.line),
                    rows: vec![],
                    drag: None,
                    combine: None,
                    folders: vec![],
                    folder: None,
                    shelf: None,
                    shelf_hover: None,
                    shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
                };
                draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, scale);
                let (x, y, w, h) = crate::launcher_grid::menu_rect(300.0, 200.0, 584.0, 480.0);
                let patches = [
                    (x, y),
                    (x + w - 12.0, y),
                    (x, y + h - 12.0),
                    (x + w - 12.0, y + h - 12.0),
                ];
                let side = (12.0 * scale) as u32;
                for (left, top) in patches {
                    let (px, py) = ((left * scale).round() as u32, (top * scale).round() as u32);
                    assert!(
                        (py..py + side).all(|yy| (px..px + side).all(|xx| pm
                            .pixel(xx, yy)
                            .unwrap()
                            .alpha()
                            == 0)),
                        "menu corners must have a clean measurement backdrop"
                    );
                }
                ctx.menu = Some((0, 300.0, 200.0));
                draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, scale);
                for (corner, (left, top)) in patches.into_iter().enumerate() {
                    let (px, py) = ((left * scale).round() as u32, (top * scale).round() as u32);
                    let area: f64 = (py..py + side)
                        .flat_map(|yy| (px..px + side).map(move |xx| (xx, yy)))
                        .map(|(xx, yy)| pm.pixel(xx, yy).unwrap().alpha() as f64 / 255.0)
                        .sum();
                    // Missing area of a circular corner is (1-pi/4)*r^2.
                    // This independent measurement includes antialiased pixels.
                    let radius = ((side as f64 * side as f64 - area)
                        / (1.0 - std::f64::consts::PI / 4.0))
                        .sqrt()
                        / scale as f64;
                    assert!((radius-10.0).abs()<0.35,
                        "dark={} scale={scale} hover={hovered:?} corner={corner}: painted radius={radius}, expected 10px", theme.dark);
                    println!("BL1328 dark={} scale={scale} hover={hovered:?} corner={corner} radius={radius:.4}",theme.dark);
                }
                if hovered.is_none() {
                    if let Some(dir) = std::env::var_os("SANKASI_BL1328_EVIDENCE") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        pm.save_png(dir.join(format!(
                            "app-menu-{}-{scale}x.png",
                            if theme.dark { "dark" } else { "light" }
                        )))
                        .unwrap();
                    }
                }
            }
        }
    }
}
