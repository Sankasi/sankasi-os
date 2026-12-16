//! BL1646: interactive glass tiles (the launcher's) show a subtle scale and highlight on hover and a distinct pressed state, both
//! driven by one spring token; releasing mid-press returns without a velocity discontinuity; Reduce motion keeps the highlight and
//! drops the scale. Tested on the motion model and on real launcher frames with a stepped clock.
use super::*;
use crate::motion::{self, TileFeedback, TileState};
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl1646_scale_differs_between_rest_hover_and_pressed_on_the_one_spring_token() {
    let settle = 800.0;
    let mut fx = TileFeedback::default();
    let rest = fx.scale(0.0, false);
    fx.set_state(1000.0, TileState::Hover);
    let hover = fx.scale(1000.0 + settle, false);
    fx.set_state(3000.0, TileState::Pressed);
    let pressed = fx.scale(3000.0 + settle, false);
    assert_eq!(rest, 1.0);
    assert!((hover - motion::TILE_HOVER_SCALE).abs() < 1e-3, "hover settles at {hover}");
    assert!((pressed - 0.95).abs() < 1e-3, "pressed settles at {pressed} (the dock.press scale)");
    assert!(pressed < rest && rest < hover, "pressed {pressed} < rest {rest} < hover {hover}");
    // scale and highlight are the same spring: at any instant they are the same fraction of the way to their targets
    let mut a = TileFeedback::default();
    a.set_state(0.0, TileState::Hover);
    for t in [20.0, 60.0, 120.0, 200.0] {
        let progress_scale = (a.scale(t, false) - 1.0) / (motion::TILE_HOVER_SCALE - 1.0);
        let progress_highlight = a.highlight(t, false) / 0.5;
        assert!((progress_scale - progress_highlight).abs() < 1e-9, "t={t}: {progress_scale} vs {progress_highlight}");
    }
    assert!(sankasi_motion::spring::SpringToken::named(motion::TILE_SPRING_TOKEN).is_some(), "the token exists in the shared table");
}

#[test]
fn bl1646_releasing_mid_press_continues_with_the_same_position_and_velocity() {
    let mut fx = TileFeedback::default();
    fx.set_state(0.0, TileState::Hover);
    fx.set_state(400.0, TileState::Pressed);
    // release 45 ms into the press, while the tile is still moving
    let t = 445.0;
    let (before_pos, before_vel) = (fx.scale(t, false), fx.scale_velocity(t));
    assert!(before_vel.abs() > 0.05, "still moving at release: {before_vel}");
    fx.set_state(t, TileState::Hover);
    let (after_pos, after_vel) = (fx.scale(t, false), fx.scale_velocity(t));
    assert!((before_pos - after_pos).abs() < 1e-9, "position jumped: {before_pos} -> {after_pos}");
    assert!((before_vel - after_vel).abs() < 1e-9, "velocity discontinuity: {before_vel} -> {after_vel}");
    // and it then returns to the hover scale
    assert!((fx.scale(t + 1500.0, false) - motion::TILE_HOVER_SCALE).abs() < 1e-3);
}

#[test]
fn bl1646_reduce_motion_keeps_the_highlight_and_drops_the_scale() {
    let mut fx = TileFeedback::default();
    fx.set_state(0.0, TileState::Pressed);
    assert_eq!(fx.scale(1.0, true), 1.0, "no scale under Reduce motion");
    assert_eq!(fx.highlight(1.0, true), 1.0, "the highlight is the instant state change");
    assert!(!fx.animating(1.0, true));
    assert!(fx.animating(1.0, false), "without it the spring is moving");
}

/// A launcher frame with tile 0 in the given pointer state at the stepped clock `ms`.
fn frame(theme: &Theme, hover: Option<usize>, press: Option<usize>, ms: f64, reduced: bool) -> Pixmap {
    let apps: Vec<_> = (0..8)
        .map(|i| sankasi_app_discovery::DiscoveredApp {
            app_id: format!("bl1646-{i}"),
            name: format!("App {i}"), generic_name: None,
            icon: "".into(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect();
    let mut text = TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &apps, query: "", tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None,
        hover, press, selected_raw: -1, running: vec![], reduce_motion: reduced, fg: theme.fg, mut_: theme.mut_,
        accent: theme.accent, hover_c: theme.hover, sel: SelectionSpec::from_theme(theme), menu: None, menu_hover: None,
        menu_pinned: false, info: None, menu_edge_alpha: 0.12, panel: theme.panel, line: theme.line, rows: vec![], drag: None,
        combine: None, folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None, danger: [200, 60, 60], updates_badge: None,
                hover_start: None,
    };
    let mut pm = Pixmap::new(584, 480).unwrap();
    pm.fill(skia_color(theme.panel, 1.0));
    motion::set_tile_clock(Some(ms));
    draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, 1.0);
    pm
}

/// Horizontal extent (min x, max x) of the pixels of `a` that differ from `b` along tile 0's centre row.
fn changed_extent(a: &Pixmap, b: &Pixmap) -> Option<(u32, u32)> {
    let (tx, ty, tw, th) = crate::launcher_grid::tile_rect(0, 584.0);
    let y = (ty + th / 2.0) as u32;
    let xs: Vec<u32> = ((tx as u32).saturating_sub(10)..(tx + tw) as u32 + 10).filter(|x| a.pixel(*x, y) != b.pixel(*x, y)).collect();
    Some((*xs.first()?, *xs.last()?))
}

#[test]
fn bl1646_a_launcher_tile_is_larger_hovered_smaller_pressed_and_each_state_looks_different() {
    let theme = Theme::dark();
    motion::reset_tiles();
    let rest = frame(&theme, None, None, 0.0, false);
    frame(&theme, Some(0), None, 1000.0, false); // the pointer enters (the spring starts here)...
    let hover = frame(&theme, Some(0), None, 2000.0, false); // ...and has settled a second later
    frame(&theme, Some(0), Some(0), 3000.0, false);
    let pressed = frame(&theme, Some(0), Some(0), 4000.0, false);
    motion::set_tile_clock(None);
    let (tx, _, tw, _) = crate::launcher_grid::tile_rect(0, 584.0);
    let (hl, hr) = changed_extent(&hover, &rest).expect("hover paints a highlight");
    let (pl, pr) = changed_extent(&pressed, &rest).expect("pressed paints a highlight");
    let (hover_w, pressed_w) = (hr - hl + 1, pr - pl + 1);
    assert!(hover_w as f32 > tw, "the hovered tile is scaled up past its {tw} px: {hover_w}");
    assert!((pressed_w as f32) < tw, "the pressed tile is scaled down inside its {tw} px: {pressed_w}");
    assert!(hover_w > pressed_w);
    assert_ne!(hover.data(), pressed.data(), "hover and pressed are distinct states");
    assert_ne!(rest.data(), hover.data());
    let _ = tx;
    // Reduce motion: the highlight is there, the geometry is not scaled
    motion::reset_tiles();
    frame(&theme, None, None, 0.0, true);
    let reduced_hover = frame(&theme, Some(0), None, 1.0, true);
    motion::set_tile_clock(None);
    let (rl, rr) = changed_extent(&reduced_hover, &rest).expect("the highlight shows at once under Reduce motion");
    assert!(((rr - rl + 1) as f32 - tw).abs() <= 2.0, "unscaled tile: {} vs {tw}", rr - rl + 1);
}
