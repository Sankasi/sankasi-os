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
/// BL9086: enforces 12 px side margins so the settings window never extends
/// beyond available bounds at any scale or sidebar state.
pub fn content_column(width: u32) -> (i32, u32) {
    let side = sidebar_w();
    // BL9086: 12 px minimum side margin prevents content from touching window edges
    const SIDE_MARGIN: i32 = 12;
    let left = side + SIDE_MARGIN;
    let available = width as i32 - left - SIDE_MARGIN;
    (left, available.clamp(0, MAX_CONTENT_W) as u32)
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

// BL9028: the sidebar list scrolls. The offset is in logical px (0 = the first row at `sidebar_top`); the viewport is the height of the sidebar
// layer, noted by the painter each frame, so events between frames clamp against what was last shown.
thread_local! {
    static SB_SCROLL: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static SB_VIEW_H: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static SB_SCROLLED_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static SB_FOLLOWED: std::cell::Cell<(Option<usize>, Option<usize>)> = const { std::cell::Cell::new((None, None)) };
}
/// One sidebar row's height. BL10003: the painted rows are the compact BL9877 32 px ones — this constant is
/// the single geometry the paint, the click hit-test, the scroll extent and the reveal-all share, so a pane
/// opened by name lands its row where it is painted (BL9877 shrank the paint to 32 but left this at 36, and
/// the two geometries drifted one row further apart the lower the row sat).
pub const SB_ROW_H: i32 = 32;
/// How long the overlay scrollbar stays after the last scroll, and how long it takes to fade at the end.
pub const SB_BAR_HOLD_MS: u128 = 900;
pub const SB_BAR_FADE_MS: u128 = 400;

pub fn sidebar_scroll() -> i32 {
    SB_SCROLL.with(|c| c.get())
}
pub fn sidebar_view_h() -> i32 {
    SB_VIEW_H.with(|c| c.get())
}
pub fn sidebar_note_view_h(h: i32) {
    SB_VIEW_H.with(|c| c.set(h));
}
/// The list's height: the rows, from `sidebar_top`, and 8 px under the last one.
pub fn sidebar_content_h(count: usize) -> i32 {
    sidebar_top() + count as i32 * SB_ROW_H + 8
}
/// The farthest the list scrolls (0 when it fits, or before the first frame told the viewport).
pub fn sidebar_max_scroll(count: usize) -> i32 {
    let v = sidebar_view_h();
    if v <= 0 { 0 } else { (sidebar_content_h(count) - v).max(0) }
}
pub fn sidebar_clamp(count: usize) {
    SB_SCROLL.with(|c| c.set(c.get().clamp(0, sidebar_max_scroll(count))));
}
/// Scroll by `delta` logical px (positive = down); true when the offset moved. Shows the scrollbar.
pub fn sidebar_scroll_by(delta: i32, count: usize, now: std::time::Instant) -> bool {
    let before = sidebar_scroll();
    SB_SCROLL.with(|c| c.set((before + delta).clamp(0, sidebar_max_scroll(count))));
    SB_SCROLLED_AT.with(|c| c.set(Some(now)));
    sidebar_scroll() != before
}
/// Bring row `i` wholly into the viewport (its 36 px, plus the 8 px margin the list keeps at its ends).
pub fn sidebar_reveal(i: usize, count: usize, now: std::time::Instant) {
    let v = sidebar_view_h();
    if v <= 0 { return; }
    let top = sidebar_top() + i as i32 * SB_ROW_H;
    let (margin_top, margin_bottom) = (if i == 0 { sidebar_top() } else { 4 }, if i + 1 == count { 8 } else { 4 });
    let mut s = sidebar_scroll();
    if top - s < margin_top { s = top - margin_top; }
    if top + SB_ROW_H - s > v - margin_bottom { s = top + SB_ROW_H - (v - margin_bottom); }
    let before = sidebar_scroll();
    SB_SCROLL.with(|c| c.set(s.clamp(0, sidebar_max_scroll(count))));
    if sidebar_scroll() != before { SB_SCROLLED_AT.with(|c| c.set(Some(now))); }
}
/// Follow the selection and the keyboard focus: reveal a row only when its selection or focus CHANGED since the last frame, so a wheel scroll
/// afterwards is not pulled back.
pub fn sidebar_follow(active: usize, focus_row: Option<usize>, count: usize, now: std::time::Instant) {
    let (la, lf) = SB_FOLLOWED.with(|c| c.get());
    if la != Some(active) { sidebar_reveal(active, count, now); }
    if focus_row != lf { if let Some(f) = focus_row { sidebar_reveal(f, count, now); } }
    SB_FOLLOWED.with(|c| c.set((Some(active), focus_row)));
}
/// 0..=1 opacity of the overlay scrollbar: 1 while scrolling and for `SB_BAR_HOLD_MS` after, then fading out over `SB_BAR_FADE_MS`.
pub fn sidebar_bar_opacity(now: std::time::Instant) -> f32 {
    let Some(t) = SB_SCROLLED_AT.with(|c| c.get()) else { return 0.0 };
    let ms = now.saturating_duration_since(t).as_millis();
    if ms <= SB_BAR_HOLD_MS { 1.0 } else if ms >= SB_BAR_HOLD_MS + SB_BAR_FADE_MS { 0.0 } else { 1.0 - (ms - SB_BAR_HOLD_MS) as f32 / SB_BAR_FADE_MS as f32 }
}
pub fn sidebar_bar_animating(now: std::time::Instant) -> bool {
    sidebar_bar_opacity(now) > 0.0
}
#[cfg(test)]
pub fn sidebar_scroll_reset_bar_for_test() {
    SB_SCROLLED_AT.with(|c| c.set(None));
}
#[cfg(test)]
pub fn sidebar_scroll_reset() {
    SB_SCROLL.with(|c| c.set(0));
    SB_SCROLLED_AT.with(|c| c.set(None));
    SB_FOLLOWED.with(|c| c.set((None, None)));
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
    /// BL9958: Back / Forward stepped to another pane.
    PaneChanged,
    /// BL9958: Back / Forward with nowhere to go: the row stays as it is.
    Stay,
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

    /// BL10003 (settings/spotlight-pane-overlaps (4)): the reveal shares the painted row geometry — after
    /// `sidebar_reveal(i)` the row paints wholly inside the viewport (the paint draws row `i` at
    /// `sidebar_top + i * SB_ROW_H - scroll`), for every row of the 38-row list, from any starting scroll. BL9877
    /// shrank the painted rows to 32 px but left this geometry at 36, so the deeper a selected row sat the more
    /// the reveal missed it and the row showed blank at the viewport's edge.
    #[test]
    fn bl10003_reveal_brings_every_row_fully_into_the_viewport() {
        set_unified(true);
        let count = 38;
        let view = 500;
        sidebar_note_view_h(view);
        let now = std::time::Instant::now();
        for start in [0, 137, sidebar_max_scroll(count)] {
            SB_SCROLL.with(|c| c.set(start));
            for i in 0..count {
                sidebar_reveal(i, count, now);
                let s = sidebar_scroll();
                let y = sidebar_top() + i as i32 * SB_ROW_H - s;
                assert!(y >= 0 && y + SB_ROW_H <= view, "row {i} after a reveal from {start}: painted at [{y}, {}) of {view}", y + SB_ROW_H);
            }
        }
        assert_eq!(SB_ROW_H, 32, "the compact BL9877 row is the shared geometry");
        sidebar_scroll_reset();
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

// ─────────────────────────────────────────────────────────────────────────────
// BL9958 (owner/unified-titlebar-toolbar, step 5): the one title row's toolbar, as macOS System Settings has it: Back and
// Forward (a 22 px control each) in front of the sidebar's search field (also a 22 px control, under the sidebar's width),
// the pane's title and "Learn more" in the band right of the sidebar, and the sidebar's collapse control at the row's right.
// The toolkit's `sankasi_toolkit::titlebar_toolbar` component lays the row out (clear of the traffic lights, 8 px apart, a
// control that does not fit dropped); `row_item_at` is the item under a point of the row.
// ─────────────────────────────────────────────────────────────────────────────

use sankasi_toolkit::titlebar::{self as tb_proto, Buttons as TbButtons};
use sankasi_toolkit::titlebar_toolbar::{self as tb, Kind, Spec};

/// The height of a control in the row (macOS: a 22 px control in a 28 px row).
pub const TOOL_ITEM_H: u32 = 22;
/// The width of a Back / Forward control (a square control, as in the macOS toolbar).
pub const TOOL_NAV_W: u32 = TOOL_ITEM_H;
/// The gap between the traffic lights and the first toolbar item (the component's ITEM_GAP).
pub const TOOL_GAP: i32 = tb::ITEM_GAP as i32;
/// The row item ids the component places (`titlebar_toolbar::Item::id`).
pub const ROW_BACK: u32 = 1;
pub const ROW_FORWARD: u32 = 2;
pub const ROW_SEARCH: u32 = 3;
pub const ROW_TITLE: u32 = 4;
pub const ROW_LEARN_MORE: u32 = 5;

thread_local! {
    /// BL9958: the compositor's last word on the buttons (the side, the inset, the row's height).
    static TB_BUTTONS: Cell<TbButtons> = const { Cell::new(TbButtons { side: titlebar_side_default(), inset: BUTTONS_INSET, row_height: ROW_H as u32 }) };
}

const fn titlebar_side_default() -> tb_proto::Side {
    tb_proto::Side::Left
}

/// BL9958: the compositor's last word on the round buttons (its `sankasi_titlebar_v1` `buttons` event).
pub fn set_titlebar_buttons(b: TbButtons) {
    TB_BUTTONS.with(|c| c.set(b));
    set_buttons_right(b.side == tb_proto::Side::Right);
}

/// BL9958: the buttons the row is laid out against.
pub fn row_buttons() -> TbButtons {
    TB_BUTTONS.with(|c| c.get())
}

/// BL9958: what a row item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolItem {
    /// The back button (the pane the visitor came from).
    Back,
    /// The forward button (the pane they went forward to).
    Forward,
    /// The sidebar's search field.
    Search,
    /// The pane's title (text: a press on it is not a control).
    Title,
    /// BL3900: the pane's "Learn more" link.
    LearnMore,
    /// BL2069: the sidebar's collapse control.
    SidebarToggle,
}

impl ToolItem {
    /// The component's id of the item.
    pub fn id(self) -> u32 {
        match self {
            ToolItem::Back => ROW_BACK,
            ToolItem::Forward => ROW_FORWARD,
            ToolItem::Search => ROW_SEARCH,
            ToolItem::Title => ROW_TITLE,
            ToolItem::LearnMore => ROW_LEARN_MORE,
            ToolItem::SidebarToggle => 0,
        }
    }

    /// The item of the component's id, if it is one of the row's.
    pub fn from_id(id: u32) -> Option<ToolItem> {
        match id {
            ROW_BACK => Some(ToolItem::Back),
            ROW_FORWARD => Some(ToolItem::Forward),
            ROW_SEARCH => Some(ToolItem::Search),
            ROW_TITLE => Some(ToolItem::Title),
            ROW_LEARN_MORE => Some(ToolItem::LearnMore),
            _ => None,
        }
    }
}

/// BL9958: one placed item: what it is, and its rectangle (x, y, w, h) in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub item: ToolItem,
    pub rect: (i32, i32, u32, u32),
}

/// BL9958: the row's content rectangle clear of the traffic lights (the component's `content_rect`).
pub fn row_content(width: u32) -> (i32, i32, u32, u32) {
    let (x, y, w, h) = tb_proto::content_rect(row_buttons(), width, tb::EDGE);
    (x as i32, y as i32, w, h)
}

/// BL9958: lay the row out: Back and Forward (when the history has somewhere to go) before the search field, the title and
/// the "Learn more" link after it, and the sidebar's collapse control at the row's right end. `title_w` and `learn_w` are
/// the measured widths of the two texts (0 when neither is drawn).
pub fn layout_row(width: u32, can_back: bool, can_forward: bool, title_w: u32, learn_w: u32) -> Vec<Placed> {
    // What the row asks the component for, in order: Back, Forward, the search field, the title, "Learn more".
    let asked: Vec<(ToolItem, Spec)> = [
        if can_back { Some((ToolItem::Back, Spec { id: ToolItem::Back.id(), kind: Kind::Control, width: TOOL_NAV_W })) } else { None },
        if can_forward { Some((ToolItem::Forward, Spec { id: ToolItem::Forward.id(), kind: Kind::Control, width: TOOL_NAV_W })) } else { None },
        Some((ToolItem::Search, Spec { id: ToolItem::Search.id(), kind: Kind::Control, width: search_w() })),
        if title_w > 0 { Some((ToolItem::Title, Spec { id: ToolItem::Title.id(), kind: Kind::Text, width: title_w })) } else { None },
        if learn_w > 0 { Some((ToolItem::LearnMore, Spec { id: ToolItem::LearnMore.id(), kind: Kind::Control, width: learn_w })) } else { None },
    ]
    .into_iter()
    .flatten()
    .collect();
    let specs: Vec<Spec> = asked.iter().map(|(_, sp)| *sp).collect();
    let row = tb::layout(row_buttons(), width, &specs);
    LAYOUTED.with(|c| c.set(true));
    // Each placed item is the one the component placed for that spec (an item that did not fit is simply absent).
    let mut out: Vec<Placed> = row
        .items
        .iter()
        .filter_map(|it| asked.iter().find(|(_, sp)| sp.id == it.id).map(|(item, _)| Placed { item: *item, rect: it.rect }))
        .collect();
    // The sidebar's collapse control is its own, at the row's right end (clear of the buttons when they stand there).
    let (x, y, w, h) = sidebar_toggle(width as i32);
    out.push(Placed { item: ToolItem::SidebarToggle, rect: (x, y, w as u32, h as u32) });
    out
}

/// BL9958: the search field's width: the sidebar's width less its steps, and, when the window is too narrow for Back and
/// Forward to sit left of the field within the sidebar, less the room they take (their 8 px gaps), never narrower than
/// `SEARCH_MIN_W`. The field starts clear of the traffic lights (the component does not place an item over them).
pub fn search_w() -> u32 {
    let sb = sidebar_w().max(0) as u32;
    let field_at = BUTTONS_INSET.max(TOOL_NAV_W * 2 + TOOL_GAP as u32 * 2);
    let used = field_at.saturating_sub(BUTTONS_INSET);
    sb.saturating_sub(SEARCH_STEP as u32 * 2 + used).max(SEARCH_MIN_W as u32)
}

thread_local! {
    /// BL9958: whether `layout_row` has placed a row since the start.
    static LAYOUTED: Cell<bool> = const { Cell::new(false) };
}

/// BL9958: the item under (x, y) of the row (the last laid-out row), if any.
pub fn row_item_at(placed: &[Placed], x: i32, y: i32) -> Option<ToolItem> {
    if y < 0 || y >= row_buttons().row_height as i32 {
        return None;
    }
    placed
        .iter()
        .find(|p| x >= p.rect.0 && x < p.rect.0 + p.rect.2 as i32 && y >= p.rect.1 && y < p.rect.1 + p.rect.3 as i32)
        .map(|p| p.item)
}
