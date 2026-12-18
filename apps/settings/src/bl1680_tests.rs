//! BL1680 (settings-host.md section 10 row 6): while the search index is not answering the field says "Search unavailable" with a
//! Retry action, every pane stays browsable, and results return by themselves when the index answers again, without reopening
//! Settings. The index's availability is the seam its process client drives (`search_index::set_available`).
use crate::state::SettingsState;
use crate::{layout, search_index, search_view};
use sankasi_toolkit::{focus::FocusManager, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn frame(state: &SettingsState) -> Renderer {
    layout::set_unified(true);
    let theme = Theme::dark();
    let mut buf = Renderer::new(1040, 700);
    let mut scratch = Renderer::new(1, 1);
    crate::paint_unified(&mut buf, &mut scratch, &theme, &mut FontCache::new(13.0), &mut crate::IconCache::new(), state, &mut FocusManager::new(), None, std::time::Instant::now());
    layout::set_unified(false);
    buf
}

fn field_pixels(b: &Renderer) -> Vec<u32> {
    let (fx, fy, fw, fh) = layout::search_field();
    let stride = b.size_px().0 as usize;
    (fy..fy + fh).flat_map(|y| (fx..fx + fw).map(move |x| b.pixels()[y as usize * stride + x as usize])).collect()
}

#[test]
fn bl1680_the_index_going_away_shows_search_unavailable_keeps_every_pane_browsable_and_recovers_by_itself() {
    search_index::set_available(true);
    let mut state = SettingsState::new();
    state.set_search_query("wifi");
    assert!(!state.search_results().is_empty() && !state.search_unavailable(), "the index answers: results");
    let typed_up = field_pixels(&frame(&state));

    // the index process dies while Settings is open
    search_index::set_available(false);
    assert!(state.poll_search(), "the loop notices and redraws");
    assert!(state.search_unavailable(), "the field's state is unavailable");
    assert!(state.search_results().is_empty());
    assert_eq!(search_index::UNAVAILABLE_TEXT, "Search unavailable");
    assert_ne!(field_pixels(&frame(&state)), typed_up, "the field now shows the unavailable text instead of the query");
    // typing more does not bring anything back, and does not panic
    state.search_append_char('x');
    assert!(state.search_unavailable() && state.search_results().is_empty());
    state.search_backspace();
    // Retry while it is still down: still unavailable
    let (rx, ry, rw, rh) = search_view::retry_rect();
    state.handle_click(rx + rw / 2, ry + rh / 2);
    assert!(state.search_unavailable(), "retry against a dead index changes nothing");
    // an unavailable results view is drawn as a card with the words and the Retry button (not a blank pane)
    let mut view = Renderer::new(1040, 700);
    view.clear(Theme::dark().bg);
    state.draw_active_panel(&mut view, &Theme::dark(), &mut FontCache::new(13.0), 272, 16, 700);
    let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().bg);
    let stride = view.size_px().0 as usize;
    let ink = (ry..ry + rh).flat_map(|y| (rx..rx + rw).map(move |x| (x, y))).filter(|&(x, y)| view.pixels()[y as usize * stride + x as usize] != bg).count();
    assert!(ink > 100, "the Retry button is painted: {ink}");

    // browsing continues: three panes by clicking the sidebar rows
    for row in [0usize, 3, 6] {
        let y = layout::sidebar_top() + row as i32 * layout::SB_ROW_H + layout::SB_ROW_H / 2; // BL10003: the shared row geometry, was a hardcoded 36 px
        state.handle_click(40, y);
        assert_eq!(state.active_panel_index(), row, "sidebar navigation to pane {row} works with the index down");
        assert!(!state.is_searching(), "choosing a pane leaves the search");
    }

    // the process restarts: a search made now has results, and one that was open returns by itself
    state.set_search_query("wifi");
    assert!(state.search_unavailable(), "still down");
    search_index::set_available(true);
    assert!(state.poll_search(), "recovery is automatic: the loop redraws");
    assert!(!state.search_unavailable() && !state.search_results().is_empty(), "results are back without reopening Settings");
    assert!(!state.poll_search(), "and nothing more to do");
    // Retry also works once it answers
    search_index::set_available(false);
    state.poll_search();
    search_index::set_available(true);
    state.handle_click(rx + rw / 2, ry + rh / 2);
    assert!(!state.search_unavailable());
}
