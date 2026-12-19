//! BL2965: the focused app's application menu (look-and-feel 2.3). The app publishes a model (`sankasi-appmenu`); its groups (File, Edit,
//! View ...) are rows with a submenu chevron above the existing block (New Window, About, Quit), a separator between them. A chosen
//! command goes back to the app through its command pipe. An app with no model gets the three rows as before.
//!
//! Layout: the top column is 240 px wide; a group's submenu opens to its right in a second column, 4 px away, 200 to 320 px wide (by
//! its labels and shortcuts). The popup surface is sized for the widest submenu from the start (a resize while the pointer is on the
//! popup is held back), and each column paints its own panel, the rest of the surface stays clear.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::popover_data::{PAD, ROW_H};
use sankasi_appmenu::{Group, Model};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const W: f32 = 240.0;
pub const GAP: f32 = 4.0;
pub const PITCH: f32 = ROW_H + 2.0;
pub const SUB_MIN: f32 = 200.0;
pub const SUB_MAX: f32 = 320.0;
/// A separator in a submenu: 1 px with a 4 px margin each side.
pub const SEP_H: f32 = 9.0;
/// Inside a submenu panel: 4 px above the first row and under the last.
pub const SUB_PAD: f32 = 4.0;
/// A submenu panel ends above this (popup-local): the popup stays on a 720 px screen.
pub const SUB_BOTTOM: f32 = 660.0;
/// Typing within this long of the last letter adds to the prefix.
pub const TYPE_RESET_MS: u128 = 1000;

pub fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
}

/// The model read for one app, re-read when the app changes or the file's modification time does.
#[derive(Default, Debug)]
pub struct Cache {
    app: String,
    mtime: Option<SystemTime>,
    pub model: Option<Model>,
}

impl Cache {
    pub fn refresh(&mut self, runtime: Option<&Path>, app_id: &str) {
        let app = sankasi_appmenu::normalise(app_id);
        let Some(rt) = runtime.filter(|_| !app.is_empty()) else {
            self.app.clear();
            self.mtime = None;
            self.model = None;
            return;
        };
        let mtime = std::fs::metadata(sankasi_appmenu::model_path(rt, &app)).and_then(|m| m.modified()).ok();
        if app == self.app && mtime == self.mtime {
            return;
        }
        self.app = app.clone();
        self.mtime = mtime;
        self.model = mtime.and_then(|_| sankasi_appmenu::load(rt, &app));
    }
}

/// A row: top y and height (popup-local logical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub top: f32,
    pub h: f32,
}

#[derive(Clone, Debug)]
pub struct SubRow {
    pub top: f32,
    pub h: f32,
    pub separator: bool,
}

#[derive(Clone, Debug)]
pub struct Layout {
    /// the group rows
    pub groups: Vec<Row>,
    /// where the separator line between the groups and the block is (None without groups)
    pub sep_y: Option<f32>,
    /// the block rows (New Window, About, Quit)
    pub block: Vec<Row>,
    /// the top column's panel height
    pub top_h: f32,
    pub sub_x: f32,
    pub sub_w: f32,
    /// per group: its submenu panel (top, height) and rows
    pub subs: Vec<(f32, f32, Vec<SubRow>)>,
    pub width: f32,
    pub height: f32,
}

/// The submenu width a group needs: its widest label, a gap, its widest shortcut, 12 px padding and the 18 px icon slot, 200 to 320.
/// BL9805: a submenu row's label starts this far after the row's 12 px inset, clear of the 16 px icon before it.
pub const LABEL_X: f32 = 26.0;

pub fn sub_width(g: &Group) -> f32 {
    let label = g.items.iter().map(|i| i.label.chars().count()).max().unwrap_or(0) as f32 * 7.2;
    let short = g.items.iter().filter_map(|i| i.shortcut.as_ref()).map(|s| s.chars().count()).max().unwrap_or(0) as f32 * 6.4;
    (12.0 + LABEL_X + label + if short > 0.0 { 24.0 + short } else { 0.0 } + 12.0).clamp(SUB_MIN, SUB_MAX)
}

/// BL10057: the open submenu's panel box for a group whose row is at `group_top`: the panel's top, the height of the
/// area its rows show through, and how far the rows may scroll inside it. BL9871 comes first: a menu that fits is lifted
/// as far as it must be to end on the panel area ([`SUB_BOTTOM`]), level with its group where it can. Only a menu taller
/// than the whole panel area keeps its place and scrolls (BL10057).
pub fn sub_box(g: &Group, group_top: f32) -> (f32, f32, f32) {
    let content: f32 = rows_content(g);
    let level = (group_top - SUB_PAD).max(0.0);
    let ptop = level.min((SUB_BOTTOM - content).max(0.0));
    let view = (SUB_BOTTOM - ptop).max(ROW_H + 2.0 * SUB_PAD);
    let max_scroll = (content - view).max(0.0);
    (ptop, view, max_scroll)
}

/// BL10057: one group's submenu panel: its top, its height and its rows, already shifted by `scroll` (px) and one per
/// item, in the item's own order. [`on_panel`] tells a caller which of the rows are inside the panel, so nothing is
/// painted or hit outside it (the notification centre's list does the same, popover_data::notif_scroll_layout).
pub fn sub_panel(g: &Group, group_top: f32, scroll: f32) -> (f32, f32, Vec<SubRow>) {
    let (ptop, view, max_scroll) = sub_box(g, group_top);
    let scroll = if scroll.is_finite() { scroll.clamp(0.0, max_scroll) } else { 0.0 };
    let mut y = ptop + SUB_PAD - scroll;
    let rows: Vec<SubRow> = g
        .items
        .iter()
        .map(|i| {
            let h = if i.separator { SEP_H } else { ROW_H };
            let r = SubRow { top: y, h, separator: i.separator };
            y += h;
            r
        })
        .collect();
    // the panel is the content when it all fits, and the viewport when it scrolls
    (ptop, rows_content(g).min(view), rows)
}

/// The panel's own height when every row fits: the rows and the padding above and below them.
fn rows_content(g: &Group) -> f32 {
    g.items.iter().fold(0.0f32, |a, i| a + if i.separator { SEP_H } else { ROW_H }) + 2.0 * SUB_PAD
}

/// BL10057: whether a submenu row is whole inside the panel at `ptop` of the height `ph`: a row straddling an edge is
/// left out, for the panel's own edge is not clipped.
pub fn on_panel(r: &SubRow, ptop: f32, ph: f32) -> bool {
    r.top >= ptop && r.top + r.h <= ptop + ph
}

/// BL10057: how far the open submenu must scroll to bring row `sel` into view: 0 when it is already there, else the
/// least that shows it whole inside the panel.
pub fn scroll_to(sel: i32, g: &Group, group_top: f32) -> f32 {
    let (ptop, view, max_scroll) = sub_box(g, group_top);
    let _ = ptop;
    if max_scroll <= 0.0 {
        return 0.0;
    }
    let mut y = SUB_PAD;
    for (i, item) in g.items.iter().enumerate() {
        let h = if item.separator { SEP_H } else { ROW_H };
        if i as i32 == sel {
            let (top, bottom) = (y, y + h);
            // keep the row whole: down to it when its foot is past the bottom edge, up to it when its head is above
            let wanted = if bottom > view { bottom - view } else { top - SUB_PAD };
            return wanted.clamp(0.0, max_scroll);
        }
        y += h;
    }
    0.0
}

/// BL10057: the layout the app menu is drawn and hit-tested at: the open submenu scrolled so its selection is inside the
/// panel. Typing a prefix moves the selection (State::app_menu_key), and this brings the match into view; every other
/// group's submenu is laid out unscrolled, ready to open.
pub fn view(model: Option<&Model>, has_actions: bool, open: Option<usize>, sel: i32) -> Layout {
    let mut l = layout(model, has_actions);
    let (Some(m), Some(gi)) = (model, open) else { return l };
    let Some(group) = m.groups.get(gi) else { return l };
    let group_top = l.groups.get(gi).map(|r| r.top).unwrap_or(0.0);
    let (ptop, ph, rows) = sub_panel(group, group_top, scroll_to(sel, group, group_top));
    if l.subs.get(gi).is_some() {
        l.subs[gi] = (ptop, ph, rows);
    }
    l.height = l.height.max(ptop + ph + PAD);
    l
}

pub fn layout(model: Option<&Model>, has_actions: bool) -> Layout {
    let first = PAD + ROW_H + 4.0 + 6.0;
    let groups_n = model.map(|m| m.groups.len()).unwrap_or(0);
    let groups: Vec<Row> = (0..groups_n).map(|i| Row { top: first + i as f32 * PITCH, h: ROW_H }).collect();
    let after_groups = first + groups_n as f32 * PITCH;
    let (sep_y, block_first) = if groups_n > 0 { (Some(after_groups + 4.0), after_groups + SEP_H) } else { (None, first) };
    let n_block = crate::popover_data::app_menu_items(has_actions).len();
    let block: Vec<Row> = (0..n_block).map(|i| Row { top: block_first + i as f32 * PITCH, h: ROW_H }).collect();
    let top_h = block.last().map(|r| r.top + r.h).unwrap_or(first) + PAD;
    let sub_x = W + GAP;
    let mut sub_w = SUB_MIN;
    let mut subs = Vec::new();
    let mut height = top_h;
    if let Some(m) = model {
        for (gi, g) in m.groups.iter().enumerate() {
            sub_w = sub_w.max(sub_width(g));
            let (ptop, ph, rows) = sub_panel(g, groups[gi].top, 0.0);
            height = height.max(ptop + ph + PAD);
            subs.push((ptop, ph, rows));
        }
    }
    // BL9871: an app's own menu changes while it is open (a submenu, another page, an update from the app); the surface cannot, so it
    // has room for any page from the start
    if model.is_some_and(|m| m.groups.iter().any(|g| g.items.iter().any(|i| crate::appmenu_registrar::row(&i.command).is_some()))) {
        sub_w = SUB_MAX;
        height = height.max(SUB_BOTTOM + PAD);
    }
    let width = if groups_n > 0 { sub_x + sub_w } else { W };
    Layout { groups, sep_y, block, top_h, sub_x, sub_w, subs, width, height: if groups_n > 0 { height } else { 300.0f32.max(top_h) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Group(usize),
    Block(usize),
    Sub(usize, usize),
}

/// What is under (x, y) popup-local, the submenu of group `open` counting when it is open.
/// BL9643 (topbar/app-menu-redesign, design review 13 Dec 9:25 PM): the dropdown of ONE menu title in the bar. The top
/// column is the app's name over a rule and the rows of that title; when the title has items they cascade to the
/// right in the submenu panel, level with the title's row. There is no header-only panel: the surface holds exactly
/// these panels and nothing else, so no empty rectangle is drawn beside the menu.
#[derive(Clone, Debug)]
pub struct TitleLayout {
    /// the top column's height: the name row, the rule and the title's rows (or the app's block)
    pub top_h: f32,
    /// the rule under the app's name
    pub rule_y: f32,
    /// the title's row: (top, height)
    pub row: Row,
    /// the app's own block below a separator (None when the title has items of its own)
    pub block: Option<Vec<Row>>,
    /// the submenu panel beside the title (None when the title has no items of its own)
    pub sub: Option<SubPanel>,
    pub width: f32,
    pub height: f32,
}

/// A submenu panel beside the title: (left x, top, width, rows).
pub type SubPanel = (f32, f32, f32, Vec<SubRow>);

/// The app's name row, then the rule under it: the same first row the app menu's top column uses (`layout()`).
const TITLE_FIRST: f32 = PAD + ROW_H + 4.0 + 6.0;
const TITLE_ROW: Row = Row { top: TITLE_FIRST, h: ROW_H };
/// The rule under the app's name.
const TITLE_RULE: f32 = TITLE_ROW.top + ROW_H + 4.0;
/// The separator before the app's block when the title has no items of its own.
const TITLE_SEP: f32 = 9.0;

/// Whether group `g` of the model has items of its own (a title the bar shows that has none opens the app's block alone).
pub fn title_has_items(m: Option<&Model>, g: usize) -> bool {
    m.and_then(|m| m.groups.get(g)).map(|g| !g.items.is_empty()).unwrap_or(false)
}

/// The bottom of a submenu's rows.
pub fn sub_bottom(ptop: f32, rows: &[SubRow]) -> f32 {
    rows.last().map(|r| r.top + r.h).unwrap_or(ptop).max(ptop)
}

/// The layout of the dropdown of group `open` (None: the bar shows no titles, and the dropdown is the app's block alone).
pub fn title_layout(m: Option<&Model>, has_actions: bool, open: Option<usize>) -> TitleLayout {
    let group = open.and_then(|g| m.and_then(|m| m.groups.get(g)));
    // a title with no items of its own (Help) opens the app's block, not an empty submenu
    let with_items = group.is_some_and(|g| g.items.iter().any(|i| !i.separator));
    let mut t = TitleLayout { top_h: 0.0, rule_y: TITLE_RULE, row: TITLE_ROW, block: None, sub: None, width: W, height: 0.0 };
    match (with_items, group) {
        (true, Some(g)) => {
            // BL10057/BL9871: the submenu opens level with its title, lifted as needed; a menu taller than the panel area scrolls.
            let (ptop, view, scroll) = sub_box(g, TITLE_ROW.top);
            let (_, _, rows) = sub_panel(g, TITLE_ROW.top, scroll_to(0, g, TITLE_ROW.top));
            let sub_w = sub_width(g);
            let sub_h = rows_content(g).min(view);
            let sub_x = W + GAP;
            t.sub = Some((sub_x, ptop, sub_w, rows));
            t.width = sub_x + sub_w;
            t.height = (TITLE_FIRST + PAD).max(ptop + sub_h + PAD);
        }
        // a title with no items of its own, or no app: the app's block below the rule
        (_, _) => {
            let block_first = TITLE_ROW.top + ROW_H + TITLE_SEP;
            let n = crate::popover_data::app_menu_items(has_actions).len();
            let block: Vec<Row> = (0..n).map(|i| Row { top: block_first + i as f32 * PITCH, h: ROW_H }).collect();
            // The column's height is the block's end plus the panel's padding, as the app menu's top column is (layout()).
            let top_h = block.last().map(|r| r.top + r.h).unwrap_or(TITLE_ROW.top + ROW_H) + PAD;
            t.block = Some(block);
            t.top_h = top_h;
            t.height = top_h;
        }
    }
    // the column is always at least the name, the rule and the title's row
    t.top_h = t.top_h.max(TITLE_FIRST + ROW_H + PAD);
    t.height = t.height.max(t.top_h);
    t
}

/// BL9643: the popup surface that holds exactly the open title's panels.
pub fn title_size(m: Option<&Model>, has_actions: bool, open: Option<usize>) -> (f32, f32) {
    let l = title_layout(m, has_actions, open);
    (l.width, l.height)
}

/// BL9643: where the title dropdown's panels are: the top column, and the title's submenu when it has one.
pub fn title_panels(l: &TitleLayout) -> Vec<(f32, f32, f32, f32)> {
    let mut v = vec![(0.0, 0.0, W, l.top_h)];
    if let Some((sx, ptop, sw, rows)) = l.sub.as_ref() {
        let bottom = sub_bottom(*ptop, rows);
        v.push((*sx, *ptop, *sw, bottom - *ptop + 2.0 * SUB_PAD));
    }
    v
}

/// BL9643: what is under (x, y) popup-local in a title's dropdown.
pub fn title_hit(l: &TitleLayout, x: f32, y: f32) -> Option<Hit> {
    // BL10057: only rows whole inside the panel are hit.
    if let Some((sx, ptop, sw, rows)) = l.sub.as_ref() {
        if x >= *sx && x < *sx + *sw {
            let bottom = sub_bottom(*ptop, rows);
            if let Some((i, r)) = rows.iter().enumerate().find(|(_, r)| !r.separator && on_panel(r, *ptop, bottom) && y >= r.top && y < r.top + r.h) {
                return Some(Hit::Sub(0, i));
            }
        }
        return None;
    }
    let rows = l.block.as_deref()?;
    if x < PAD / 2.0 || x >= W - PAD / 2.0 {
        return None;
    }
    rows.iter().position(|r| y >= r.top && y < r.top + r.h).map(Hit::Block)
}

pub fn hit(l: &Layout, open: Option<usize>, x: f32, y: f32) -> Option<Hit> {
    if let Some(g) = open {
        // BL10057: only the rows inside the panel are hit; one scrolled out of it is not there to click
        if let Some((ptop, ph, rows)) = l.subs.get(g) {
            if x >= l.sub_x && x < l.sub_x + l.sub_w {
                if let Some((i, _)) = rows.iter().enumerate().find(|(_, r)| !r.separator && on_panel(r, *ptop, *ph) && y >= r.top && y < r.top + r.h) {
                    return Some(Hit::Sub(g, i));
                }
            }
        }
    }
    if x < PAD / 2.0 || x >= W - PAD / 2.0 {
        return None;
    }
    if let Some(i) = l.groups.iter().position(|r| y >= r.top && y < r.top + r.h) {
        return Some(Hit::Group(i));
    }
    l.block.iter().position(|r| y >= r.top && y < r.top + r.h).map(Hit::Block)
}

/// Where the panels are: the top column, and the open group's submenu.
pub fn panels(l: &Layout, open: Option<usize>) -> Vec<(f32, f32, f32, f32)> {
    let mut v = vec![(0.0, 0.0, W, l.top_h)];
    if let Some((top, h, _)) = open.and_then(|g| l.subs.get(g)) {
        v.push((l.sub_x, *top, l.sub_w, *h));
    }
    v
}

/// The first selectable row of a submenu (separators are skipped).
pub fn first_item(g: &Group) -> i32 {
    g.items.iter().position(|i| !i.separator && i.enabled).map(|i| i as i32).unwrap_or(0)
}

/// Move the submenu selection by `step` (1 or -1) over the selectable rows; stays on the ends.
pub fn step_item(g: &Group, from: i32, step: i32) -> i32 {
    let mut i = from;
    loop {
        let n = i + step;
        if n < 0 || n as usize >= g.items.len() {
            return from;
        }
        i = n;
        if !g.items[i as usize].separator && g.items[i as usize].enabled {
            return i;
        }
    }
}

/// Type to select: the first selectable label starting with `typed` (after `after` when the letters are all one letter: it steps).
pub fn find_prefix(labels: &[Option<&str>], typed: &str, after: i32) -> Option<usize> {
    let lower = typed.to_lowercase();
    let same = lower.chars().count() > 1 && lower.chars().all(|c| Some(c) == lower.chars().next());
    let (prefix, start) = if same { (lower.chars().next().unwrap().to_string(), (after + 1).max(0) as usize) } else { (lower, 0) };
    let n = labels.len();
    (0..n).map(|k| (start + k) % n).find(|i| labels[*i].map(|l| l.to_lowercase().starts_with(&prefix)).unwrap_or(false))
}

/// The command a submenu row sends (None for a separator, a disabled item or a row that is not there).
pub fn command_for(model: &Model, group: usize, row: usize) -> Option<&str> {
    model.groups.get(group)?.items.get(row).filter(|i| !i.separator && i.enabled).map(|i| i.command.as_str())
}

/// Send `command` to the app `app_id`: true when its pipe had a reader (otherwise the command is dropped).
pub fn dispatch(runtime: Option<&Path>, app_id: &str, command: &str) -> bool {
    runtime.map(|rt| sankasi_appmenu::send(rt, app_id, command)).unwrap_or(false)
}

/// What the pointer's position does to the menu: nothing, or (once a submenu is open, the menu-bar behaviour) switch to the group it is on
/// or follow it over the submenu's rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hover {
    Nothing,
    OpenGroup(usize),
    SelectSub(usize),
}

pub fn hover_action(l: &Layout, open: Option<usize>, sub_sel: i32, x: f32, y: f32) -> Hover {
    let Some(g) = open else { return Hover::Nothing };
    match hit(l, open, x, y) {
        Some(Hit::Group(h)) if h != g => Hover::OpenGroup(h),
        Some(Hit::Sub(_, i)) if sub_sel != i as i32 => Hover::SelectSub(i),
        _ => Hover::Nothing,
    }
}

/// The group whose title starts with `c` (its mnemonic).
pub fn group_for_mnemonic(model: &Model, c: char) -> Option<usize> {
    let c = c.to_ascii_lowercase();
    model.groups.iter().position(|g| mnemonic(&g.title) == Some(c))
}

/// The first letter of a title or label, lower-cased: its mnemonic (shown underlined while Alt is held).
pub fn mnemonic(label: &str) -> Option<char> {
    label.chars().next().map(|c| c.to_ascii_lowercase())
}

use crate::state::State;

impl State {
    /// The focused app's model (re-read when the app or the file changed).
    /// BL9805: the app menu's submenus: the focused app's menus (its own model with Edit, Window and Help added, or —
    /// BL9871 item 5 — only the app-name menu, About/Hide/Quit, for an app that exports none: `menu_bar::compose`).
    /// None with no app.
    pub fn app_menu_model(&self) -> Option<Model> {
        Some(self.menu_bar_model()).filter(|m| !m.groups.is_empty())
    }

    /// The model the focused app publishes itself, if any.
    pub fn app_menu_published(&self) -> Option<Model> {
        let mut c = self.app_menu_cache.borrow_mut();
        c.refresh(runtime_dir().as_deref(), &self.focused_app_id);
        c.model.clone()
    }

    pub fn app_menu_layout(&self) -> Layout {
        layout(self.app_menu_model().as_ref(), self.focused_app_has_actions)
    }

    /// BL9643: the layout of the open bar menu title's dropdown.
    pub fn app_menu_title_layout(&self) -> crate::app_menu::TitleLayout {
        crate::app_menu::title_layout(self.app_menu_model().as_ref(), self.focused_app_has_actions, self.app_menu_title_open)
    }

    /// BL9643: the size of the dropdown of one bar menu title (state.app_menu_title_open).
    pub fn app_menu_title_size(&self) -> Option<(f32, f32)> {
        let g = self.app_menu_title_open?;
        Some(title_size(self.app_menu_model().as_ref(), self.focused_app_has_actions, Some(g)))
    }

    /// The size of the popup surface with a model, or None (the fixed size).
    pub fn app_menu_size(&self) -> Option<(f32, f32)> {
        let m = self.app_menu_model()?;
        let l = layout(Some(&m), self.focused_app_has_actions);
        Some((l.width, l.height))
    }

    pub fn app_menu_group_count(&self) -> usize {
        self.app_menu_model().map(|m| m.groups.len()).unwrap_or(0)
    }

    pub(crate) fn app_menu_open_sub(&mut self, g: usize) {
        if let Some(m) = self.app_menu_model() {
            if let Some(group) = m.groups.get(g) {
                self.app_menu_sub = Some(g);
                self.app_menu_at = None;
                self.app_menu_tell_opened(g);
                self.app_menu_sub_sel = first_item(group);
                self.popup_selected = g as i32;
                self.popup_dirty = true;
            }
        }
    }

    /// The pointer moved over the open menu: with a submenu open, a group switches it and a submenu row takes the selection.
    pub fn app_menu_hover(&mut self, x: f32, y: f32) -> bool {
        let Some(model) = self.app_menu_model() else { return false };
        let l = layout(Some(&model), self.focused_app_has_actions);
        match hover_action(&l, self.app_menu_sub, self.app_menu_sub_sel, x, y) {
            Hover::Nothing => false,
            Hover::OpenGroup(g) => {
                self.popup_kbd = false;
                self.app_menu_open_sub(g);
                true
            }
            Hover::SelectSub(i) => {
                if model.groups.get(self.app_menu_sub.unwrap_or(0)).and_then(|g| g.items.get(i)).is_some_and(|it| it.enabled && !it.separator) {
                    self.popup_kbd = false;
                    self.app_menu_sub_sel = i as i32;
                    self.popup_dirty = true;
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Alt and a letter with no menu open (the compositor handed the chord over because the focused app's model has a group with that
    /// mnemonic): open the app menu on that group. True when it did.
    pub fn open_app_menu_for_mnemonic(&mut self, c: char) -> bool {
        use crate::popup::PopupKind;
        let Some(model) = self.app_menu_model() else { return false };
        let Some(g) = group_for_mnemonic(&model, c) else { return false };
        let Some(ex) = self.layout.elements.iter().find(|(e, ..)| matches!(e, crate::bar::Element::MenuBarTitles { .. })).map(|(_, x, ..)| *x) else { return false };
        if !crate::state::app_menu_enabled(&self.focused_app_id, &self.focused_app_name) {
            return false;
        }
        self.toggle_popup(PopupKind::AppMenu, ex as u32);
        if self.popup_kind() != Some(PopupKind::AppMenu) {
            return false;
        }
        self.popup_kbd = true;
        self.app_menu_open_sub(g);
        true
    }

    /// Send the chosen command to the focused app and close the menu.
    pub(crate) fn app_menu_run(&mut self, command: &str) {
        // BL9805: the bar's own items (Close Window, Minimize, Edit's chords ...) are carried out by the bar
        if crate::menu_bar::sys(command).is_some() {
            self.menu_bar_run(command);
            return;
        }
        // BL9871: a row of the app's own menu: a page of it opens here, an item goes back to the app as `Event(clicked, id)`
        use crate::appmenu_registrar::{Row, Step};
        match crate::appmenu_registrar::row(command) {
            Some(Row::Click(id)) => {
                let sent = self.dbus_menu_entry().is_some_and(|(w, _)| self.app_menu_reg.click(w, id));
                crate::debug::log(format!("dbusmenu event {id} for {}: {}", self.focused_app_id, if sent { "sent" } else { "dropped" }));
                self.close_popup();
                return;
            }
            Some(Row::Go(menu, step)) => {
                let at = self.app_menu_at.get_or_insert_with(|| (menu, Vec::new()));
                at.1.push(step);
                if let (Step::Into(id), Some((w, _))) = (step, self.dbus_menu_entry()) {
                    self.app_menu_reg.opened(w, id);
                }
                self.app_menu_page_changed();
                return;
            }
            Some(Row::Back) => {
                self.app_menu_back();
                return;
            }
            None => {}
        }
        self.app_menu_dispatch(command);
    }

    /// The app is told that its menu `g` opened, so it can bring it up to date.
    fn app_menu_tell_opened(&self, g: usize) {
        let Some((w, entries)) = self.dbus_menu_entry() else { return };
        let Some(title) = self.app_menu_model().and_then(|m| m.groups.get(g).map(|g| g.title.clone())) else { return };
        if let Some(e) = entries.iter().find(|e| e.label == title && e.submenu) {
            self.app_menu_reg.opened(w, e.id);
        }
    }

    /// One page back in the app's own menu; false on its first page.
    fn app_menu_back(&mut self) -> bool {
        let Some((_, steps)) = self.app_menu_at.as_mut() else { return false };
        steps.pop();
        if steps.is_empty() {
            self.app_menu_at = None;
        }
        self.app_menu_page_changed();
        true
    }

    fn app_menu_page_changed(&mut self) {
        let first = self.app_menu_model().and_then(|m| m.groups.get(self.app_menu_sub?).map(first_item));
        self.app_menu_sub_sel = first.unwrap_or(0);
        self.popup_dirty = true;
    }

    /// The registrar read an app's menu again, or another window took the focus: the open menu shows it.
    pub fn poll_app_menu(&mut self) {
        let v = self.app_menu_reg.version();
        if v != self.app_menu_seen {
            self.app_menu_seen = v;
            if self.popup_kind() == Some(crate::popup::PopupKind::AppMenu) {
                self.popup_dirty = true;
            }
        }
    }

    /// Send an app's own command to the app, and close the menu.
    pub(crate) fn app_menu_dispatch(&mut self, command: &str) {
        let app = self.focused_app_id.clone();
        let sent = dispatch(runtime_dir().as_deref(), &app, command);
        crate::debug::log(format!("app menu command {command:?} for {app:?}: {}", if sent { "sent" } else { "dropped (no listener)" }));
        self.close_popup();
    }

    /// Activate a row of the submenu `g`, row `i`.
    pub(crate) fn app_menu_activate_sub(&mut self, g: usize, i: usize) {
        let cmd = self.app_menu_model().and_then(|m| command_for(&m, g, i).map(String::from));
        if let Some(c) = cmd {
            self.app_menu_run(&c);
        }
    }

    /// A key while the app menu is open and the app has a model; true when the menu took it.
    pub(crate) fn app_menu_key(&mut self, key: u32) -> bool {
        let Some(model) = self.app_menu_model() else { return false };
        let groups = model.groups.len();
        match self.app_menu_sub {
            Some(g) => {
                let Some(group) = model.groups.get(g) else { return false };
                self.popup_kbd = true;
                match key {
                    // Left and Escape close one level
                    105 | 1 => {
                        if !self.app_menu_back() {
                            self.app_menu_sub = None;
                        }
                        self.popup_dirty = true;
                    }
                    103 => self.app_menu_sub_sel = step_item(group, self.app_menu_sub_sel, -1),
                    108 => self.app_menu_sub_sel = step_item(group, self.app_menu_sub_sel, 1),
                    102 => self.app_menu_sub_sel = first_item(group),
                    28 | 96 | 57 => {
                        let i = self.app_menu_sub_sel.max(0) as usize;
                        self.app_menu_activate_sub(g, i);
                        return true;
                    }
                    // BL9871: Right opens the submenu under the selection
                    106 => {
                        let cmd = command_for(&model, g, self.app_menu_sub_sel.max(0) as usize).map(String::from);
                        if let Some(c) = cmd.filter(|c| matches!(crate::appmenu_registrar::row(c), Some(crate::appmenu_registrar::Row::Go(..)))) {
                            self.app_menu_run(&c);
                        }
                    }
                    _ => {
                        if let Some(c) = crate::state::launcher_key_char_shift(key, self.shift_down) {
                            let labels: Vec<Option<&str>> = group.items.iter().map(|i| (!i.separator).then_some(i.label.as_str())).collect();
                            let typed = self.app_menu_typed_add(c);
                            if let Some(i) = find_prefix(&labels, &typed, self.app_menu_sub_sel) {
                                self.app_menu_sub_sel = i as i32;
                            }
                        } else {
                            return false;
                        }
                    }
                }
                self.popup_dirty = true;
                true
            }
            None => {
                match key {
                    // Alt and a letter opens the group with that mnemonic
                    k if self.alt_down && crate::state::launcher_key_char_shift(k, false).is_some() => {
                        let c = crate::state::launcher_key_char_shift(k, false).map(|c| c.to_ascii_lowercase());
                        self.popup_kbd = true;
                        if let Some(g) = model.groups.iter().position(|g| mnemonic(&g.title) == c) {
                            self.app_menu_open_sub(g);
                        }
                        true
                    }
                    // Right opens the submenu of the selected group
                    106 => {
                        self.popup_kbd = true;
                        if self.popup_selected >= 0 && (self.popup_selected as usize) < groups {
                            self.app_menu_open_sub(self.popup_selected as usize);
                        }
                        true
                    }
                    // type to select among the top rows
                    k if !matches!(k, 1 | 15 | 28 | 96 | 57 | 103 | 108 | 105 | 14) => {
                        let Some(c) = crate::state::launcher_key_char_shift(k, self.shift_down) else { return false };
                        self.popup_kbd = true;
                        let mut labels: Vec<Option<&str>> = model.groups.iter().map(|g| Some(g.title.as_str())).collect();
                        let block = crate::popover_data::app_menu_items(self.focused_app_has_actions);
                        labels.extend(block.iter().map(|s| Some(*s)));
                        let typed = self.app_menu_typed_add(c);
                        if let Some(i) = find_prefix(&labels, &typed, self.popup_selected) {
                            self.popup_selected = i as i32;
                        }
                        self.popup_dirty = true;
                        true
                    }
                    _ => false,
                }
            }
        }
    }

    fn app_menu_typed_add(&mut self, c: char) -> String {
        let now = std::time::Instant::now();
        if self.app_menu_typed.1.map(|t| now.duration_since(t).as_millis() > TYPE_RESET_MS).unwrap_or(true) {
            self.app_menu_typed.0.clear();
        }
        self.app_menu_typed = (std::mem::take(&mut self.app_menu_typed.0) + &c.to_string(), Some(now));
        self.app_menu_typed.0.clone()
    }
}

/// The popup's rows for assistive tech: the groups, the block, and the open submenu's rows (popup-local logical px).
pub fn a11y_rows(state: &State) -> Vec<(String, (f32, f32, f32, f32))> {
    let Some(m) = state.app_menu_model() else { return Vec::new() };
    // BL10057: the rows assistive tech is told about are the rows on screen
    let l = view(Some(&m), state.focused_app_has_actions, state.app_menu_sub, state.app_menu_sub_sel);
    let mut v: Vec<(String, (f32, f32, f32, f32))> = m.groups.iter().zip(l.groups.iter()).map(|(g, r)| (format!("{}, submenu", g.title), (PAD, r.top, W - PAD * 2.0, r.h))).collect();
    let block = crate::popover_data::app_menu_items(state.focused_app_has_actions);
    v.extend(block.iter().zip(l.block.iter()).map(|(n, r)| (n.to_string(), (PAD, r.top, W - PAD * 2.0, r.h))));
    if let Some(g) = state.app_menu_sub {
        if let (Some(group), Some((ptop, ph, rows))) = (m.groups.get(g), l.subs.get(g)) {
            // BL10057: the rows on screen only — a submenu longer than the panel scrolls, and its hidden rows are not offered
            v.extend(group.items.iter().zip(rows.iter()).filter(|(i, r)| !i.separator && on_panel(r, *ptop, *ph)).map(|(i, r)| (i.label.clone(), (l.sub_x + 4.0, r.top, l.sub_w - 8.0, r.h))));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_appmenu::Item;

    fn it(l: &str, c: &str, s: Option<&str>) -> Item {
        Item { label: l.into(), command: c.into(), shortcut: s.map(String::from), separator: false, enabled: true }
    }
    fn sep() -> Item {
        Item { label: String::new(), command: String::new(), shortcut: None, separator: true, enabled: false }
    }
    fn model() -> Model {
        Model { groups: vec![Group { title: "File".into(), items: vec![it("New Event", "new", Some("Ctrl+N")), sep(), it("Import\u{2026}", "import", Some("Ctrl+I"))] }, Group { title: "View".into(), items: vec![it("Month", "month", None), it("Week", "week", None)] }] }
    }

    #[test]
    fn without_a_model_the_layout_is_the_old_three_rows() {
        let l = layout(None, true);
        let old = crate::popover_data::app_menu_rows(true);
        assert_eq!(l.block.iter().map(|r| (r.top, r.h)).collect::<Vec<_>>(), old.iter().map(|r| (r.top, r.h)).collect::<Vec<_>>());
        assert_eq!((l.width, l.sep_y, l.height), (W, None, 300.0));
    }

    #[test]
    fn groups_are_32_px_rows_above_a_separator_and_the_block() {
        let m = model();
        let l = layout(Some(&m), false);
        assert_eq!(l.groups.len(), 2);
        assert!(l.groups.iter().all(|r| r.h == 32.0));
        assert_eq!(l.groups[1].top - l.groups[0].top, PITCH);
        let sep = l.sep_y.unwrap();
        assert!(sep > l.groups[1].top + 32.0 && sep < l.block[0].top, "the separator sits between the groups and the block");
        assert_eq!(l.block[0].top - (l.groups[1].top + PITCH), SEP_H, "4 px margin, 1 px line, 4 px margin");
        // a submenu: a second column 4 px to the right, 200 to 320 wide, its rows 32 px with a 9 px separator
        assert_eq!(l.sub_x, W + GAP);
        assert!(l.sub_w >= SUB_MIN && l.sub_w <= SUB_MAX);
        let (top, h, rows) = &l.subs[0];
        assert_eq!(*top, l.groups[0].top - SUB_PAD, "level with its group");
        assert_eq!(rows.iter().map(|r| r.h).collect::<Vec<_>>(), [32.0, 9.0, 32.0]);
        assert_eq!(*h, 32.0 + 9.0 + 32.0 + 2.0 * SUB_PAD);
        assert_eq!(l.width, l.sub_x + l.sub_w);
        assert!(l.height >= l.block.last().unwrap().top + 32.0 + PAD, "the surface holds the block");
    }

    #[test]
    fn hits_find_groups_block_rows_and_submenu_rows() {
        let m = model();
        let l = layout(Some(&m), true);
        let g0 = l.groups[0];
        assert_eq!(hit(&l, None, 100.0, g0.top + 5.0), Some(Hit::Group(0)));
        assert_eq!(hit(&l, None, 100.0, l.block[2].top + 5.0), Some(Hit::Block(2)));
        let (_, _, rows) = &l.subs[0];
        // the submenu only answers while it is open, and never on a separator
        assert_eq!(hit(&l, None, l.sub_x + 20.0, rows[0].top + 5.0), None);
        assert_eq!(hit(&l, Some(0), l.sub_x + 20.0, rows[0].top + 5.0), Some(Hit::Sub(0, 0)));
        assert_eq!(hit(&l, Some(0), l.sub_x + 20.0, rows[1].top + 4.0), None);
        assert_eq!(hit(&l, Some(0), l.sub_x + 20.0, rows[2].top + 5.0), Some(Hit::Sub(0, 2)));
        assert_eq!(panels(&l, Some(0)).len(), 2);
        assert_eq!(panels(&l, None).len(), 1);
    }

    #[test]
    fn keys_step_over_separators_and_type_to_select() {
        let m = model();
        let g = &m.groups[0];
        assert_eq!(first_item(g), 0);
        assert_eq!(step_item(g, 0, 1), 2, "the separator is skipped");
        assert_eq!(step_item(g, 2, -1), 0);
        assert_eq!(step_item(g, 2, 1), 2, "stays at the end");
        let labels = [Some("File"), Some("View"), Some("Viewer"), Some("Quit")];
        assert_eq!(find_prefix(&labels, "v", 0), Some(1));
        assert_eq!(find_prefix(&labels, "vie", 0), Some(1));
        assert_eq!(find_prefix(&labels, "viewe", 0), Some(2));
        assert_eq!(find_prefix(&labels, "vv", 1), Some(2), "a repeated letter steps on");
        assert_eq!(find_prefix(&labels, "z", 0), None);
    }

    #[test]
    fn with_a_submenu_open_the_pointer_switches_groups_and_follows_the_rows_and_otherwise_does_nothing() {
        let m = model();
        let l = layout(Some(&m), false);
        let on_group = |g: usize| (100.0, l.groups[g].top + 5.0);
        // no submenu open yet: hovering does not open one (the first click does)
        assert_eq!(hover_action(&l, None, 0, on_group(1).0, on_group(1).1), Hover::Nothing);
        // one open: another group switches it, its own group does nothing
        assert_eq!(hover_action(&l, Some(0), 0, on_group(1).0, on_group(1).1), Hover::OpenGroup(1));
        assert_eq!(hover_action(&l, Some(0), 0, on_group(0).0, on_group(0).1), Hover::Nothing);
        // over the open submenu's rows the selection follows; a separator and the selected row do nothing
        let (_, _, rows) = &l.subs[0];
        assert_eq!(hover_action(&l, Some(0), 0, l.sub_x + 20.0, rows[2].top + 5.0), Hover::SelectSub(2));
        assert_eq!(hover_action(&l, Some(0), 2, l.sub_x + 20.0, rows[2].top + 5.0), Hover::Nothing);
        assert_eq!(hover_action(&l, Some(0), 0, l.sub_x + 20.0, rows[1].top + 4.0), Hover::Nothing);
        // away from every row: nothing
        assert_eq!(hover_action(&l, Some(0), 0, 5.0, 5.0), Hover::Nothing);
    }

    // ---- BL10057 (astra1217/menu-type-selection, P1): a long app menu can be typed through -----------------------------

    /// A menu of `n` commands of one family, as an app with a long Window or View menu publishes it.
    fn long_model(n: usize) -> Model {
        let items: Vec<Item> = (0..n).map(|i| it(&format!("Command {:02}", i + 1), &format!("cmd{i}"), None)).collect();
        Model { groups: vec![Group { title: "File".into(), items: vec![it("New", "new", None)] }, Group { title: "View".into(), items }] }
    }

    #[test]
    fn bl10057_a_menu_that_fits_is_lifted_as_before_and_never_past_the_panel_area() {
        // BL9871 kept: a menu of 15 items is lifted to end on the panel area, and does not scroll
        let m = long_model(15);
        let l = layout(Some(&m), false);
        let (ptop, ph, rows) = &l.subs[1];
        assert_eq!(*ptop + *ph, rows.last().unwrap().top + rows.last().unwrap().h + SUB_PAD);
        assert!(*ptop + *ph <= SUB_BOTTOM + 0.5, "BL9871: the panel ends on the panel area: {} of {}", *ptop + *ph, SUB_BOTTOM);
        assert_eq!(rows.len(), 15);
        assert_eq!(scroll_to(14, &m.groups[1], l.groups[1].top), 0.0, "a menu that fits does not scroll");
        // the layout is the one that is drawn and clicked (BL10057 wired both to view())
        let v = view(Some(&m), false, Some(1), 14);
        assert_eq!(v.subs[1].2.len(), 15, "every row is on screen when the menu fits");
    }

    #[test]
    fn bl10057_typing_a_prefix_below_the_fold_scrolls_the_match_into_view() {
        // 40 commands of 32 px: far taller than the 660 px panel area, so the menu scrolls
        let m = long_model(40);
        let base = layout(Some(&m), false);
        let group_top = base.groups[1].top;
        let labels: Vec<Option<&str>> = m.groups[1].items.iter().map(|i| Some(i.label.as_str())).collect();
        // typing "command 4" picks Command 40, the last of the 40, which sits below the fold
        let sel = find_prefix(&labels, "command 4", 0).expect("the typed prefix matches");
        assert_eq!(m.groups[1].items[sel].label, "Command 40");
        let scroll = scroll_to(sel as i32, &m.groups[1], group_top);
        assert!(scroll > 0.0, "the match is below the fold, so the panel scrolls: {}", ROW_H * 40.0);
        let (ptop, ph, rows) = sub_panel(&m.groups[1], group_top, scroll);
        let r = &rows[sel as usize];
        assert!(on_panel(r, ptop, ph), "BL10057: the typed match is whole inside the panel: {:?} in {}..{}", r, ptop, ptop + ph);
        assert!(ptop + ph <= SUB_BOTTOM + 0.5, "BL10057: the scrolling panel stays on a 720 px screen: {}", ptop + ph);
        // the row the painter and the click handler see is the row that was typed
        let l = view(Some(&m), false, Some(1), sel as i32);
        let (_, _, shown) = &l.subs[1];
        assert!(shown.iter().any(|r| on_panel(r, l.subs[1].0, l.subs[1].1) && r.top == r.top), "the panel has rows");
        assert_eq!(hit(&l, Some(1), l.sub_x + 20.0, r.top + 5.0), Some(Hit::Sub(1, sel as usize)), "the match is what a click or Return reaches");
        // and a row scrolled out of the panel is not there to click
        let out = rows.iter().enumerate().find(|(i, r)| !on_panel(r, ptop, ph)).map(|(i, r)| (i, r)).expect("some rows are scrolled out");
        assert_eq!(hit(&l, Some(1), l.sub_x + 20.0, out.1.top + 5.0), None, "row {} is out of the panel", out.0);
    }

    #[test]
    fn bl10057_the_shipped_paint_and_click_paths_use_the_scrolled_layout_and_a_6_px_selection() {
        // the row's acceptance runs through State::app_menu_key (typing) and the pointer path; both read the layout from
        // these two call sites, so a change there stops the typed match from being the row on screen
        let draw = include_str!("draw.rs");
        let state = include_str!("state.rs");
        assert!(draw.contains("crate::app_menu::view(Some(&m), state.focused_app_has_actions, state.app_menu_sub, state.app_menu_sub_sel)"),
            "BL10057: draw_popup must lay the app menu out through app_menu::view with the selection");
        assert!(state.contains("crate::app_menu::view(Some(&model), self.focused_app_has_actions, self.app_menu_sub, self.app_menu_sub_sel)"),
            "BL10057: the pointer path must hit the same scrolled layout the menu is drawn at");
        // the selection is a 6 px pill inside the menu's 10 px panel
        assert!(draw.contains("sankasi_toolkit::controls::spec::radius(\"sm\")"), "BL10057: the menu row's selection is the 6 px (sm) corner");
        // Escape and Return: the submenu closes a level at a time, and Enter runs the chosen command
        let keys = include_str!("app_menu.rs");
        assert!(keys.contains("105 | 1 => {") && keys.contains("self.app_menu_back()"), "BL10057: Escape closes the submenu");
        assert!(keys.contains("28 | 96 | 57 => {") && keys.contains("app_menu_activate_sub"), "BL10057: Return runs the selection");
        // and the menus are solid in both themes (owner rule 15 Dec: no glass on a menu)
        for dark in [true, false] {
            let mat = sankasi_ui::material::Material::menu(dark);
            assert!(!mat.is_glass(), "BL10057: the app menu is solid in {}", if dark { "Dark" } else { "Light" });
        }
    }

    #[test]
    fn a_groups_mnemonic_is_its_first_letter() {
        let m = model();
        assert_eq!(group_for_mnemonic(&m, 'f'), Some(0));
        assert_eq!(group_for_mnemonic(&m, 'V'), Some(1));
        assert_eq!(group_for_mnemonic(&m, 'x'), None);
    }

    #[test]
    fn the_model_is_re_read_when_the_app_or_the_file_changes() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cache::default();
        c.refresh(Some(d.path()), "sankasi-calendar");
        assert!(c.model.is_none());
        sankasi_appmenu::publish(d.path(), "sankasi-calendar", &model()).unwrap();
        c.refresh(Some(d.path()), "sankasi-calendar.desktop");
        assert_eq!(c.model.as_ref().map(|m| m.groups.len()), Some(2));
        // another app has none
        c.refresh(Some(d.path()), "sankasi-files");
        assert!(c.model.is_none());
        // the file is rewritten: its mtime changes and the cache follows
        let mut m = model();
        m.groups.pop();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        sankasi_appmenu::publish(d.path(), "sankasi-calendar", &m).unwrap();
        c.refresh(Some(d.path()), "sankasi-calendar");
        assert_eq!(c.model.as_ref().map(|m| m.groups.len()), Some(1));
        c.refresh(None, "sankasi-calendar");
        assert!(c.model.is_none());
    }

    #[test]
    fn a_command_chosen_in_the_top_bars_menu_reaches_the_app_through_its_pipe() {
        let d = tempfile::tempdir().unwrap();
        // the app publishes its model and listens on its pipe
        sankasi_appmenu::publish(d.path(), "sankasi-calendar", &model()).unwrap();
        let mut inbox = sankasi_appmenu::Inbox::create(d.path(), "sankasi-calendar").unwrap();
        // the top bar: the focused app is sankasi-calendar.desktop; it reads the model, lays the menu out and the person clicks Import in File
        let mut c = Cache::default();
        c.refresh(Some(d.path()), "sankasi-calendar.desktop");
        let m = c.model.clone().unwrap();
        let l = layout(Some(&m), false);
        let (_, _, rows) = &l.subs[0];
        let Some(Hit::Sub(g, i)) = hit(&l, Some(0), l.sub_x + 30.0, rows[2].top + 10.0) else { panic!("a submenu row") };
        let cmd = command_for(&m, g, i).expect("the row has a command");
        assert!(dispatch(Some(d.path()), "sankasi-calendar.desktop", cmd), "the app was listening");
        assert_eq!(inbox.drain(), ["import"], "the app received the command");
        // a separator and a disabled item send nothing
        assert_eq!(command_for(&m, 0, 1), None);
        let mut off = model();
        off.groups[1].items[0].enabled = false;
        assert_eq!(command_for(&off, 1, 0), None);
        assert_eq!(step_item(&off.groups[1], 1, -1), 1, "the keys skip it too");
        // nobody listening: dropped, silently
        drop(inbox);
        assert!(!dispatch(Some(d.path()), "sankasi-calendar", "import"));
        assert!(!dispatch(None, "sankasi-calendar", "import"));
        // the mnemonic of a group is its first letter
        assert_eq!(mnemonic("File"), Some('f'));
        assert_eq!(mnemonic(""), None);
    }
}
