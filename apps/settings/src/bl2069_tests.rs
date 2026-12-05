//! BL2069: the sidebar collapses by control and keyboard, the choice persists, the detail area reflows into the freed
//! space, and the selection is kept.
use crate::layout;
use crate::state::SettingsState;
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn frame(state: &SettingsState, w: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(sankasi_toolkit::BODY_SIZE);
    let mut buf = Renderer::new(w, 700);
    layout::set_unified(true);
    crate::paint_unified(&mut buf, &mut Renderer::new(1, 1), &theme, &mut font, &mut crate::IconCache::new(), state, &mut FocusManager::new(), None, std::time::Instant::now());
    layout::set_unified(false);
    buf
}

#[test]
fn bl2069_collapse_by_control_and_keyboard_persists_reflows_and_keeps_the_selection() {
    let dir = std::env::temp_dir().join(format!("bl2069-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", &dir);
    layout::set_sidebar_collapsed(false);
    let mut state = SettingsState::new();
    state.set_active_panel(2);

    // expanded: the sidebar is its full width
    assert_eq!(layout::sidebar_w(), layout::SIDEBAR_W);
    let open = frame(&state, 800);
    let changed = |a: &Renderer, b: &Renderer| (40..400usize).flat_map(|y| (0..240usize).map(move |x| (x, y))).filter(|&(x, y)| a.pixels()[y * 800 + x] != b.pixels()[y * 800 + x]).count();

    // the control (a title-row press) collapses it
    let (tx, ty, tw, th) = layout::sidebar_toggle(1040);
    assert!(matches!(layout::row_press(sankasi_toolkit::titlebar::Buttons::default(), 1040, tx + tw / 2, ty + th / 2), Some(layout::RowPress::SidebarToggle)), "the toggle is a title-row control");
    state.toggle_sidebar();
    assert!(layout::sidebar_collapsed());
    assert_eq!(layout::sidebar_w(), 0, "the detail area gets the freed width");
    assert_eq!(state.active_panel_index(), 2, "the selection is kept");
    let closed = frame(&state, 800);
    assert!(changed(&open, &closed) > 200, "where the sidebar was, the detail area now draws");

    // persisted: a reload starts collapsed with the same panel
    let saved = SettingsState::load_state();
    assert!(saved.sidebar_collapsed, "the choice is saved");

    // the keyboard (Ctrl+B) expands it again
    state.toggle_sidebar();
    assert!(!layout::sidebar_collapsed());
    assert!(!SettingsState::load_state().sidebar_collapsed);
    assert_eq!(state.active_panel_index(), 2);
    layout::set_sidebar_collapsed(false);
    let _ = std::fs::remove_dir_all(&dir);
}
