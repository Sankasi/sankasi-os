//! The app menu nested inside the launcher shares popover edge and corner roles.
use super::*;
use sankasi_ui::theme::Theme;

#[test]
fn bl1222_nested_app_menu_keeps_a_quiet_edge_and_concentric_hover() {
    let apps = vec![sankasi_app_discovery::DiscoveredApp {
        app_id: "bl1222-cx8-app".into(),
        name: "Example".into(), generic_name: None,
        icon: String::new(),
        exec: "true".into(),
        actions: vec![],
        categories: vec![],
    }];
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            // the first and the last row of the tile menu (it has crate::launcher_grid::MENU_ITEMS rows; it had three when this test
            // was written, so row 2 was the last one and sat at the bottom corner, which it no longer does)
            for hovered in [0, crate::launcher_grid::MENU_ITEMS - 1] {
                let mut text = crate::text::TextRenderer::new(13.0);
                let mut icons = crate::app_icons::IconCache::default();
                let mut pm = Pixmap::new(
                    (584.0 * scale).round() as u32,
                    (480.0 * scale).round() as u32,
                )
                .unwrap();
                pm.fill(Color::from_rgba8(
                    theme.bg[0],
                    theme.bg[1],
                    theme.bg[2],
                    255,
                ));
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
                    menu_edge_alpha: material_value("popover", "edge_definition", theme.dark, 0.10),
                    menu: Some((0, 300.0, 200.0)),
                    menu_hover: Some(hovered),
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
                let at = |x: f32, y: f32| {
                    let p = pm
                        .pixel((x * scale).round() as u32, (y * scale).round() as u32)
                        .unwrap();
                    [p.red(), p.green(), p.blue(), p.alpha()]
                };
                let body = at(x + 2.0, y + h / 2.0);
                assert_eq!(
                    body,
                    [theme.panel[0], theme.panel[1], theme.panel[2], 255],
                    "the nested menu must cover the launcher content behind it"
                );
                let edge = at(x, y + h / 2.0);
                let delta = (0..3).map(|c| edge[c].abs_diff(body[c])).max().unwrap();
                assert!(delta <= 12, "dark={} scale={scale}: nested menu perimeter dominates by {delta} channel values", theme.dark);
                let corner_y = if hovered == 0 { y + 6.0 } else { y + h - 7.0 }; // inside the first row, inside the last row
                let full_hover = at(x + w - 20.0, corner_y);
                let corner_hover = at(x + 6.0, corner_y);
                assert_ne!(full_hover, body, "measure an actual hover wash");
                assert_eq!(corner_hover, full_hover,
                    "dark={} scale={scale} hovered={hovered}: the 4px inset must use a 6px concentric corner", theme.dark);
            }
        }
    }
}
