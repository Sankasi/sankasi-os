//! BL4799: the input-source popover (Super+K): an anchored menu that shows the
//! active keyboard source, the other enabled sources and a Settings action.
//! The model the keys drive (Up/Down/Enter/Escape); shell/input_source_popover.rs
//! draws it. Selecting a source queues `pending_layout_switch`, the same path
//! Super+Space uses, so the seat's clients get the new keymap.

use crate::state::{CompositorState, Rect};

pub const MENU_W: u32 = 240;
pub const ROW_H: u32 = 36;
pub const PAD_Y: u32 = 6;
pub const EDGE: i32 = 8;
/// Anchored under the top bar's right cluster where the layout indicator sits.
pub const ANCHOR_TOP: i32 = 40;
pub const SETTINGS_LABEL: &str = "Keyboard settings";

#[derive(Debug, Clone, PartialEq)]
pub struct InputSourceMenu {
    pub sources: Vec<String>,
    pub active: usize,
    pub index: usize,
    pub opened: std::time::Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Active,
    Source,
    Settings,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub kind: RowKind,
}

/// Open the popover over `sources` (evdev layout codes, e.g. "us", "de");
/// the active one is the last layout the seat switched to.
pub fn open(state: &mut CompositorState, sources: Vec<String>) -> bool {
    if sources.is_empty() {
        return false;
    }
    let active = state
        .last_layout_switch
        .as_ref()
        .and_then(|(l, _)| sources.iter().position(|s| s == l))
        .unwrap_or(0);
    state.input_source_menu = Some(InputSourceMenu {
        sources,
        active,
        index: active,
        opened: std::time::Instant::now(),
    });
    state.wayland_dirty = true;
    true
}

pub fn close(state: &mut CompositorState) {
    if state.input_source_menu.take().is_some() {
        state.wayland_dirty = true;
    }
}

/// What Enter chose.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    /// A source row was activated: the layout code to switch to.
    Select(String),
    /// The Settings action row was activated.
    Settings,
}

/// A key (evdev keycode) while the popover is open. Returns what Enter chose.
pub fn key(state: &mut CompositorState, keycode: u32) -> Action {
    let Some(menu) = state.input_source_menu.clone() else {
        return Action::None;
    };
    const UP: u32 = 103;
    const DOWN: u32 = 108;
    const ESC: u32 = 1;
    let n = menu.sources.len() + 1; // + the Settings row
    match keycode {
        ESC => {
            close(state);
            Action::None
        }
        UP | DOWN => {
            let index = if keycode == DOWN {
                (menu.index + 1) % n
            } else {
                (menu.index + n - 1) % n
            };
            state.input_source_menu = Some(InputSourceMenu { index, ..menu });
            state.wayland_dirty = true;
            Action::None
        }
        28 | 96 => {
            let action = if menu.index < menu.sources.len() {
                Action::Select(menu.sources[menu.index].clone())
            } else {
                Action::Settings
            };
            close(state);
            action
        }
        _ => Action::None,
    }
}

/// The rows the popover shows: every source (the active one first, marked) and
/// the Settings action.
pub fn rows(state: &CompositorState) -> Option<Vec<Row>> {
    let menu = state.input_source_menu.as_ref()?;
    let mut rows = Vec::with_capacity(menu.sources.len() + 1);
    for (i, s) in menu.sources.iter().enumerate() {
        let label = crate::input::layout_display_name(s);
        rows.push(Row {
            label,
            kind: if i == menu.active { RowKind::Active } else { RowKind::Source },
        });
    }
    rows.push(Row { label: SETTINGS_LABEL.to_string(), kind: RowKind::Settings });
    Some(rows)
}

/// Height of the popover with `n` rows, logical px.
pub fn menu_height(n: usize) -> u32 {
    2 * PAD_Y + (n as u32) * ROW_H
}

/// The popover's rect, anchored top-right (under the top bar's layout
/// indicator), kept EDGE px from the screen's edges.
pub fn menu_rect(w: u32, h: u32, n: usize) -> Rect {
    let ht = menu_height(n);
    let x = (w as i32 - EDGE - MENU_W as i32).max(EDGE);
    let y = ANCHOR_TOP.max(EDGE);
    let y = y.min((h as i32 - EDGE - ht as i32).max(EDGE));
    Rect { x, y, width: MENU_W, height: ht }
}

/// (menu rect, one rect per row) in logical px.
pub fn row_rects(state: &CompositorState, w: u32, h: u32) -> Option<(Rect, Vec<Rect>)> {
    let rows = rows(state)?;
    let menu = menu_rect(w, h, rows.len());
    let rs = rows
        .iter()
        .enumerate()
        .map(|(i, _)| Rect {
            x: menu.x,
            y: menu.y + PAD_Y as i32 + ((i as u32) * ROW_H) as i32,
            width: MENU_W,
            height: ROW_H,
        })
        .collect();
    Some((menu, rs))
}
