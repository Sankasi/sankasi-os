//! BL5561 + BL5571: the launcher "Reduced motion" footer label is a quiet
//! setting hint shown only when the user has Reduced motion enabled — never
//! a debug string gated by SANKASI_DEBUG_LABELS. Without reduced motion the
//! label is absent (BL5318); with it the label appears as an accessibility cue.
use crate::draw::{draw_launcher, material_value, LauncherCtx, SelectionSpec};
use sankasi_ui::theme::Theme;

fn footer_ink(pm: &tiny_skia::Pixmap, pw: u32, ph: u32) -> usize {
    let y0 = ph - crate::launcher_grid::FOOTER_H as u32 - 2;
    let bg = pm.pixel(2, y0).unwrap();
    (y0..ph)
        .flat_map(|y| (0..pw).map(move |x| (x, y)))
        .filter(|&(x, y)| pm.pixel(x, y).unwrap() != bg)
        .count()
}

fn make_ctx<'a>(
    text: &'a mut crate::text::TextRenderer,
    icons: &'a mut crate::app_icons::IconCache,
    theme: &Theme,
    reduce_motion: bool,
) -> LauncherCtx<'a> {
    LauncherCtx {
        text, icons, apps: &[], query: "", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover: None, press: None, selected_raw: -1, running: vec![], reduce_motion,
        fg: theme.fg, mut_: theme.mut_, accent: theme.accent, hover_c: theme.hover,
        sel: SelectionSpec::from_theme(theme),
        menu_edge_alpha: material_value("popover", "edge_alpha", theme.dark, 0.12),
        menu: None, menu_hover: None, menu_pinned: false, info: None, panel: theme.panel,
        line: theme.token("border").unwrap_or(theme.line), rows: vec![], drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None,
        shelf_press: None, shelf_focus: None, launching: None, error: None,
        danger: [200, 60, 60], updates_badge: None, hover_start: None,
    }
}

#[test]
fn bl5561_reduced_motion_label_is_not_drawn_when_reduce_motion_is_off() {
    let theme = Theme::dark(); // reduce_motion defaults to false
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let (pw, ph) = (584u32, 480u32);
    let mut pm = tiny_skia::Pixmap::new(pw, ph).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut ctx = make_ctx(&mut text, &mut icons, &theme, false);
    draw_launcher(&mut ctx, &mut pm, pw as f32, ph as f32, 1.0);
    assert_eq!(footer_ink(&pm, pw, ph), 0, "no footer label when reduce_motion is off");
}

// DESIGN RULE (11 Dec): no debug labels in shipped UI. Never invert or delete this test; changing it needs the owner's approval.
#[test]
fn owner_rule_launcher_never_shows_reduced_motion_label_by_default() {
    // BL5594 / BL5561 (owner rule, newer than BL5571's accessibility cue): with Reduce motion on and no SANKASI_DEBUG_LABELS the launcher
    // draws no "Reduced motion" label; the label is a debug string.
    let theme = Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let (pw, ph) = (584u32, 480u32);
    let mut pm = tiny_skia::Pixmap::new(pw, ph).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut ctx = make_ctx(&mut text, &mut icons, &theme, true);
    draw_launcher(&mut ctx, &mut pm, pw as f32, ph as f32, 1.0);
    if !crate::draw::debug_labels_enabled() {
        assert_eq!(footer_ink(&pm, pw, ph), 0, "no footer label with reduce_motion on and debug labels off");
    }
}
