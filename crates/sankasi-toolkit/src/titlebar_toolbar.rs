//! BL9958 (owner/unified-titlebar-toolbar): one title bar + toolbar for every Sankasi app.
//!
//! macOS draws an app's toolbar IN the title row: the traffic lights sit over the client at the standard offsets, the
//! toolbar's buttons, fields and menus share that row, and the compositor draws no separate title band. Each app used to
//! work this out for itself (Settings' `layout::row_press`, Store's `ui_titlebar`, Files' `toolbar`, Terminal's `tabs`),
//! so the traffic-light inset, the gaps and the drag behaviour differed per app. This module is the one place that
//! answers three questions for a row:
//!
//!   * where may the app's own content go (`content_rect`, re-exported geometry from `titlebar`),
//!   * where does each toolbar item sit (`layout`), and
//!   * what does a press at (x, y) do (`press`): the compositor's buttons, one of the app's items, or a window move.
//!
//! The row's height and the buttons' inset come from the compositor's `sankasi_titlebar_v1` `buttons` event
//! (`titlebar::Buttons`); nothing here assumes a width.
#![allow(missing_docs, clippy::all)]

use crate::titlebar::{self, Buttons, Side};

/// The standard title row height, until the compositor's first `buttons` event says otherwise.
pub const ROW_H: u32 = 28;
/// The standard room kept clear of the traffic lights (three 12 px buttons at 20 px offsets, plus a margin).
pub const BUTTONS_INSET: u32 = 96;
/// The gap between two toolbar items.
pub const ITEM_GAP: u32 = 8;
/// The app's own margin at the row's outer edge.
pub const EDGE: u32 = 12;
/// The height a control takes in the row (macOS: a 22 px control in a 28 px row).
pub const CONTROL_H: u32 = 22;

/// What an app puts in its title row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A control the app handles: a button, a segmented control, a popup, a search field.
    Control,
    /// Text the app draws and does not handle: the window's title.
    Text,
    /// A vertical rule between groups; takes `width` px and no press.
    Separator,
}

/// One item an app asks to lay out: an id the app knows, what it is, and how wide it is (measured by the app).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub id: u32,
    pub kind: Kind,
    pub width: u32,
}

/// An item where it was placed: the id, the kind, and its rectangle in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: u32,
    pub kind: Kind,
    pub rect: (i32, i32, u32, u32),
}

/// A laid-out row: the items in order, and the room left over (which moves the window).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub items: Vec<Item>,
    /// The row's content rectangle (x, y, w, h) in window coordinates: clear of the traffic lights.
    pub content: (i32, i32, u32, u32),
    /// The right-hand room after the last item, when there is any.
    pub trailing: u32,
}

impl Row {
    /// BL10066: the row with one control (id `id`, the width it was asked for) kept where the plain layout put it: that
    /// control keeps its rect however many controls precede it (a search field that stays in its place, BL1689). Items
    /// left of it are laid out from the right of the row back to it, 8 px apart, a control that does not fit dropped; items
    /// right of it are kept as placed when the row's content holds them, and dropped when it does not.
    pub fn with_fixed(self, id: u32, width: u32) -> Row {
        let Some(i) = self.items.iter().position(|it| it.id == id) else { return self };
        if self.items[i].rect.2 != width {
            return self;
        }
        let fixed = self.items[i];
        let end = self.content.0 as i32 + self.content.2 as i32;
        let before: Vec<Item> = self
            .items
            .iter()
            .filter(|it| it.id != id && it.rect.0 + it.rect.2 as i32 <= fixed.rect.0)
            .rev()
            .fold(Vec::new(), |mut acc: Vec<Item>, it| {
                let (mut it, used) = (*it, acc.iter().map(|a| a.rect.2 + ITEM_GAP).sum::<u32>() + fixed.rect.2 + ITEM_GAP);
                if used.saturating_add(it.rect.2) > self.content.2 || (it.rect.0 + it.rect.2 as i32) < self.content.0 as i32 {
                    acc
                } else {
                    it.rect = (fixed.rect.0 - used as i32, it.rect.1, it.rect.2, it.rect.3);
                    acc.push(it);
                    acc
                }
            });
        let after: Vec<Item> = self
            .items
            .iter()
            .filter(|it| it.id != id && it.rect.0 + it.rect.2 as i32 > fixed.rect.0)
            .filter(|it| it.rect.0 + it.rect.2 as i32 <= end)
            .cloned()
            .collect();
        let mut items = Vec::with_capacity(self.items.len());
        items.extend(before);
        items.push(fixed);
        items.extend(after);
        Row { items, ..self }
    }
}

/// Lay a row's items out from the left, after the traffic lights, `ITEM_GAP` apart, vertically centred.
///
/// Items that do not fit the content width are dropped (the app is expected to hide or collapse them, as macOS does);
/// the row keeps their ids out of `items` so a press cannot reach an invisible control.
pub fn layout(buttons: Buttons, width: u32, specs: &[Spec]) -> Row {
    let (cx, cy, cw, ch) = titlebar::content_rect(buttons, width, EDGE);
    let mut items = Vec::new();
    let mut used = 0u32;
    for s in specs {
        // An item that does not fit the content width is left out rather than clipped: the app hides or collapses it,
        // as macOS does, and a press can never reach a control that is not drawn.
        if s.width == 0 || used.saturating_add(s.width).saturating_add(ITEM_GAP) > cw {
            continue;
        }
        let h = if s.kind == Kind::Separator { ch } else { CONTROL_H.min(ch) };
        let y = cy as i32 + ((ch - h) / 2) as i32;
        items.push(Item { id: s.id, kind: s.kind, rect: (cx as i32 + used as i32, y, s.width, h) });
        used += s.width + ITEM_GAP;
    }
    Row { items, content: (cx as i32, cy as i32, cw, ch), trailing: cw.saturating_sub(used) }
}

/// What a press at (x, y) of the window does in the title row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// On the compositor's traffic lights: not the app's.
    Buttons,
    /// One of the app's own items, by id.
    Item(u32),
    /// An empty part of the row: the app moves the window (a double click maximises it).
    Move,
    /// Below (or above) the row: outside the title bar entirely.
    Outside,
}

/// What a press at (x, y) does: the compositor's buttons, one of the row's items, or a window move.
pub fn press(row: &Row, buttons: Buttons, width: u32, x: i32, y: i32) -> Press {
    if y < 0 || y >= buttons.row_height as i32 {
        return Press::Outside;
    }
    if titlebar::on_buttons(buttons, width, x, y) {
        return Press::Buttons;
    }
    for it in &row.items {
        let (ix, iy, iw, ih) = it.rect;
        if x >= ix && x < ix + iw as i32 && y >= iy && y < iy + ih as i32 {
            return match it.kind {
                // A Text or Separator is not a control: the press there moves the window.
                Kind::Control => Press::Item(it.id),
                _ => Press::Move,
            };
        }
    }
    Press::Move
}

/// Whether the row may take a window move at (x, y): the empty part of it, never the traffic lights or a control.
pub fn draggable(row: &Row, buttons: Buttons, width: u32, x: i32, y: i32) -> bool {
    matches!(press(row, buttons, width, x, y), Press::Move)
}

/// The side the traffic lights stand on, for an app that lays its own frame out around them.
pub fn buttons_side(buttons: Buttons) -> Side {
    buttons.side
}

#[cfg(test)]
mod bl9958_tests {
    use super::*;

    fn b() -> Buttons {
        Buttons { side: Side::Left, inset: BUTTONS_INSET, row_height: ROW_H }
    }

    #[test]
    fn bl9958_the_first_item_starts_clear_of_the_traffic_lights() {
        let row = layout(b(), 1000, &[Spec { id: 1, kind: Kind::Control, width: 60 }]);
        let (cx, cy, cw, ch) = row.content;
        assert_eq!((cx, cy, cw, ch), (BUTTONS_INSET as i32, 0, 1000 - BUTTONS_INSET - EDGE, ROW_H));
        let (x, y, w, h) = row.items[0].rect;
        assert_eq!(x, BUTTONS_INSET as i32, "the item starts clear of the traffic lights");
        assert_eq!(h, CONTROL_H);
        assert_eq!(y, ((ROW_H - CONTROL_H) / 2) as i32, "the control is centred in the 28 px row");
        assert!(x >= BUTTONS_INSET as i32, "no item is ever under the traffic lights");
    }

    #[test]
    fn bl9958_items_sit_eight_px_apart_in_order() {
        let row = layout(b(), 1000, &[
            Spec { id: 1, kind: Kind::Control, width: 40 },
            Spec { id: 2, kind: Kind::Separator, width: 1 },
            Spec { id: 3, kind: Kind::Text, width: 100 },
        ]);
        let ids: Vec<u32> = row.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        let r1 = row.items[0].rect;
        let r2 = row.items[1].rect;
        let r3 = row.items[2].rect;
        assert_eq!(r2.0 - (r1.0 + r1.2 as i32), ITEM_GAP as i32);
        assert_eq!(r3.0 - (r2.0 + r2.2 as i32), ITEM_GAP as i32);
        assert_eq!(row.items[1].rect.3, ROW_H, "a separator spans the row");
    }

    #[test]
    fn bl9958_an_item_that_does_not_fit_is_dropped_rather_than_drawn_off_the_row() {
        // 200 px of content: a 150 px field plus a 100 px button cannot both be there.
        let narrow = Buttons { side: Side::Left, inset: 0, row_height: ROW_H };
        let row = layout(narrow, 200, &[
            Spec { id: 1, kind: Kind::Control, width: 150 },
            Spec { id: 2, kind: Kind::Control, width: 100 },
        ]);
        let ids: Vec<u32> = row.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![1], "the second control is dropped, not clipped off the window");
    }

    #[test]
    fn bl9958_a_press_is_the_compositors_buttons_an_item_or_a_window_move() {
        let row = layout(b(), 1000, &[Spec { id: 7, kind: Kind::Control, width: 60 }]);
        let (x, _, w, _) = row.items[0].rect;
        assert_eq!(press(&row, b(), 1000, 20, 14), Press::Buttons, "over the traffic lights");
        assert_eq!(press(&row, b(), 1000, x + w as i32 / 2, 14), Press::Item(7), "on the control");
        assert_eq!(press(&row, b(), 1000, x + w as i32 + 40, 14), Press::Move, "the empty row moves the window");
        assert_eq!(press(&row, b(), 1000, 500, ROW_H as i32), Press::Outside, "below the row");
        assert_eq!(press(&row, b(), 1000, 500, -1), Press::Outside);
    }

    #[test]
    fn bl9958_text_and_separators_are_not_controls_so_a_press_on_them_moves_the_window() {
        let row = layout(b(), 1000, &[Spec { id: 3, kind: Kind::Text, width: 100 }]);
        let (x, _, w, _) = row.items[0].rect;
        assert_eq!(press(&row, b(), 1000, x + w as i32 / 2, 14), Press::Move);
        assert!(draggable(&row, b(), 1000, x + w as i32 / 2, 14), "the title is part of the drag area");
        assert!(!draggable(&row, b(), 1000, 20, 14), "never the traffic lights");
    }

    #[test]
    fn bl9958_the_buttons_on_the_right_leave_the_toolbar_room_at_the_left() {
        let right = Buttons { side: Side::Right, inset: BUTTONS_INSET, row_height: ROW_H };
        let row = layout(right, 1000, &[Spec { id: 1, kind: Kind::Control, width: 60 }]);
        let (x, _, _, _) = row.items[0].rect;
        assert_eq!(x, EDGE as i32, "the toolbar starts at the left edge margin");
        assert_eq!(buttons_side(right), Side::Right);
        assert_eq!(press(&row, right, 1000, 960, 14), Press::Buttons, "the corner is the traffic lights");
    }

    #[test]
    fn bl9958_files_style_toolbar_gap_remains_draggable_at_owner_widths() {
        for width in [900, 1200, 1920] {
            let row = layout(b(), width, &[
                Spec { id: 1, kind: Kind::Control, width: 180 },
                Spec { id: 2, kind: Kind::Control, width: 220 },
            ]);
            let gap_x = row.items[0].rect.0 + row.items[0].rect.2 as i32 + 4;
            assert!(draggable(&row, b(), width, gap_x, 14), "toolbar gap must move at width {width}");
            assert!(!draggable(&row, b(), width, row.items[1].rect.0 + 10, 14));
        }
    }
}
