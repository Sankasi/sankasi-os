//! BL9958 (owner/unified-titlebar-toolbar): the Terminal's unified title row laid out by the toolkit's
//! `sankasi_toolkit::titlebar_toolbar` component.
//!
//! The row is the 36 px title row the compositor gives (`tabs::set_unified_titlebar`): its items are the tabs, the split
//! controls, the Find button and the New tab button, each measured by the app (the same rects the painter draws and the
//! pointers hit) and placed by the component clear of the compositor's traffic lights, 8 px apart; an item that does not
//! fit is dropped. What a press in the row does (`row_press`) is the component's answer: one of the row's items, the
//! compositor's buttons, an empty part of the row (a window move), or a miss.
use std::cell::RefCell;

use sankasi_toolkit::titlebar::{self, Buttons, Side};
use sankasi_toolkit::titlebar_toolbar::{self as tb, Kind, Spec};

use crate::tabs::{self, StripButton, TabManager};

/// A row item: a tab's index, or one of the strip's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemId {
    Tab(usize),
    Button(StripButton),
}

/// A laid-out row: the items in order (id, x, width) and the content rectangle (x, w) clear of the traffic lights.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub items: Vec<(ItemId, i32, u32)>,
    pub content: (i32, u32),
}

/// What a press at (x, y) of the window does in the title row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// On the compositor's round buttons: not the app's.
    Buttons,
    /// On one of the row's items.
    Item(ItemId),
    /// On an empty part of the row: the app moves the window (a double press maximises it).
    Move,
    /// Outside the row.
    Outside,
}

thread_local! {
    /// The side the compositor's buttons stand on (set by the frame from the window's `buttons` event).
    static BUTTONS_SIDE: std::cell::Cell<Side> = const { Cell_new(Side::Left) };
    /// The row laid out by the last frame (empty before the first one).
    static ROW: RefCell<Option<Row>> = const { RefCell::new(None) };
}

const fn Cell_new(side: Side) -> std::cell::Cell<Side> {
    std::cell::Cell::new(side)
}

/// The buttons the row is laid out against: the side the compositor said, the room kept clear of the traffic lights (the
/// strip's inset, never less than what the compositor asked for), the title row's height.
pub fn buttons() -> Buttons {
    Buttons { side: BUTTONS_SIDE.with(|s| s.get()), inset: tabs::strip_inset().max(72), row_height: tabs::ROW_H }
}

/// The compositor said the round buttons stand at `side`.
pub fn set_buttons_side(side: Side) {
    BUTTONS_SIDE.with(|s| s.set(side));
}

/// The row's items in order: the tabs, then the strip's buttons (the split controls, Find, New tab) when the window is
/// wide enough for them, each with the width its rect gives.
fn items_of(tabs: &TabManager, width: u32) -> Vec<(ItemId, u32)> {
    let mut out: Vec<(ItemId, u32)> = tabs
        .strip_layout(width)
        .iter()
        .enumerate()
        .map(|(i, (_, w))| (ItemId::Tab(i), *w))
        .filter(|(_, w)| *w > 0)
        .collect();
    if tabs::strip_buttons_visible(width) {
        for b in [StripButton::SplitStacked, StripButton::Split, StripButton::Find, StripButton::NewTab] {
            let (_, _, w, _) = tabs::strip_button_rect(width, b);
            out.push((ItemId::Button(b), w));
        }
    }
    out
}

/// Lay the row's items out by the component (kept for the presses of this frame) and return them.
pub fn layout_row(tabs: &TabManager, width: u32) -> Row {
    let (buttons, width) = (buttons(), width);
    let items = items_of(tabs, width);
    let specs: Vec<Spec> = items
        .iter()
        .enumerate()
        .map(|(i, (_, w))| Spec { id: i as u32, kind: Kind::Control, width: *w })
        .collect();
    let row = tb::layout(buttons, width, &specs);
    let placed: Vec<(ItemId, i32, u32)> = row
        .items
        .iter()
        .filter_map(|it| items.get(it.id as usize).map(|(id, _)| (*id, it.rect.0, it.rect.2)))
        .collect();
    let out = Row { items: placed, content: (row.content.0, row.content.2) };
    ROW.with(|r| *r.borrow_mut() = Some(out.clone()));
    out
}

/// What a press at (x, y) of the window does in the title row: the last laid-out row's item under the pointer, the
/// compositor's buttons, an empty part of the row, or a miss outside it.
pub fn row_press(width: u32, x: i32, y: i32) -> Press {
    let buttons = buttons();
    if y < 0 || y >= buttons.row_height as i32 {
        return Press::Outside;
    }
    if titlebar::on_buttons(buttons, width, x, y) {
        return Press::Buttons;
    }
    match ROW.with(|r| r.borrow().clone()) {
        Some(row) => match row.items.iter().find(|(_, ix, iw)| x >= *ix && x < *ix + *iw as i32) {
            Some((id, _, _)) => Press::Item(*id),
            None => Press::Move,
        },
        // No row laid out yet (before the first frame): the whole content is empty room.
        None => Press::Move,
    }
}

/// Whether the row may take a window move at (x, y): an empty part of it, never the traffic lights or an item.
pub fn draggable(width: u32, x: i32, y: i32) -> bool {
    row_press(width, x, y) == Press::Move
}

/// The row laid out by the last frame (empty before the first one).
pub fn last_row() -> Row {
    ROW.with(|r| r.borrow().clone().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window 1200 px wide with `n` tabs.
    fn tm(n: usize) -> TabManager {
        let cfg = crate::config::TermConfig { width: 1200, height: 700, ..Default::default() };
        let mut t = TabManager::new_with_size(&cfg, 1200, 700);
        while t.len() < n {
            t.new_tab(&cfg);
        }
        t.set_window(1200, 700);
        t
    }

    /// An x in the row's content with no item of the row under it.
    fn free_x(row: &Row) -> Option<i32> {
        let (cx, cw) = row.content;
        let end = cx + cw as i32;
        (cx..end).find(|x| !row.items.iter().any(|(_, ix, iw)| *x >= *ix && *x < *ix + *iw as i32))
    }

    #[test]
    fn bl9958_the_tabs_and_the_strip_buttons_are_the_rows_items_after_the_traffic_lights() {
        let t = tm(2);
        let row = layout_row(&t, 1200);
        let ids: Vec<ItemId> = row.items.iter().map(|(id, _, _)| *id).collect();
        assert!(ids.contains(&ItemId::Tab(0)) && ids.contains(&ItemId::Tab(1)));
        assert!(ids.contains(&ItemId::Button(StripButton::NewTab)), "the New tab button is an item: {:?}", ids);
        assert!(ids.contains(&ItemId::Button(StripButton::SplitStacked)), "the split controls are items");
        for (id, x, w) in &row.items {
            assert!(*x >= row.content.0, "{id:?} at {x} is under the traffic lights");
            assert!(*x + *w as i32 <= 1200, "{id:?} is inside the window");
        }
        assert_eq!(row.content.0, 72, "the content starts after the traffic lights");
        assert_eq!(row.content.0 + row.content.1 as i32, 1200 - tb::EDGE as i32, "the content ends at the app's margin");
        let new_tab_end = ids.iter().zip(row.items.iter()).find(|(id, _)| **id == ItemId::Button(StripButton::NewTab)).map(|(_, it)| it.1 + it.2 as i32).unwrap();
        assert!(new_tab_end > row.items[0].1, "the New tab button is after the first tab");
    }

    #[test]
    fn bl9958_a_press_is_a_tabs_item_the_compositors_buttons_an_empty_part_of_the_row_or_a_miss() {
        let t = tm(2);
        let row = layout_row(&t, 1200);
        let (first, x, w) = row.items[0];
        assert_eq!(first, ItemId::Tab(0));
        assert!(x >= 72 && w > 0);
        assert_eq!(row_press(1200, x + w as i32 / 2, 14), Press::Item(ItemId::Tab(0)));
        let new_tab = row.items.iter().find(|(id, ..)| *id == ItemId::Button(StripButton::NewTab)).expect("New tab is placed");
        assert_eq!(row_press(1200, new_tab.1 + new_tab.2 as i32 / 2, 14), Press::Item(ItemId::Button(StripButton::NewTab)));
        assert_eq!(row_press(1200, 20, 14), Press::Buttons, "over the traffic lights");
        let free = free_x(&row).expect("the row has an empty part");
        assert_eq!(row_press(1200, free, 14), Press::Move, "an empty part of the row");
        assert!(draggable(1200, free, 14));
        assert_eq!(row_press(1200, 600, tabs::ROW_H as i32), Press::Outside, "below the row");
    }

    #[test]
    fn bl9958_the_items_are_in_order_and_the_component_leaves_their_gaps_to_the_row() {
        let t = tm(3);
        let row = layout_row(&t, 1400);
        for a in row.items.windows(2) {
            let (_, x1, w1) = a[0];
            let (id2, x2, _) = a[1];
            assert!(x2 >= x1 + w1 as i32, "{id2:?} is right of the item before it");
        }
        let (cx, cw) = row.content;
        assert!(cx >= 72 && cx + cw as i32 <= 1400);
        let last = row.items.last().expect("the row has items");
        let gap = cx + cw as i32 - (last.1 + last.2 as i32);
        assert!(gap >= 0, "nothing is past the row's content");
        assert_eq!(row_press(1400, 10, 10), Press::Buttons, "the corner is the compositor's");
    }
}
