//! BL4255: the Keyboard pane at the minimum window height, scrolled to the end, leaves space.8 (32 px) under its last element before the viewport's bottom
//! (the window's bottom, or the top of the Reset footer band when the pane has one). Drawn through the real `draw_frame` at 640 x 480.
use super::*;

#[test]
fn bl4255_keyboard_pane_leaves_32_px_under_the_last_row_at_the_minimum_height_and_max_scroll() {
    let theme = Theme::dark();
    let panel = PANELS.iter().position(|p| matches!(p, Panel::Keyboard)).unwrap();
    let mut state = SettingsState::new();
    state.set_active_panel(panel);
    let (w, h) = (crate::state::MIN_WINDOW_W, crate::state::MIN_WINDOW_H);
    let draw = |state: &SettingsState| {
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(w, h);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, state, &mut fm);
    };
    draw(&state);
    assert!(state.max_scroll() > 0, "the Keyboard pane overflows a {w}x{h} window");
    state.scroll_by(1_000_000);
    draw(&state);
    assert_eq!(state.scroll_offset(), state.max_scroll(), "scrolled to the end");
    draw(&state); // settled frame at the end

    let footer = if crate::pane_reset::has_reset("Keyboard") { crate::panels::links_ui::FOOTER_H } else { 0 };
    let viewport_bottom = h as f32 - footer as f32;
    // the bottom of the pane's last drawn element in this frame's coordinates (the frame is already shifted by the scroll offset)
    let last = crate::panels::content_bottom() as f32;
    assert!(
        viewport_bottom - last >= sankasi_toolkit::spacing::S8 as f32,
        "the last element ends at {last}, only {} px above the viewport bottom {viewport_bottom} (space.8 = 32 required)",
        viewport_bottom - last
    );
}
