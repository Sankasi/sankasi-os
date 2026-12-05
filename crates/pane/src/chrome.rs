// SPDX-License-Identifier: Apache-2.0
//! The window chrome row: one row above every window that carries the document (its title or its tabs) and the window's controls,
//! and nothing else. The app's name is said once, by the global menu row in the top bar, so the window does not repeat it; an app's
//! own header that only repeats the name or the document is dropped ([`header_repeats_identity`]).
//!
//! This is the policy, a pure model: what the row says ([`identity`]), where its parts go ([`row`]), how visible the controls are
//! ([`control_alpha`]) and the tile picker the Tile control opens ([`picker`]). The compositor draws what the model lays out; the
//! engine asks [`header_repeats_identity`] for its app bars. Sizes come in as [`Metrics`], which default to `design/tokens.json`
//! `chrome` (the compositor passes its own, a test keeps the two equal).

use crate::model::{tile_rect, Rect, TileZone, WindowId};
use crate::tabs::{layout_strip, TabGroup, TabSlot};

/// The sizes the row is laid out with, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub bar_h: u32,
    pub pad: u32,
    pub hit_w: u32,
    pub hit_h: u32,
    pub gap: u32,
    pub icon: u32,
    pub icon_gap: u32,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            bar_h: 36,
            pad: 12,
            hit_w: 36,
            hit_h: 32,
            gap: 1,
            icon: 16,
            icon_gap: 8,
        }
    }
}

/// The window controls, in the order they sit from the right: Close, Maximise, Minimise, then Tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Tile,
    Minimise,
    Maximise,
    Close,
}

/// Who a window is, for the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The document part of the title: "" when the window has none (its title is the app's name).
    pub document: String,
    /// What the row's title text says; `None` leaves it empty (the top bar names the app).
    pub title_text: Option<String>,
}

const SEPARATORS: [&str; 5] = [" — ", " – ", " - ", " | ", ": "];

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The document of a window title: the title less the app's name where it is joined on with a separator (`Budget — Sheets`,
/// `Sheets: Budget`); "" when the title is just the name or empty.
pub fn document_of(app_name: &str, window_title: &str) -> String {
    let first = window_title.split('\n').next().unwrap_or("").trim();
    if first.is_empty() || same(first, app_name) {
        return String::new();
    }
    for sep in SEPARATORS {
        if let Some((a, b)) = first.rsplit_once(sep) {
            if same(b, app_name) {
                return a.trim().to_string();
            }
        }
        if let Some((a, b)) = first.split_once(sep) {
            if same(a, app_name) {
                return b.trim().to_string();
            }
        }
    }
    first.to_string()
}

/// What the row says for a window. The top bar's menu row names the app of the window that has the keys, so for that window the row says
/// only its document (and nothing when it has none): the owner's audit of 12 Nov, item 1, no app name three times over. A window that
/// does not have the keys has no menu row naming it, so its row names it: "Document \u{2014} App", else the app's name; a title bar is
/// never left with only an icon where nothing else says who the window is.
pub fn identity(app_name: &str, window_title: &str, focused: bool) -> Identity {
    let document = document_of(app_name, window_title);
    // 14 Nov: the compositor title bar shows only controls (close/maximize/minimize),
    // never any text regardless of focus state or document title.
    let _ = (focused, app_name);
    Identity {
        document,
        title_text: None,
    }
}

/// Whether an app's own header text only repeats who the window is (the app's name, the document, or the whole title): such a header
/// text is dropped, as the row above already says it.
pub fn header_repeats_identity(header: &str, app_name: &str, window_title: &str) -> bool {
    let h = header.trim();
    if h.is_empty() {
        return false;
    }
    let doc = document_of(app_name, window_title);
    same(h, app_name)
        || same(h, window_title.split('\n').next().unwrap_or(""))
        || (!doc.is_empty() && same(h, &doc))
}

/// The pointer, as far as the row cares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    pub over_row: bool,
    pub over: Option<Control>,
    pub pressed: Option<Control>,
}

/// How visible a control is: 1.0 fully, 0.0 not drawn (and not hit). A window in focus shows its controls quietly, so they can be
/// found; a pointer on the row brings them to full strength, and the one under it is drawn as the one pressed; a window out of focus
/// shows its controls dimmed (BL658: reduced opacity distinct from hover-brightened and active states) so the traffic lights remain
/// visible but clearly inactive. Tile stays hidden on a window that cannot be tiled.
pub fn control_alpha(control: Control, focused: bool, pointer: Pointer) -> f32 {
    if pointer.over == Some(control) || pointer.pressed == Some(control) {
        return 1.0;
    }
    if pointer.over_row {
        return 1.0;
    }
    if focused {
        match control {
            Control::Close | Control::Maximise | Control::Minimise => 0.6,
            Control::Tile => 0.45,
        }
    } else {
        // BL658: inactive buttons are dimmed but visible (0.3), distinct from
        // active-resting (0.6) and hover/pointer-on-row (1.0).
        match control {
            Control::Close | Control::Maximise | Control::Minimise => 0.3,
            Control::Tile => 0.0,
        }
    }
}

/// A control as laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSlot {
    pub control: Control,
    pub rect: Rect,
    pub alpha: f32,
    /// Whether a click lands on it (it is drawn at all).
    pub hit: bool,
}

/// What the row needs to know about a window.
#[derive(Clone, Debug)]
pub struct Facts {
    pub app_name: String,
    pub window_title: String,
    pub focused: bool,
    /// The window's tab group when it is in one, and each member's title (document or app name) for the strip.
    pub tabs: Option<TabGroup>,
    pub tab_titles: Vec<(WindowId, String)>,
    /// The window can be tiled (it is resizable and not full screen).
    pub tileable: bool,
    pub resizable: bool,
}

/// The laid-out row.
#[derive(Clone, Debug)]
pub struct Row {
    pub identity: Identity,
    pub controls: Vec<ControlSlot>,
    /// The tab strip when the window is in a group, else empty.
    pub strip: Vec<TabSlot>,
    /// Where the icon goes.
    pub icon: Rect,
    /// Where the title text (or the tab strip) goes: between the icon and the controls.
    pub text: Rect,
}

/// Lays the row out in `bar` (the window's width, `metrics.bar_h` tall).
pub fn row(facts: &Facts, bar: Rect, pointer: Pointer, m: Metrics) -> Row {
    let identity = identity(&facts.app_name, &facts.window_title, facts.focused);
    // controls, right to left
    let mut order = vec![Control::Close];
    if facts.resizable {
        order.push(Control::Maximise);
    }
    order.push(Control::Minimise);
    if facts.tileable {
        order.push(Control::Tile);
    }
    let y = bar.y + (m.bar_h.saturating_sub(m.hit_h) / 2) as i32;
    let mut x = bar.x + bar.width as i32 - m.pad as i32;
    let mut controls = Vec::new();
    for c in order {
        x -= m.hit_w as i32;
        let alpha = control_alpha(c, facts.focused, pointer);
        controls.push(ControlSlot {
            control: c,
            rect: Rect {
                x,
                y,
                width: m.hit_w,
                height: m.hit_h,
            },
            alpha,
            hit: alpha > 0.0,
        });
        x -= m.gap as i32;
    }
    let controls_left = x + m.gap as i32;
    let icon = Rect {
        x: bar.x + m.pad as i32,
        y: bar.y + (m.bar_h.saturating_sub(m.icon) / 2) as i32,
        width: m.icon,
        height: m.icon,
    };
    let text_x = icon.x + (m.icon + m.icon_gap) as i32;
    let text_w = (controls_left - m.icon_gap as i32 - text_x).max(0) as u32;
    let text = Rect {
        x: text_x,
        y: bar.y,
        width: text_w,
        height: m.bar_h,
    };
    let strip = match &facts.tabs {
        Some(g) => {
            let mut g = g.clone();
            // tabs show their own titles; a member with none still has a tab
            g.members.retain(|_| true);
            layout_strip(
                &g,
                Rect {
                    x: text_x,
                    y: bar.y,
                    width: text_w,
                    height: m.bar_h,
                },
                text_w,
            )
        }
        None => vec![],
    };
    Row {
        identity,
        controls,
        strip,
        icon,
        text,
    }
}

/// A cell of the tile picker: the zone, the cell the person aims at, and the zone drawn small inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickerCell {
    pub zone: TileZone,
    pub cell: Rect,
    pub mini: Rect,
}

/// The tile picker: a box under the Tile control with every zone as a small picture of the screen with that zone filled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    pub rect: Rect,
    /// The line under the cells where the zone under the pointer is named.
    pub label: Rect,
    pub cells: Vec<PickerCell>,
}

pub const PICKER_CELL_W: u32 = 64;
pub const PICKER_CELL_H: u32 = 40;
pub const PICKER_GAP: u32 = 6;
pub const PICKER_COLS: u32 = 4;
pub const PICKER_PAD: u32 = 8;
/// The height of the line that names the zone under the pointer.
pub const PICKER_LABEL_H: u32 = 22;

/// Lays the picker out hanging from `anchor` (the Tile control), kept inside `screen`.
pub fn picker(anchor: Rect, screen: Rect) -> Picker {
    let n = TileZone::ALL.len() as u32;
    let cols = PICKER_COLS;
    let rows = n.div_ceil(cols);
    let w = cols * PICKER_CELL_W + (cols - 1) * PICKER_GAP + 2 * PICKER_PAD;
    let h = rows * PICKER_CELL_H + (rows - 1) * PICKER_GAP + 2 * PICKER_PAD + PICKER_LABEL_H;
    let mut x = anchor.x + anchor.width as i32 - w as i32;
    let mut y = anchor.y + anchor.height as i32 + 4;
    x = x.clamp(
        screen.x,
        (screen.x + screen.width as i32 - w as i32).max(screen.x),
    );
    y = y.clamp(
        screen.y,
        (screen.y + screen.height as i32 - h as i32).max(screen.y),
    );
    let rect = Rect {
        x,
        y,
        width: w,
        height: h,
    };
    let label = Rect {
        x: x + PICKER_PAD as i32,
        y: y + (h - PICKER_LABEL_H - PICKER_PAD / 2) as i32,
        width: w - 2 * PICKER_PAD,
        height: PICKER_LABEL_H,
    };
    // the picture of the screen each cell shows the zone in
    let pic = Rect {
        x: 0,
        y: 0,
        width: PICKER_CELL_W - 8,
        height: PICKER_CELL_H - 8,
    };
    let cells = TileZone::ALL
        .iter()
        .enumerate()
        .map(|(i, &zone)| {
            let (c, r) = (i as u32 % cols, i as u32 / cols);
            let cell = Rect {
                x: x + (PICKER_PAD + c * (PICKER_CELL_W + PICKER_GAP)) as i32,
                y: y + (PICKER_PAD + r * (PICKER_CELL_H + PICKER_GAP)) as i32,
                width: PICKER_CELL_W,
                height: PICKER_CELL_H,
            };
            let z = tile_rect(zone, pic);
            let mini = Rect {
                x: cell.x + 4 + z.x,
                y: cell.y + 4 + z.y,
                width: z.width,
                height: z.height,
            };
            PickerCell { zone, cell, mini }
        })
        .collect();
    Picker { rect, label, cells }
}

impl Picker {
    /// The zone under a point, if it is on a cell.
    pub fn hit(&self, x: i32, y: i32) -> Option<TileZone> {
        self.cells
            .iter()
            .find(|c| {
                x >= c.cell.x
                    && y >= c.cell.y
                    && x < c.cell.x + c.cell.width as i32
                    && y < c.cell.y + c.cell.height as i32
            })
            .map(|c| c.zone)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.rect.x
            && y >= self.rect.y
            && x < self.rect.x + self.rect.width as i32
            && y < self.rect.y + self.rect.height as i32
    }
}
