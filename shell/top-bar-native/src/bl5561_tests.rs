//! BL5561: the launcher draws no "Reduced motion" debug label by default.
use crate::draw::{draw_launcher, material_value, LauncherCtx, SelectionSpec};
use sankasi_ui::theme::Theme;

#[test]
fn bl5561_reduced_motion_label_is_not_drawn_by_default() {
    assert!(!crate::draw::debug_labels_enabled(), "debug labels are off unless SANKASI_DEBUG_LABELS is set");
    let theme = Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let apps: Vec<sankasi_app_discovery::DiscoveredApp> = vec![];
    let (pw, ph) = (584u32, 480u32);
    let mut pm = tiny_skia::Pixmap::new(pw, ph).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &apps, query: "", tab: 0, recents: &[], scroll: 0.0, scrolling: false, hover: None, press: None,
        selected_raw: -1, running: vec![], reduce_motion: true, fg: theme.fg, mut_: theme.mut_, accent: theme.accent, hover_c: theme.hover,
        sel: SelectionSpec::from_theme(&theme), menu_edge_alpha: material_value("popover", "edge_alpha", theme.dark, 0.12), menu: None, menu_hover: None,
        menu_pinned: false, info: None, panel: theme.panel, line: theme.token("border").unwrap_or(theme.line), rows: vec![], drag: None, combine: None,
        folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None,
        danger: [200, 60, 60], updates_badge: None, hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, pw as f32, ph as f32, 1.0);
    let y0 = ph - crate::launcher_grid::FOOTER_H as u32 - 2;
    let bg = pm.pixel(2, y0).unwrap();
    let ink = (y0..ph).flat_map(|y| (0..pw).map(move |x| (x, y))).filter(|&(x, y)| pm.pixel(x, y).unwrap() != bg).count();
    assert_eq!(ink, 0, "no text in the launcher footer under reduced motion by default");
}
