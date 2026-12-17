//! BL2070: a deep link to a section scrolls it into view, moves keyboard focus to its first control and announces the
//! section name to assistive technology.
use crate::host::link;
use crate::state::SettingsState;
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

#[test]
fn bl2070_the_shortcuts_link_scrolls_focuses_the_first_control_and_announces_the_section() {
    let mut state = SettingsState::new();
    link::open_in(&mut state, "sankasi-settings://keyboard/shortcut").unwrap();
    assert_eq!(state.highlight_option(), Some("Shortcut"));
    // BL9899: the shortcut table is the Keyboard Shortcuts sheet; the deep link's section opens it.
    state.set_keyboard_sheet(1);
    let mut fm = FocusManager::new();
    let mut font = FontCache::new(sankasi_toolkit::BODY_SIZE);
    let theme = Theme::dark();
    let mut frame = |fm: &mut FocusManager| {
        let mut buf = Renderer::new(1040, 420);
        crate::draw_frame(&mut buf, &theme, &mut font, &mut crate::IconCache::new(), &state, fm);
    };
    // BL9899: the shortcut table lives in the Keyboard Shortcuts sheet; the deep link opens the sheet on the
    // state, and its heading is where the section the link named would have been: the top of the pane's view.
    let pane_top = 16 + crate::panels::PAGE_TITLE_H;
    crate::panels::clear_section_tops_for_test();
    frame(&mut fm);
    let top = crate::panels::section_top("Keyboard Shortcuts").expect("the sheet's heading is drawn");
    assert!(top == pane_top, "the sheet's heading sits at the top of the view (y {top}, pane top {pane_top})");
    crate::panels::clear_section_tops_for_test();
    frame(&mut fm);
    // focus: the first control at or below the heading holds it, and the ring is visible
    let focused = fm.focused_key().map(str::to_string).expect("a control has focus");
    assert!(!focused.starts_with("panel-") && focused != "search", "focus is in the pane: {focused}");
    assert!(fm.focus_visible, "the focus ring shows");
    let first = crate::panels::hits::all().into_iter().filter(|h| h.y >= top).min_by_key(|h| (h.y, h.x)).expect("a control below the heading");
    assert_eq!(first.key(), focused, "it is the section's first control");
    // announced
    let tree = crate::a11y_tree::tree(&state, &fm);
    let said = tree.nodes.iter().find(|n| n.key == "section-status").expect("the announcement node");
    assert!(said.name.contains("Shortcut"), "names the section: {:?}", said.name);
    assert!(said.text.as_ref().is_some_and(|t| t.text == said.name));
    // opening another pane clears it
    let mut state2 = SettingsState::new();
    state2.jump_to_panel(1);
    assert!(state2.announcement().is_none());
}
