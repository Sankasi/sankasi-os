//! Unified title bar layout (sankasi_titlebar_v1, owner rule: no separate header row). When the compositor offers it the
//! window's surface includes a 28 px title row: the search field and the pane title live in it, right of the compositor's round
//! buttons, and everything else is drawn below it. The rest of the app draws in its own coordinates (a frame `ROW_H` px shorter)
//! and is placed under the row, so pane code needs no knowledge of it beyond the few offsets here. The flag is per thread:
//! production has one UI thread, and tests set it on their own.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::Cell;

/// The height of the title row.
pub const ROW_H: i32 = 28;
/// The width kept clear of the compositor's buttons: the traffic-light cluster and its following gap (three 28 px targets at 28 px
/// spacing; docs/design/look-and-feel.md 3.1 reserves 96 px for a unified client).
pub const BUTTONS_INSET: u32 = 96;
/// How far the search field starts to the right of the reserved cluster (BL1689).
pub const SEARCH_CLEARANCE: i32 = 16;
/// The room kept between the search field's edge and its text, on both sides.
pub const SEARCH_TEXT_INSET: i32 = 8;
/// BL2020: the sidebar's width and the spacing step (space.2) the search field keeps from its edges: the field is the sidebar less one step on
/// each side, less the reserved cluster at the left when the buttons are there.
pub const SIDEBAR_W: i32 = 240;

/// BL4388 (docs/design/desktop-review-4dec.md, Settings/layout-and-scroll): the shared page geometry at 100 %: the 240 px sidebar above, 32 px
/// content padding each side, a 960 px widest content column, and at least 24 px between the last row and the bottom of the scroll view (or
/// the Reset footer band). No fade is drawn over content at the bottom edge: the always-visible scrollbar (BL3989) says there is more.
pub const CONTENT_PAD: i32 = 32;
pub const MAX_CONTENT_W: i32 = 960;
pub const SCROLL_END_PAD: i32 = 24;

/// BL4388: the content column (left edge, width) for a window `width` px wide.
pub fn content_column(width: u32) -> (i32, u32) {
    let side = sidebar_w();
    (side + CONTENT_PAD, (width as i32 - side - 2 * CONTENT_PAD).clamp(0, MAX_CONTENT_W) as u32)
}

thread_local! {
    static COLLAPSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL2069: the sidebar (its list of panes, below the title row) is collapsed: the detail area takes its width.
pub fn sidebar_collapsed() -> bool {
    COLLAPSED.with(|c| c.get())
}

pub fn set_sidebar_collapsed(on: bool) {
    COLLAPSED.with(|c| c.set(on));
}

/// The width the sidebar takes now: all of it, or none.
pub fn sidebar_w() -> i32 {
    if sidebar_collapsed() { 0 } else { SIDEBAR_W }
}

/// BL2069: the control that collapses and expands the sidebar: at the right end of the title row (clear of the buttons when
/// they are on the right), so the pane header keeps the left of the row.
pub fn sidebar_toggle(width: i32) -> (i32, i32, i32, i32) {
    let clear = if BUTTONS_RIGHT.with(|b| b.get()) { BUTTONS_INSET as i32 } else { 0 };
    (width - 28 - clear, 4, 20, 20)
}
pub const SEARCH_STEP: i32 = sankasi_toolkit::spacing::S2 as i32;
/// The narrowest the search field may be (BL1779): "Search" and a typed query's start keep their inset inside it.
pub const SEARCH_MIN_W: i32 = 120;
/// The search field inside the row when the buttons are at the left: left edge (clear of the cluster by `SEARCH_CLEARANCE`),
/// top, width (to the sidebar edge at 232), height.
pub const SEARCH_FIELD: (i32, i32, i32, i32) = (BUTTONS_INSET as i32 + SEARCH_CLEARANCE, 3, SIDEBAR_W - SEARCH_STEP - (BUTTONS_INSET as i32 + SEARCH_CLEARANCE), 22);
/// The field when the user put the window buttons on the right: the buttons are not over the sidebar, so it takes its width.
pub const SEARCH_FIELD_BUTTONS_RIGHT: (i32, i32, i32, i32) = (SEARCH_STEP, 3, SIDEBAR_W - 2 * SEARCH_STEP, 22);

thread_local! {
    static UNIFIED: Cell<bool> = const { Cell::new(false) };
    static BUTTONS_RIGHT: Cell<bool> = const { Cell::new(false) };
}

/// The compositor said the round buttons stand at the right (Window buttons setting).
pub fn set_buttons_right(on: bool) {
    BUTTONS_RIGHT.with(|b| b.set(on));
}

/// The search field's rectangle for where the buttons are.
pub fn search_field() -> (i32, i32, i32, i32) {
    if BUTTONS_RIGHT.with(|b| b.get()) { SEARCH_FIELD_BUTTONS_RIGHT } else { SEARCH_FIELD }
}

pub fn set_unified(on: bool) {
    UNIFIED.with(|u| u.set(on));
}

pub fn unified() -> bool {
    UNIFIED.with(|u| u.get())
}

/// How far the app's own frame sits below the top of the window.
pub fn offset_y() -> i32 {
    if unified() { ROW_H } else { 0 }
}

/// Where the sidebar's first row starts in the app's own frame: below the search box normally, 8 px from the top when the
/// search field is in the title row.
pub fn sidebar_top() -> i32 {
    if unified() { 8 } else { 8 + 36 + 8 }
}

/// The room a pane leaves for its page title: the large title is dropped when the pane title is in the row.
pub fn title_h() -> i32 {
    // BL5295/BL5298/BL5299 (reviews 2026-12-11-1943: subtitle crowds the first section heading): 20 px, not 8, so the description that hangs
    // below the title row has its own clear band before the first section heading
    if unified() { 20 } else { crate::panels::PAGE_TITLE_H }
}

/// What a press at (x, y) of the window does in the title row (`None` below it).
#[derive(Debug, PartialEq, Eq)]
pub enum RowPress {
    /// On the compositor's round buttons: not ours.
    Buttons,
    /// On the search field.
    Search,
    /// BL2069: the sidebar's collapse control.
    SidebarToggle,
    /// An empty part of the row: moves the window (a double click maximises).
    Move,
}

pub fn row_press(buttons: sankasi_toolkit::titlebar::Buttons, width: u32, x: i32, y: i32) -> Option<RowPress> {
    if !(0..ROW_H).contains(&y) {
        return None;
    }
    if sankasi_toolkit::titlebar::on_buttons(buttons, width, x, y) {
        return Some(RowPress::Buttons);
    }
    let (fx, fy, fw, fh) = search_field();
    if x >= fx && x < fx + fw && y >= fy && y < fy + fh {
        return Some(RowPress::Search);
    }
    let (tx, ty, tw, th) = sidebar_toggle(width as i32);
    if x >= tx && x < tx + tw && y >= ty && y < ty + th {
        return Some(RowPress::SidebarToggle);
    }
    Some(RowPress::Move)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::titlebar::Buttons;

    #[test]
    fn presses_in_the_row_are_buttons_search_or_move() {
        let b = Buttons::default();
        assert_eq!(row_press(b, 1000, 20, 14), Some(RowPress::Buttons));
        assert_eq!(row_press(b, 1000, 71, 14), Some(RowPress::Buttons));
        assert_eq!(row_press(b, 1000, 120, 14), Some(RowPress::Search));
        assert_eq!(row_press(b, 1000, 600, 14), Some(RowPress::Move));
        assert_eq!(row_press(b, 1000, 120, 28), None, "below the row");
        assert_eq!(row_press(b, 1000, 120, -1), None);
    }

    #[test]
    fn the_search_field_clears_the_buttons_and_stays_in_the_sidebar() {
        let (x, y, w, h) = SEARCH_FIELD;
        assert!(w >= SEARCH_MIN_W, "the field is at least {SEARCH_MIN_W} px wide");
        assert!(x >= BUTTONS_INSET as i32);
        assert!(x + w <= 240);
        assert!(y >= 0 && y + h <= ROW_H);
    }

    #[test]
    fn buttons_on_the_right_free_the_sidebar_for_the_field() {
        set_buttons_right(true);
        let b = Buttons { side: sankasi_toolkit::titlebar::Side::Right, inset: 72, row_height: 28 };
        let (fx, _, fw, _) = search_field();
        assert!(fx + fw <= 240 && fw > SEARCH_FIELD.2, "the field is wider with nothing over the sidebar corner");
        assert_eq!(row_press(b, 1000, 20, 14), Some(RowPress::Search), "the corner is the field now, not buttons");
        assert_eq!(row_press(b, 1000, 960, 14), Some(RowPress::Buttons));
        set_buttons_right(false);
    }

    #[test]
    fn offsets_follow_the_flag_per_thread() {
        set_unified(false);
        assert_eq!((offset_y(), sidebar_top()), (0, 52));
        set_unified(true);
        assert_eq!((offset_y(), sidebar_top(), title_h()), (28, 8, 20));
        set_unified(false);
    }
}

#[cfg(test)]
mod bl4388_tests {
    use super::*;

    #[test]
    fn bl4388_the_column_is_240_sidebar_32_padding_and_at_most_960_wide() {
        set_sidebar_collapsed(false);
        assert_eq!(SIDEBAR_W, 240);
        // the captured 900 px window: 240 + 32 + 564 + 32
        assert_eq!(content_column(900), (272, 900 - 240 - 64));
        // wide windows stop at 960; the column keeps its 32 px left padding
        assert_eq!(content_column(1920), (272, 960));
        assert_eq!(content_column(240 + 64 + 960), (272, 960));
        assert_eq!(content_column(240 + 64 + 959).1, 959);
        // a narrow window never goes negative
        assert_eq!(content_column(200).1, 0);
        assert_eq!(crate::search_view::MAX_CONTENT_W, 960);
        assert!(SCROLL_END_PAD >= 24);
    }
}
