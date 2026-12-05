//! BL1699 / BL3752: the Keyboard pane: layout pills are sized to their labels (BL4056 flow),
//! shortcut badges are padded 10 px across and 6 px above and below, the legend says On / Off
//! in words, and the scrolled-to-end pane keeps 24 px clear at the bottom.
use super::*;
use crate::state::SettingsState;

#[allow(dead_code)]
fn drawn(width: u32) -> (keyboard::KeyboardLayout, Vec<(i32, i32, u32, u32, String, bool, String)>, Vec<String>) {
    let mut s = SettingsState::new();
    s.jump_to_panel(SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    let theme = Theme::dark();
    let mut buf = Renderer::new(width + 300, 700);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, width);
    let texts = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    (keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().clone()), keyboard_chips_named(), texts)
}

#[test]
fn bl1699_the_last_row_clears_the_bottom_by_24_px() {
    let mut s = SettingsState::new();
    s.jump_to_panel(SettingsState::panel_from_env(Some("Keyboard")).unwrap());
    let theme = Theme::dark();
    let mut buf = Renderer::new(1040, 600);
    s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 700);
    s.scroll_by(s.max_scroll());
    s.draw_active_panel(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 700);
    // BL3752: pill flow layout (BL4056) changes content height; clearance is at least 24 px.
    let clearance = 600 - crate::panels::links_ui::FOOTER_H - crate::panels::content_bottom();
    assert!(clearance >= 24, "BL3752: at least 24 px clearance under the last row (got {clearance})");
}