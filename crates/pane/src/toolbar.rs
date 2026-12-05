// SPDX-License-Identifier: Apache-2.0
//! The title bar's toolbar (owner review 12 Nov, DG-TB): the app's actions in the window's one row, right-aligned before the window
//! controls, and a "..." menu for the ones that do not fit. This is the policy as a pure model: how the actions are cut to what a
//! row can show ([`Action::sanitised`]), where each goes ([`layout`]), what a point hits ([`hit`]) and which actions the menu holds.
//! The compositor draws what this lays out and reports the press; the app only says what its actions are.

use crate::model::Rect;

/// The most actions a window may have in its toolbar.
pub const MAX_ACTIONS: usize = 24;
/// The longest label and icon name kept, in characters.
pub const MAX_LABEL: usize = 48;
pub const MAX_ICON: usize = 40;
/// The size of an icon button and the room round a label.
pub const BUTTON: u32 = 32;
pub const LABEL_PAD: u32 = 10;
pub const GAP: u32 = 2;
/// The widest a button with a label may be.
pub const MAX_BUTTON_W: u32 = 160;

/// One action of a window.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Action {
    /// The app's own number for it, reported back when it is pressed.
    pub id: u32,
    pub label: String,
    /// An icon name; with one the button shows the icon and the label is its name.
    pub icon: String,
    pub enabled: bool,
}

impl Action {
    /// As the compositor keeps it: control characters out, labels and icon names cut. An action with neither a label nor an icon is
    /// dropped (None): there would be nothing to press.
    pub fn sanitised(id: u32, label: &str, icon: &str, flags: u32) -> Option<Action> {
        let clean = |s: &str, max: usize| -> String {
            s.chars()
                .filter(|c| !c.is_control())
                .take(max)
                .collect::<String>()
                .trim()
                .to_string()
        };
        let (label, icon) = (clean(label, MAX_LABEL), clean(icon, MAX_ICON));
        if label.is_empty() && icon.is_empty() {
            return None;
        }
        Some(Action {
            id,
            label,
            icon,
            enabled: flags & 1 == 0,
        })
    }

    /// Whether the button is only an icon.
    pub fn icon_only(&self) -> bool {
        !self.icon.is_empty()
    }
}

/// Where one action went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Index in the list given to [`layout`].
    pub index: usize,
    pub rect: Rect,
}

/// The row: the buttons that fit, and the "..." button with what it holds when some did not.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub overflow: Option<Rect>,
    /// Indices of the actions in the overflow menu, in order.
    pub hidden: Vec<usize>,
}

/// The width a button for the action takes, given the width of its label as drawn.
pub fn button_width(a: &Action, label_w: u32) -> u32 {
    if a.icon_only() {
        BUTTON
    } else {
        (label_w + 2 * LABEL_PAD).clamp(BUTTON, MAX_BUTTON_W)
    }
}

/// Lays the actions out right-aligned in `region` (its right edge is where the last button ends), in the order given, left to right.
/// What does not fit is left for the overflow menu: the last ones go first, so the first actions, the ones the app put first, stay.
/// `label_w` says how wide a label draws.
pub fn layout(actions: &[Action], region: Rect, label_w: &dyn Fn(&str) -> u32) -> Layout {
    let actions = &actions[..actions.len().min(MAX_ACTIONS)];
    if actions.is_empty() || region.width < BUTTON {
        return Layout {
            hidden: if region.width < BUTTON {
                (0..actions.len()).collect()
            } else {
                vec![]
            },
            ..Default::default()
        };
    }
    let widths: Vec<u32> = actions
        .iter()
        .map(|a| button_width(a, label_w(&a.label)))
        .collect();
    let total =
        |n: usize| -> u32 { widths[..n].iter().sum::<u32>() + GAP * n.saturating_sub(1) as u32 };
    // all of them, or as many as fit beside the overflow button
    let fits_all = total(actions.len()) <= region.width;
    let shown = if fits_all {
        actions.len()
    } else {
        let room = region.width.saturating_sub(BUTTON + GAP);
        (0..=actions.len())
            .rev()
            .find(|&n| n == 0 || total(n) <= room)
            .unwrap_or(0)
    };
    let used = total(shown)
        + if fits_all {
            0
        } else {
            GAP * (shown > 0) as u32 + BUTTON
        };
    let mut x = region.x + (region.width - used.min(region.width)) as i32;
    let mut slots = Vec::new();
    for (i, w) in widths.iter().take(shown).enumerate() {
        slots.push(Slot {
            index: i,
            rect: Rect {
                x,
                y: region.y,
                width: *w,
                height: region.height,
            },
        });
        x += (*w + GAP) as i32;
    }
    let overflow = (!fits_all).then_some(Rect {
        x,
        y: region.y,
        width: BUTTON,
        height: region.height,
    });
    Layout {
        slots,
        overflow,
        hidden: if fits_all {
            vec![]
        } else {
            (shown..actions.len()).collect()
        },
    }
}

/// What a point on the row hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The action at this index of the list.
    Action(usize),
    Overflow,
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.width as i32 && y < r.y + r.height as i32
}

pub fn hit(l: &Layout, x: i32, y: i32) -> Option<Hit> {
    if let Some(s) = l.slots.iter().find(|s| inside(s.rect, x, y)) {
        return Some(Hit::Action(s.index));
    }
    l.overflow
        .filter(|r| inside(*r, x, y))
        .map(|_| Hit::Overflow)
}

/// The overflow menu: a column of rows hanging from the "..." button, kept inside `screen`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub rect: Rect,
    /// One row per hidden action: its index in the list and its row.
    pub rows: Vec<(usize, Rect)>,
}

pub const MENU_ROW_H: u32 = 28;
pub const MENU_W: u32 = 220;
pub const MENU_PAD: u32 = 4;

pub fn menu(hidden: &[usize], anchor: Rect, screen: Rect) -> Menu {
    let h = hidden.len() as u32 * MENU_ROW_H + 2 * MENU_PAD;
    let mut x = anchor.x + anchor.width as i32 - MENU_W as i32;
    let mut y = anchor.y + anchor.height as i32 + 2;
    x = x.clamp(
        screen.x,
        (screen.x + screen.width as i32 - MENU_W as i32).max(screen.x),
    );
    y = y.clamp(
        screen.y,
        (screen.y + screen.height as i32 - h as i32).max(screen.y),
    );
    let rows = hidden
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            (
                i,
                Rect {
                    x: x + MENU_PAD as i32,
                    y: y + (MENU_PAD + n as u32 * MENU_ROW_H) as i32,
                    width: MENU_W - 2 * MENU_PAD,
                    height: MENU_ROW_H,
                },
            )
        })
        .collect();
    Menu {
        rect: Rect {
            x,
            y,
            width: MENU_W,
            height: h,
        },
        rows,
    }
}

impl Menu {
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.rows
            .iter()
            .find(|(_, r)| inside(*r, x, y))
            .map(|(i, _)| *i)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        inside(self.rect, x, y)
    }
}
