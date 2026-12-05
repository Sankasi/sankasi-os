//! BL2018: the Store's window chrome names no app (the shell supplies identity); the window keeps its accessible name "App Store" and
//! the row names the page's section.
use super::*;
use crate::ui_titlebar as tb;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn row(tab: crate::state::Tab, with_app_name: bool) -> Vec<u32> {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut state = StoreState::new();
    state.active_tab = tab;
    let mut r = Renderer::new(1200, 828);
    r.clear([1, 2, 3]);
    tb::draw(&mut r, &theme, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
    let _ = with_app_name;
    r.pixels().to_vec()
}

#[test]
fn bl2018_the_chrome_has_no_app_name_the_accessible_name_stays_and_the_section_is_named() {
    assert_eq!(tb::CHROME_APP_NAME, "", "no App Store text in the chrome");
    assert!(WINDOW_TITLE.starts_with("App Store"), "the accessible window name is still App Store: {WINDOW_TITLE}");
    // the app-name slot is empty: its pixels are the row's plain surface at the origin the name used to occupy
    let (app_x, view_x) = tb::text_origins(sankasi_toolkit::titlebar::Buttons::default());
    let pixels = row(crate::state::Tab::Browse, false);
    // text is high-contrast against the row's glass: count pixels far from the pixel two rows above the text band
    let far = |a: u32, b: u32| (0..3).map(|k| ((a >> (8 * k)) & 0xFF).abs_diff((b >> (8 * k)) & 0xFF)).sum::<u32>() > 150;
    let band = |p: &[u32], x0: usize, x1: usize| (10..24usize).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| far(p[y * 1200 + x], p[3 * 1200 + x])).count();
    assert_eq!(band(&pixels, app_x as usize, (view_x as usize).saturating_sub(4)), 0, "nothing is drawn where the app name was");
    // every page still has its section name in the row
    for tab in [crate::state::Tab::Browse, crate::state::Tab::Updates, crate::state::Tab::Installed] {
        assert!(!tb::view_name(tab).is_empty());
        let p = row(tab, false);
        assert!(band(&p, view_x as usize, view_x as usize + 60) > 20, "{tab:?}: the section name is drawn");
    }
}
