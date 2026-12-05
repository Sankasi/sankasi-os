//! BL2020: the sidebar search field's space comes from the spacing tokens, and its placeholder is shown whole at the default size.
use crate::layout;
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

#[test]
fn bl2020_the_field_is_the_sidebar_minus_the_spacing_steps_and_the_placeholder_is_whole() {
    let step = sankasi_toolkit::spacing::S2 as i32;
    let side = crate::state::SettingsState::SIDEBAR_WIDTH;
    // buttons on the right: the field has the whole sidebar less one step on each side
    layout::set_buttons_right(true);
    let (x, _, w, _) = layout::search_field();
    assert_eq!((x, w), (step, side - 2 * step), "sidebar width minus two spacing steps");
    // buttons on the left (the default): after the reserved cluster, up to one step from the sidebar's edge
    layout::set_buttons_right(false);
    let (x, _, w, _) = layout::search_field();
    assert_eq!(x + w, side - step, "ends one spacing step from the sidebar edge");
    assert_eq!(x, layout::BUTTONS_INSET as i32 + layout::SEARCH_CLEARANCE);
    // the placeholder is fully inside the field's text area
    let inner = w - 2 * layout::SEARCH_TEXT_INSET;
    let mut font = FontCache::new(sankasi_toolkit::BODY_SIZE);
    let placeholder = crate::SEARCH_PLACEHOLDER;
    assert!(font.measure(placeholder) <= inner as f32, "{placeholder:?} is {} px, the text area {inner}", font.measure(placeholder));
    // and it is drawn: ink in the field's text area at the default size, none beyond its inset
    layout::set_unified(true);
    let theme = Theme::dark();
    let mut buf = Renderer::new(1040, 700);
    crate::paint_unified(&mut buf, &mut Renderer::new(1, 1), &theme, &mut font, &mut crate::IconCache::new(), &crate::state::SettingsState::new(), &mut FocusManager::new(), None, std::time::Instant::now());
    layout::set_unified(false);
    let (fx, fy, fw, fh) = layout::search_field();
    let bg = buf.pixels()[(fy + 1) as usize * 1040 + (fx + fw / 2) as usize];
    let ink = |x0: i32, x1: i32| (fy..fy + fh).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[y as usize * 1040 + x as usize] != bg).count();
    assert!(ink(fx + layout::SEARCH_TEXT_INSET, fx + fw - layout::SEARCH_TEXT_INSET) > 25, "the placeholder is painted in the text area");
    assert!(font.measure(placeholder) + (layout::SEARCH_TEXT_INSET as f32) <= fw as f32, "no cut at the right edge");
}
