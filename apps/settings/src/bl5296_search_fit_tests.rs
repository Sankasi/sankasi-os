//! BL5296 (review 2026-12-18-0247 and -0434, defect/20-settings-focus-ring: "Search remains clipped"): the unified
//! title row's search field belongs to the row's sidebar half — the content band is painted from x 240 over anything
//! wider — so the laid-out field ends at the sidebar's right step (SIDEBAR_W − SEARCH_STEP = 236), with or without
//! Back and Forward sharing the half. These tests drive the shipped `layout_title_row` / `paint_unified`.
#![cfg(test)]

use crate::layout::{self, ToolItem};
use crate::state::SettingsState;
use sankasi_toolkit::focus::FocusManager;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 1040;
const H: u32 = 700;
/// The sidebar's right step: the field's right edge may not cross it, the content band starts at 240.
const FIELD_RIGHT_LIMIT: i32 = layout::SIDEBAR_W - layout::SEARCH_STEP;

fn search_rect(state: &SettingsState, width: u32) -> (i32, i32, u32, u32) {
    layout::set_unified(true);
    crate::layout_title_row(state, width);
    let r = crate::title_row_rect(ToolItem::Search).expect("the row places the search field");
    layout::set_unified(false);
    r
}

/// The field's placed rectangle ends at the sidebar's right step, and keeps a readable width, with no history and
/// with Back and Forward both present.
#[test]
fn bl5296_search_field_ends_at_the_sidebar_step_with_and_without_history() {
    let mut state = SettingsState::new();
    let (x, _y, w, _h) = search_rect(&state, W);
    assert!(x + (w as i32) <= FIELD_RIGHT_LIMIT, "no history: the field ends at {x}+{w}, the limit is {FIELD_RIGHT_LIMIT}");
    assert!(w >= layout::SEARCH_MIN_W as u32, "no history: the field keeps its full width ({w})");
    // a little history: two panes stepped through, so Back and Forward are in the row
    state.jump_to_panel(1);
    state.jump_to_panel(2);
    let (x, _y, w, _h) = search_rect(&state, W);
    assert!(x + (w as i32) <= FIELD_RIGHT_LIMIT, "with history: the field ends at {x}+{w}, the limit is {FIELD_RIGHT_LIMIT}");
    assert!(w >= layout::SEARCH_HARD_MIN_W as u32, "with history: the field keeps the hard floor ({w})");
    // the narrowest window the row is laid out for still keeps the field inside the sidebar half
    let (x, _y, w, _h) = search_rect(&state, 480);
    assert!(x + (w as i32) <= FIELD_RIGHT_LIMIT, "narrow window: the field ends at {x}+{w}, the limit is {FIELD_RIGHT_LIMIT}");
}

/// On the shipped unified frame the field's right cap is drawn, not covered by the content band: the pixel at the
/// field's own right edge is the field's, and the pixel just past it is the band's — the two differ (a clipped field
/// would show band over band there).
#[test]
fn bl5296_search_field_right_cap_is_drawn_not_covered() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let state = SettingsState::new();
        layout::set_unified(true);
        let mut buf = Renderer::new(W, H);
        let mut scratch = Renderer::new_scaled_f(W, H - layout::ROW_H as u32, 1.0);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        crate::paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
        let (fx, fy, fw, fh) = crate::title_row_rect(ToolItem::Search).expect("the row places the search field");
        layout::set_unified(false);
        let px = |x: i32, y: i32| buf.pixels()[(y as u32 * W + x as u32) as usize];
        let mid = fy + (fh / 2) as i32;
        assert!(fx + (fw as i32) <= FIELD_RIGHT_LIMIT, "dark={dark}: the painted field ends inside the sidebar half");
        let cap = px(fx + fw as i32 - 1, mid);
        let band = px(fx + fw as i32 + 6, mid);
        assert_ne!(cap, band, "dark={dark}: the field's right cap is the field's own, not the content band's");
    }
}