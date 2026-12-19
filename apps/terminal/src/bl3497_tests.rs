//! BL3497: copy on select: Preferences > Behaviour has the toggle (off by default, kept in the terminal config); with it on a mouse selection is
//! copied the moment it is made, with it off nothing is copied until Ctrl+Shift+C; the selection is the accent fill at 22 % (BL9628
//! raised BL3497's 20 % to the row's 0.22).
use crate::config::TermConfig;
use crate::tabs::TabManager;
use crate::term::{Selection, TerminalState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::theme::Theme;

fn state() -> TerminalState {
    let mut s = TerminalState::new(40, 6, 100);
    s.feed_bytes(b"alpha beta gamma\r\nsecond line here\r\nthird");
    s.clipboard = "OLD".into();
    s
}

#[test]
fn the_toggle_is_in_behaviour_off_by_default_and_persists() {
    assert!(!TermConfig::default().copy_on_select, "off by default");
    assert!(crate::prefs_dialog::ROWS.iter().any(|(sec, label, _)| *sec == "Behaviour" && *label == "Copy on select"));
    let mut c = TermConfig::default();
    c.set_copy_on_select(true);
    assert!(c.to_json().contains("\"copy_on_select\":true"), "kept in the config file");
}

#[test]
fn with_it_on_a_drag_selection_is_copied_the_moment_it_is_made() {
    let mut s = state();
    s.copy_on_select = true;
    s.begin_selection(0, 6);
    assert_eq!(s.clipboard, "OLD", "a press alone copies nothing");
    s.extend_selection(0, 9);
    let text = s.finish_selection().expect("a selection");
    assert_eq!(text, "beta");
    assert_eq!(s.clipboard, "beta", "in the clipboard at once");
}

#[test]
fn with_it_off_the_clipboard_is_untouched_until_an_explicit_copy() {
    let mut s = state();
    s.copy_on_select = false;
    s.begin_selection(0, 6);
    s.extend_selection(0, 9);
    let text = s.finish_selection().expect("the selection still exists");
    assert_eq!(text, "beta");
    assert_eq!(s.clipboard, "OLD", "unchanged");
    assert!(s.selection.is_some());
    s.copy_visible(); // Ctrl+Shift+C: copies the selection
    assert_eq!(s.clipboard, "beta");
}

#[test]
fn double_and_triple_click_follow_the_toggle_too() {
    let mut s = state();
    s.select_word_at(0, 7);
    assert_eq!(s.clipboard, "OLD", "off: nothing copied");
    s.copy_on_select = true;
    assert_eq!(s.select_word_at(0, 7), "beta");
    assert_eq!(s.clipboard, "beta");
    assert_eq!(s.select_line_at(1), "second line here");
    assert_eq!(s.clipboard, "second line here");
}

#[test]
fn a_drag_over_several_rows_and_backwards_selects_the_same_text() {
    let mut s = state();
    s.begin_selection(0, 6);
    s.extend_selection(1, 5);
    assert_eq!(s.finish_selection().as_deref(), Some("beta gamma\nsecond"));
    s.begin_selection(1, 5);
    s.extend_selection(0, 6);
    assert_eq!(s.finish_selection().as_deref(), Some("beta gamma\nsecond"));
    assert!(matches!(s.selection, Some(Selection::Range { .. })));
    // a click without a drag selects nothing
    s.begin_selection(2, 1);
    assert_eq!(s.finish_selection(), None);
    assert!(s.selection.is_none());
}

#[test]
fn the_selection_is_painted_as_the_accent_fill_at_22_percent() {
    let theme = Theme::dark();
    let mut s = state();
    s.cursor_visible = false;
    // BL9628: the final canvas (BL9627/BL9948: the shipped solid body) — the backdrop the veil is composited over.
    let canvas = TerminalState::solid_body_colour(&theme);
    let draw = |s: &TerminalState| {
        let mut buf = Renderer::new(500, 120);
        let mut font = FontCache::new(13.0);
        buf.clear(canvas);
        s.draw_at(&mut buf, &theme, &mut font, 0, 0);
        buf
    };
    let before = draw(&s);
    s.begin_selection(0, 6);
    s.extend_selection(0, 9);
    s.finish_selection();
    let after = draw(&s);
    let want = TerminalState::selection_fill(canvas, TerminalState::selection_accent(&theme));
    let want_px = sankasi_toolkit::render::rgb_to_u32(want);
    let count = |b: &Renderer| b.pixels().iter().filter(|&&p| p == want_px).count();
    assert!(count(&after) > 100, "the four selected cells are the accent at 22 % ({})", count(&after));
    assert_eq!(count(&before), 0);
}

#[test]
fn the_setting_reaches_every_tab_and_pane() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.split_vertical(&config);
    let mut on = config.clone();
    on.copy_on_select = true;
    tabs.apply_config(&on, (800, 600));
    for i in 0..tabs.active_pane_count() {
        assert!(tabs.pane_state_mut(i).unwrap().copy_on_select, "pane {i}");
    }
    tabs.apply_config(&config, (800, 600));
    assert!(!tabs.active().unwrap().state.copy_on_select);
}
