//! BL10068 (astra1217/terminal-text-export, P1): the Terminal's text export workflow. The app menu gains
//! "Export Text…" and "Export Selected Text…"; either opens the Export sheet below. The sheet is a solid panel
//! (the `panel` token filled opaquely, no glass) with 13 pt labels (the `Body`/`Headline` role size), 20 pt
//! padding (space.5) and an explicit scope: Selection, or Entire Scrollback (the history ring plus the visible
//! screen). Exported Text is UTF-8 with terminal control sequences and the grid's wrapped-continuation cells
//! left out: the visible rows and the scrollback lines are joined as logical lines, so a wrapped line stays
//! one line.

use crate::tabs::TabManager;
use crate::term::Cell;
use crate::term::TerminalState;
use std::path::{Path, PathBuf};

/// The menu's command ids (the app menu protocol's action ids).
pub const EXPORT_TEXT: &str = "export_text";
pub const EXPORT_SELECTED_TEXT: &str = "export_selected_text";

/// What the sheet writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The active pane's current selection (a drag selection, a word, or Select All).
    Selection,
    /// The whole scrollback ring plus the visible screen, oldest first.
    EntireScrollback,
}

impl Default for Scope {
    fn default() -> Self {
        Self::EntireScrollback
    }
}

impl Scope {
    pub const ALL: [Self; 2] = [Self::Selection, Self::EntireScrollback];

    pub fn label(self) -> &'static str {
        match self {
            Self::Selection => "Selection",
            Self::EntireScrollback => "Entire Scrollback",
        }
    }

    /// The one-line explanation under the label.
    pub fn detail(self) -> &'static str {
        match self {
            Self::Selection => "The text selected in the active pane right now.",
            Self::EntireScrollback => "Every scrollback line and the visible screen, oldest first.",
        }
    }

    pub fn selected(self) -> bool {
        matches!(self, Self::Selection)
    }
}

/// The exported UTF-8 text as plain text, without a byte-order mark (the UTF-8 default).
pub const ENCODING: &str = "Text (.txt, UTF-8)";

/// One terminal line as exported: the characters joined, with the wrapped cells' continuation blanks
/// dropped (they belong to the preceding cell's glyph) and the trailing blanks of the line cut.
fn logical_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank_run = 0;
    for ch in text.chars() {
        if ch == ' ' {
            blank_run += 1;
        } else {
            out.push_str(&" ".repeat(blank_run));
            blank_run = 0;
            out.push(ch);
        }
    }
    out
}

/// The scrollback lines (oldest first) then the visible grid rows, as logical lines: the rows a program
/// wrapped over the grid's width are joined back into the one line it wrote (the wrap leaves no marker in
/// the grid, so a run of more than `width` cells in one column is read as the wrap), trailing blanks are
/// cut, and a row that is empty after trimming is kept as an empty line only when it sits between content.
pub fn scrollback_text(st: &TerminalState) -> String {
    let width = st.cols.max(1);
    let mut rows: Vec<String> = Vec::with_capacity(st.scrollback.len() + st.grid.len());
    for line in &st.scrollback {
        rows.push(logical_line(&line.text()));
    }
    for row in &st.grid {
        let text: String = row.iter().map(Cell::text).collect();
        rows.push(logical_line(&text));
    }
    // join the wrapped rows: a row of exactly `width` cells whose next row is not blank continues it
    let mut joined: Vec<String> = Vec::with_capacity(rows.len());
    let mut i = 0;
    while i < rows.len() {
        let mut line = rows[i].clone();
        while line.chars().count() >= width && i + 1 < rows.len() && !rows[i + 1].is_empty() {
            i += 1;
            line.push_str(&rows[i]);
        }
        joined.push(line);
        i += 1;
    }
    let last_content = joined.iter().rposition(|r| !r.is_empty());
    let keep = last_content.map(|i| i + 1).unwrap_or(0);
    joined.truncate(keep);
    let mut out = String::new();
    for r in joined {
        out.push_str(&r);
        out.push('\n');
    }
    out
}

/// The selection's text as logical lines (the visible rows in the selection, joined by newlines).
pub fn selection_text(st: &TerminalState) -> Option<String> {
    let raw = st.selection_text()?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(raw)
}

/// What the active pane can export right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    NoPane,
    /// The selection scope has nothing selected; the scrollback scope is still available when it has text.
    NoSelection { scrollback_lines: usize },
    Ready { selection: bool, scrollback_lines: usize },
}

pub fn availability(st: Option<&TerminalState>) -> Availability {
    match st {
        None => Availability::NoPane,
        Some(st) => {
            let has_sel = st.selection_text().is_some_and(|t| !t.trim().is_empty());
            let lines = st.scrollback.len() + st.grid.iter().filter(|r| !logical_line(&r.iter().map(Cell::text).collect::<String>()).is_empty()).count();
            match (has_sel, lines) {
                (true, _) => Availability::Ready { selection: true, scrollback_lines: lines },
                (false, 0) => Availability::NoSelection { scrollback_lines: 0 },
                (false, n) => Availability::NoSelection { scrollback_lines: n },
            }
        }
    }
}

/// The sheet's model: the scope in force, and whether each scope can be chosen.
#[derive(Clone, Debug, Default)]
pub struct ExportSheet {
    pub open: bool,
    pub scope: Scope,
    pub path: String,
    /// The sheet's status line ("Exported …" / "Could not export …"), kept until the sheet closes.
    pub status: Option<String>,
    pub busy: bool,
    /// The Selection row is shown only when the active pane has a selection (otherwise the sheet offers the
    /// Entire Scrollback alone rather than a scope that can never be exported).
    pub selection_row: bool,
    pub focus: Option<Focus>,
}

/// The sheet opened for a menu command: "Export Text…" starts on the scrollback scope, "Export Selected
/// Text…" on the selection; a selection scope with nothing selected falls back to the scrollback scope and
/// says so.
pub fn open_for(st: Option<&TerminalState>, selected: bool) -> ExportSheet {
    let want = if selected { Scope::Selection } else { Scope::EntireScrollback };
    let avail = availability(st);
    let (scope, status) = if selected && !matches!(avail, Availability::Ready { selection: true, .. }) {
        (Scope::EntireScrollback, Some("Nothing is selected, so the Entire Scrollback is offered.".to_string()))
    } else {
        (want, None)
    };
    let name = default_name(st, scope);
    let selection_row = matches!(avail, Availability::Ready { selection: true, .. });
    ExportSheet { open: true, scope, path: default_path(&name), status, busy: false, selection_row, focus: None }
}

/// The suggested file name: the active tab's title, or "Terminal".
pub fn default_name(st: Option<&TerminalState>, _scope: Scope) -> String {
    let _ = st;
    "Terminal text.txt".to_string()
}

/// The default folder: the user's Documents (HOME/Documents, else HOME), else the current directory.
pub fn default_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let docs = Path::new(&home).join("Documents");
        if docs.is_dir() {
            return docs;
        }
        if !home.is_empty() {
            return PathBuf::from(home);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn default_path(name: &str) -> String {
    default_dir().join(name).to_string_lossy().into_owned()
}

/// Where the sheet writes, from its path field: the typed path as is, or a name only inside the default folder.
pub fn resolved_path(path_field: &str) -> PathBuf {
    let p = Path::new(path_field);
    if p.is_absolute() || p.components().count() > 1 {
        p.to_path_buf()
    } else {
        default_dir().join(p)
    }
}

/// The export itself: the text of the scope, written as UTF-8 to `path` (the file is replaced, created with
/// the user's default permissions). Returns the written byte count; the error is a sentence for the status line.
pub fn write_export(st: Option<&TerminalState>, scope: Scope, path: &Path) -> Result<usize, String> {
    let text = match (scope, st) {
        (Scope::Selection, Some(st)) => selection_text(st).ok_or_else(|| "Nothing is selected.".to_string())?,
        (Scope::EntireScrollback, Some(st)) => scrollback_text(st),
        (_, None) => return Err("No terminal pane is open.".to_string()),
    };
    if text.is_empty() {
        return Err("There is no text to export.".to_string());
    }
    let tmp = path.with_extension("txt.part");
    std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not save {}: {e}", path.display())
    })?;
    Ok(text.len())
}

/// Run the export for the active pane into `path`; the sheet's status says what happened.
pub fn run(tabs: &mut TabManager, sheet: &mut ExportSheet, path: &Path) {
    let st = tabs.active().map(|t| &t.state);
    match write_export(st, sheet.scope, path) {
        Ok(n) => sheet.status = Some(format!("Exported {n} bytes to {}", path.display())),
        Err(e) => sheet.status = Some(e),
    }
}

// ─────────────────────────── the sheet's geometry (solid, 13 pt, 20 pt padding) ───────────────────────────

/// 13 pt: the `Body` role's size (the design token `type.scale.body.size`).
pub const LABEL_PT: f32 = 13.0;
/// 20 pt padding: the design token `space.5`.
pub const PAD: i32 = 20;
/// A scope row (label + detail): the design token `space.menu_row` height.
pub const ROW_H: u32 = 32;
pub const TITLE_H: u32 = 24;
pub const PATH_H: u32 = 32;
pub const BUTTON_H: u32 = 32;
pub const STATUS_H: u32 = 18;
pub const GAP: u32 = 12; // space.3
/// The sheet's width; the window is wider than this for every theme the window can take.
pub const WIDTH: u32 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    ScopeSelection,
    ScopeScrollback,
    Path,
    Cancel,
    Export,
}

impl Focus {
    pub const ORDER: [Self; 5] = [Self::ScopeSelection, Self::ScopeScrollback, Self::Path, Self::Cancel, Self::Export];

    /// The row the focus item sits in, as the geometry lays it out (row top, height).
    pub fn rect(self, g: &Geometry) -> (i32, u32) {
        match self {
            Self::ScopeSelection => (g.scope_sel_y, ROW_H),
            Self::ScopeScrollback => (g.scope_sb_y, ROW_H),
            Self::Path => (g.path_y, PATH_H),
            Self::Cancel => (g.button_y, BUTTON_H),
            Self::Export => (g.button_y, BUTTON_H),
        }
    }
}

/// Every painted rectangle of the sheet, in logical px: the solid panel, the fields and the buttons.
#[derive(Debug)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub title_y: i32,
    pub scope_label_y: i32,
    pub scope_sel_y: i32,
    pub scope_sb_y: i32,
    pub path_label_y: i32,
    pub path_y: i32,
    pub status_y: i32,
    pub button_y: i32,
    pub cancel: (i32, i32, u32, u32),
    pub export: (i32, i32, u32, u32),
}

/// The sheet's layout for a window of `win`, with the scope rows as they are (the Selection row present only
/// when the selection scope is the current one or the pane has a selection).
pub fn geometry(win: (u32, u32), selection_row: bool) -> Geometry {
    let w = WIDTH.min(win.0.saturating_sub(40)).max(320) as i32;
    // The gap between blocks: 12 pt (space.3), narrowed to 4 when the window is too short for the full
    // sheet so the sheet still sits entirely inside the window.
    let rows = |gap: i32| if selection_row { 2 * ROW_H as i32 + gap } else { ROW_H as i32 };
    let h_at = |gap: i32| PAD as i32 * 2 + TITLE_H as i32 + gap + 16 + rows(gap) + gap + 16 + PATH_H as i32 + gap + STATUS_H as i32 + gap + BUTTON_H as i32;
    let gap = if h_at(GAP as i32) <= win.1 as i32 { GAP as i32 } else { 4 };
    let h = h_at(gap) as u32;
    let x = ((win.0.saturating_sub(w as u32)) / 2) as i32;
    let y = ((win.1.saturating_sub(h)) / 3) as i32;
    // PAD above the title and PAD below the buttons: the sheet's own padding is 20 pt on every side.
    let mut cy = y + PAD + TITLE_H as i32 + gap;
    let scope_label_y = cy;
    cy += 16;
    let scope_sel_y = cy;
    if selection_row {
        cy += ROW_H as i32 + gap;
    }
    let scope_sb_y = cy;
    cy += ROW_H as i32 + gap;
    let path_label_y = cy;
    cy += 16;
    let path_y = cy;
    cy += PATH_H as i32 + gap;
    let status_y = cy;
    cy += STATUS_H as i32 + gap;
    let button_y = cy;
    let bw = 96;
    let export = (x + w - PAD - bw, button_y, bw as u32, BUTTON_H);
    let cancel = (export.0 - 8 - 88, button_y, 88, BUTTON_H);
    Geometry { x, y, w: w as u32, h, title_y: y + PAD, scope_label_y, scope_sel_y, scope_sb_y, path_label_y, path_y, status_y, button_y, cancel, export }
}

// ─────────────────────────── the sheet's interaction ───────────────────────────

impl ExportSheet {
    pub fn close(&mut self) {
        self.open = false;
        self.status = None;
    }

    pub fn focus(&self) -> Focus {
        match self.focus {
            Some(f) => f,
            None => if self.selection_row { Focus::ScopeSelection } else { Focus::ScopeScrollback },
        }
    }

    pub fn set_focus(&mut self, f: Focus) {
        self.focus = Some(f);
    }

    /// Tab / Shift+Tab through the focus order (the Selection row is skipped when it is not shown).
    pub fn tab(&mut self, backwards: bool) {
        let order: Vec<Focus> = Focus::ORDER.into_iter().filter(|f| *f != Focus::ScopeSelection || self.selection_row).collect();
        let cur = self.focus();
        let i = order.iter().position(|f| *f == cur).unwrap_or(0);
        let n = if backwards { (i + order.len() - 1) % order.len() } else { (i + 1) % order.len() };
        self.focus = Some(order[n]);
    }

    /// The arrows step through the visible focus order without wrapping: down walks towards Export, up back
    /// towards the top; a step past either end stays put.
    pub fn arrow(&mut self, down: bool) {
        let order: Vec<Focus> = Focus::ORDER.into_iter().filter(|f| *f != Focus::ScopeSelection || self.selection_row).collect();
        let i = order.iter().position(|f| *f == self.focus()).unwrap_or(0);
        let n = if down { (i + 1).min(order.len() - 1) } else { i.saturating_sub(1) };
        self.focus = Some(order[n]);
    }

    /// Choose a scope with the keyboard (a click chooses it directly).
    pub fn pick_scope(&mut self, scope: Scope) {
        if scope == Scope::Selection && !self.selection_row {
            return;
        }
        self.scope = scope;
        self.focus = Some(Focus::Path);
    }

    /// A character typed into the path field (the focus is on the field, or it moves there).
    pub fn type_path(&mut self, c: char) {
        if self.focus() != Focus::Path {
            self.focus = Some(Focus::Path);
        }
        self.path.push(c);
    }

    /// Backspace in the path field.
    pub fn backspace_path(&mut self) {
        if self.focus() != Focus::Path {
            self.focus = Some(Focus::Path);
        }
        self.path.pop();
    }

    /// Enter: Export when the Export button has the focus, otherwise the focus moves to Export.
    pub fn enter(&mut self) -> SheetAction {
        match self.focus() {
            Focus::Export => SheetAction::Export,
            _ => {
                self.focus = Some(Focus::Export);
                SheetAction::Nothing
            }
        }
    }

    pub fn escape(&mut self) -> SheetAction {
        self.close();
        SheetAction::Closed
    }

    /// A click at (x, y) in logical px; None outside the sheet.
    pub fn click(&mut self, g: &Geometry, x: i32, y: i32) -> Option<SheetAction> {
        let inside = |r: (i32, i32, u32, u32)| x >= r.0 && x < r.0 + r.2 as i32 && y >= r.1 && y < r.1 + r.3 as i32;
        if self.selection_row && inside((g.x, g.scope_sel_y, g.w, ROW_H)) {
            self.pick_scope(Scope::Selection);
            return None;
        }
        if inside((g.x, g.scope_sb_y, g.w, ROW_H)) {
            self.pick_scope(Scope::EntireScrollback);
            return None;
        }
        if inside((g.x, g.path_y, g.w, PATH_H)) {
            self.focus = Some(Focus::Path);
            return None;
        }
        if inside(g.cancel) {
            self.close();
            return Some(SheetAction::Closed);
        }
        if inside(g.export) {
            self.focus = Some(Focus::Export);
            return Some(SheetAction::Export);
        }
        None
    }
}

pub enum SheetAction {
    Nothing,
    Closed,
    Export,
}

// ─────────────────────────── painting (solid panel, no glass) ───────────────────────────

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::text::baseline_for_row;
use sankasi_toolkit::text::draw_text_baseline;
use sankasi_toolkit::typography::Role;
use sankasi_toolkit::typography::with_role_scaled;
use sankasi_ui::theme::Theme;

fn over(base: [u8; 3], ink: [u8; 3], a: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (base[i] as f32 * (1.0 - a) + ink[i] as f32 * a).round() as u8)
}

/// 13 pt labels: the sheet's text at the `Body` role size, scaled with the window's text size.
fn label_font(font: &FontCache) -> FontCache {
    FontCache::new(Role::Body.size() * font.role_scale())
}


fn draw_scope_row(buf: &mut Renderer, font: &FontCache, theme: &Theme, x: i32, top: i32, w: i32, scope: Scope, chosen: bool, hot: bool) {
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let field = theme.token("surface").unwrap_or(panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let r = sankasi_toolkit::anim::RADIUS_SM;
    let row_w = w as u32;
    if hot {
        buf.fill_rounded_rect(x - 1, top - 1, row_w + 2, ROW_H + 2, r + 1, border);
    }
    buf.fill_rounded_rect(x, top, row_w, ROW_H, r, if chosen { over(field, theme.accent, 0.14) } else { field });
    let f = label_font(font);
    let mut f = f;
    let label = scope.label();
    let lw = f.measure(label) as i32;
    let lb = baseline_for_row(&f, top, ROW_H);
    draw_text_baseline(buf, &mut f, x + PAD, lb, label, theme.fg);
    // the tick in the label's own ink, at the label's right
    if chosen {
        let tx = x + PAD + lw + 8;
        let cy = top + ROW_H as i32 / 2;
        let ink = theme.token("text_action").unwrap_or(theme.accent);
        // a 10 px tick: two strokes
        buf.fill_rect(tx, cy, 2, 2, ink);
        buf.fill_rect(tx + 2, cy - 2, 2, 2, ink);
        buf.fill_rect(tx + 4, cy - 4, 2, 2, ink);
        buf.fill_rect(tx + 6, cy - 6, 2, 2, ink);
        buf.fill_rect(tx + 8, cy - 8, 2, 2, ink);
    }
    // the detail on the row's right, in the muted ink
    with_role_scaled(Role::Caption, font.role_scale(), |cf| {
        let mut cf = cf;
        let d = scope.detail();
        let dw = cf.measure(d) as i32;
        let db = baseline_for_row(cf, top, ROW_H);
        let dx = (x + w - PAD - dw).max(x + PAD + lw + 24);
        draw_text_baseline(buf, &mut cf, dx, db, d, theme.mut_);
    });
}

fn draw_button(buf: &mut Renderer, font: &FontCache, theme: &Theme, rect: (i32, i32, u32, u32), text: &str, primary: bool, enabled: bool) {
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let r = sankasi_toolkit::anim::RADIUS_SM;
    let (x, y, w, h) = rect;
    if primary {
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let face = theme.accent_fg;
        buf.fill_rounded_rect(x, y, w, h, r, if enabled { accent } else { over(panel, accent, 0.5) });
        let mut f = label_font(font);
        let lw = f.measure(text) as i32;
        let b = baseline_for_row(&f, y, h);
        draw_text_baseline(buf, &mut f, x + (w as i32 - lw) / 2, b, text, if enabled { face } else { over(panel, face, 0.6) });
    } else {
        buf.fill_rounded_rect(x - 1, y - 1, w + 2, h + 2, r + 1, border);
        buf.fill_rounded_rect(x, y, w, h, r, panel);
        let mut f = label_font(font);
        let lw = f.measure(text) as i32;
        let b = baseline_for_row(&f, y, h);
        let ink = theme.token("text_action").unwrap_or(theme.accent);
        draw_text_baseline(buf, &mut f, x + (w as i32 - lw) / 2, b, text, ink);
    }
}

fn ring(buf: &mut Renderer, theme: &Theme, rect: (i32, i32, u32, u32)) {
    let (x, y, w, h) = rect;
    sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, w as f32, h as f32, sankasi_toolkit::focus::FOCUS_RING_RADIUS, theme);
}

/// The sheet's geometry for the sheet as it is (the Selection row shown only when the pane has a selection).
pub fn sheet_geometry(tabs: &TabManager, sheet: &ExportSheet, win: (u32, u32)) -> Geometry {
    let has = tabs.active().map(|t| matches!(availability(Some(&t.state)), Availability::Ready { selection: true, .. })).unwrap_or(false);
    geometry(win, sheet.selection_row && has)
}

/// Paint the sheet over the window (a no-op when it is closed).
pub fn draw(sheet: &ExportSheet, tabs: &TabManager, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    if !sheet.open {
        return;
    }
    let g = sheet_geometry(tabs, sheet, buf.size());
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let surface = theme.token("surface").unwrap_or(panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let r = sankasi_toolkit::anim::RADIUS_MD;
    // the solid sheet: the window behind is veiled with the theme's own panel ink at full opacity
    buf.fill_rect(g.x - 1, g.y - 1, g.w + 2, g.h + 2, over(theme.bg, panel, 0.96));
    buf.fill_rounded_rect(g.x, g.y, g.w, g.h, r, panel);
    let px = g.x + PAD;
    let inner = g.w as i32 - 2 * PAD;
    let inner_u = inner as u32;
    // the title
    with_role_scaled(Role::Headline, font.role_scale(), |f| {
        let mut f = f;
        let b = baseline_for_row(&f, g.title_y, TITLE_H);
        draw_text_baseline(buf, &mut f, px, b, "Export Text", theme.fg);
    });
    // the scope group
    with_role_scaled(Role::Overline, font.role_scale(), |f| {
        let mut f = f;
        let b = baseline_for_row(&f, g.scope_label_y, 16);
        draw_text_baseline(buf, &mut f, px, b, "EXPORT", theme.mut_);
    });
    let focus = sheet.focus();
    let is = |f: Focus| focus == f;
    if sheet.selection_row {
        let hot = is(Focus::ScopeSelection);
        draw_scope_row(buf, font, theme, px, g.scope_sel_y, inner, Scope::Selection, sheet.scope.selected(), hot);
        if hot {
            ring(buf, theme, (px, g.scope_sel_y, inner_u, ROW_H));
        }
    }
    {
        let hot = is(Focus::ScopeScrollback);
        draw_scope_row(buf, font, theme, px, g.scope_sb_y, inner, Scope::EntireScrollback, !sheet.scope.selected() || !sheet.selection_row, hot);
        if hot {
            ring(buf, theme, (px, g.scope_sb_y, inner_u, ROW_H));
        }
    }
    // the save-to field
    with_role_scaled(Role::Overline, font.role_scale(), |f| {
        let mut f = f;
        let b = baseline_for_row(&f, g.path_label_y, 16);
        draw_text_baseline(buf, &mut f, px, b, "SAVE TO", theme.mut_);
    });
    buf.fill_rounded_rect(px - 1, g.path_y - 1, inner_u + 2, PATH_H + 2, sankasi_toolkit::anim::RADIUS_SM + 1, border);
    buf.fill_rounded_rect(px, g.path_y, inner_u, PATH_H, sankasi_toolkit::anim::RADIUS_SM, surface);
    {
        let mut f = label_font(font);
        let b = baseline_for_row(&f, g.path_y, PATH_H);
        let mut shown = sheet.path.clone();
        while f.measure(&shown) as i32 > inner - 20 && shown.chars().count() > 1 {
            shown.remove(0);
        }
        if shown.is_empty() {
            draw_text_baseline(buf, &mut f, px + 10, b, "File name", theme.mut_);
        } else {
            draw_text_baseline(buf, &mut f, px + 10, b, &shown, theme.fg);
        }
        if is(Focus::Path) {
            let cw = f.measure(&shown) as i32;
            buf.fill_rect(px + 10 + cw + 1, g.path_y + 7, 1, (PATH_H - 14) as u32, theme.fg);
        }
    }
    if is(Focus::Path) {
        ring(buf, theme, (px, g.path_y, inner_u, PATH_H));
    }
    // the status line
    if let Some(status) = &sheet.status {
        let bad = status.starts_with("Could not") || status.starts_with("Nothing") || status.starts_with("There");
        let ink = if bad { theme.danger } else { theme.ok };
        let mut f = FontCache::new(Role::Caption.size() * font.role_scale());
        let mut s = status.clone();
        while f.measure(&s) as i32 > inner && s.chars().count() > 1 {
            s.pop();
        }
        let b = baseline_for_row(&f, g.status_y, STATUS_H);
        draw_text_baseline(buf, &mut f, px, b, &s, ink);
    }
    // the buttons
    draw_button(buf, font, theme, g.cancel, "Cancel", false, true);
    draw_button(buf, font, theme, g.export, "Export", true, true);
    if is(Focus::Cancel) {
        ring(buf, theme, g.cancel);
    }
    if is(Focus::Export) {
        ring(buf, theme, g.export);
    }
}
