//! BL9034 (defect/settings-wallpaper-scroll, coordinator decision): the Wallpaper pane scrolls like every other pane. The tab strip and the grid
//! start below both columns at every height, the tab strip keeps the preview column's width (BL5300), the wheel and the keys scroll it, and a
//! focused control scrolls into view.
use super::*;
use sankasi_toolkit::{focus::FocusManager, icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn draw(state: &SettingsState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(w, h);
    let mut fm = FocusManager::new();
    crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), state, &mut fm);
    buf
}

#[test]
fn bl9034_the_wallpaper_pane_scrolls_and_the_gallery_comes_into_view() {
    use crate::panels::hits::{self, Act};
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/wallpapers"));
    let mut state = SettingsState::new();
    state.jump_to_panel(crate::state::PANELS.iter().position(|p| p.label() == "Wallpaper").unwrap());
    let _ = draw(&state, 900, 508);
    assert!(state.max_scroll() > 0, "the Wallpaper pane is longer than a 508 px window and scrolls");
    assert!(state.scrollbar_shown(), "and shows the scrollbar");
    let tab_y = |_: ()| hits::all().iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).map(|h| h.y).min();
    let first_tile_y = |_: ()| hits::all().iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).map(|h| h.y).min();
    let (t0, g0) = (tab_y(()).expect("tabs"), first_tile_y(()));
    // the tab strip keeps the preview column's width
    let tabs: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect();
    let span = tabs.iter().map(|t| t.x + t.w as i32).max().unwrap() - tabs.iter().map(|t| t.x).min().unwrap();
    assert!(span <= 480 + 4, "the tab strip is no wider than the preview column: {span}");
    // the wheel scrolls it: everything moves up by the same amount
    assert!(state.scroll_by(200));
    let _ = draw(&state, 900, 508);
    let t1 = tab_y(()).expect("tabs");
    assert_eq!(t0 - t1, 200, "the content moved up with the scroll");
    if let (Some(a), Some(b)) = (g0, first_tile_y(())) {
        assert_eq!(a - b, 200, "and so did the grid");
    }
    // PageDown (key 109) scrolls most of a page; the end is reachable
    assert!(state.scroll_key(109, 508));
    state.scroll_by(1_000_000);
    let _ = draw(&state, 900, 508);
    let _ = draw(&state, 900, 508);
    assert_eq!(state.scroll_offset(), state.max_scroll(), "the end of the scroll is stable");
    assert!(!state.has_more_below());
}
