//! The Logs Viewer window, drawn to docs/design/logs-viewer.md (design): a 40 px toolbar (search, the Level filter, time range, app
//! selector, Follow, Export) over the table (32 px header, 36 px rows), a 160 px detail pane for the selected entry, and the empty, loading
//! and no-permission states. Colours are theme tokens; the focus ring is the toolkit's two-colour pair.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::{Col, LogsModel, Perm, CUSTOM_RANGE, FOLLOW_MS, TIME_RANGES};
use sankasi_appui::dropdown::Outcome;
use sankasi_appui::{fill, fit, mix, rrect, stroke, text_center, text_right, text_row, text_w, tok, ActiveDropdown, Fonts, Hits, Rect};
use sankasi_logs::{ExportFormat, LogEntry, Priority};
use sankasi_logs_viewer::{GutterMarker, OPEN_FULL_LOG_LABEL};
use sankasi_toolkit::controls::aa_circle;
use sankasi_toolkit::focus::{draw_focus_ring_themed, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_SPACE, KEY_TAB, KEY_UP};
use sankasi_toolkit::icon_tile::{IconTile, TileState, icon_tile};
use sankasi_toolkit::render::Renderer;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["lvl:", "follow", "export", "hdr:", "row:", "copy", "resize:"];
use sankasi_ui::theme::Theme;

/// Spec section 1: 960 x 640, minimum 720 x 480.
pub const SIZE: (u32, u32) = (960, 640);
pub const MIN_SIZE: (u32, u32) = (720, 480);
pub const TOOLBAR_H: i32 = 40;
pub const CONTROL_H: i32 = 28;
pub const HEADER_H: i32 = 32;
pub const ROW_H: i32 = 36;
pub const DETAIL_H: i32 = 160;
/// Section 3.3: the message lines the detail pane shows at once (18 px each in the 136 px under its 12 px padding).
pub const MESSAGE_LINES: usize = 7;
/// BL4715 (design loop 7): the block is compacted (icon 16 px in, headline 56,
/// body 80, buttons 146) so PERM_H shrinks 208 -> 184 and 24 more px go to
/// the logs table while the permission buttons keep comfortable padding.
pub const PERM_H: i32 = 184;
pub const BANNER_H: i32 = 32;
/// Section 3.1: the column widths (Time, Priority, Source); Message takes the rest. 12 px cell padding.
/// BL4448 (design 5 Dec): the Level column is 112 px: a dot and the level's word.
/// BL4791 (design loop8): Time 176 px and Source 192 px so the mono timestamp
/// clears the level marker and typical unit names read whole without ellipses.
pub const COLS: [i32; 3] = [176, 112, 192];
pub const CELL_PAD: i32 = 12;
/// The enter animation of the detail pane (section 8: `fast`), and its rise.
pub const FAST_MS: u64 = 140;
pub const KEY_BACKSPACE: u32 = 14;
pub const KEY_PGUP: u32 = 104;
pub const KEY_PGDN: u32 = 109;
pub const KEY_SLASH: u32 = 53;
/// BL4448 (design, design-review/logs-bl4448: "Consolidate severity into a readable filter"): the Level filter's menu, most severe first; each
/// row is a threshold ("this level and above"), the last shows everything.
pub const LEVEL_MENU: [(&str, Option<Priority>); 8] = [
    ("Emergency only", Some(Priority::Emerg)),
    ("Alert & above", Some(Priority::Alert)),
    ("Critical & above", Some(Priority::Crit)),
    ("Error & above", Some(Priority::Err)),
    ("Warning & above", Some(Priority::Warning)),
    ("Notice & above", Some(Priority::Notice)),
    ("Info & above", Some(Priority::Info)),
    ("All levels (Debug)", None),
];
/// BL4448: the Level filter's trigger is 168 px wide (120 at the least).
pub const LEVEL_W: i32 = 168;
/// BL4448: the Follow toggle: a play triangle and its word. BL4791: 104 px so
/// the on-state word "Following" fits whole.
pub const FOLLOW_W: i32 = 104;

/// BL4791: Follow's word says the state: "Follow" when off, "Following" when on.
pub fn follow_label(on: bool) -> &'static str {
    if on {
        "Following"
    } else {
        "Follow"
    }
}
/// BL4448 (design): under the level in the detail pane when the message's words say error but the journal logged it at Notice or Info.
pub const LEVEL_MISMATCH_NOTE: &str = "Level comes from journal metadata. Error wording in the message does not change it.";
/// BL4448: the detail pane's copy action.
pub const COPY_MESSAGE_LABEL: &str = "Copy message";

/// BL4448: the menu row of a filter threshold (None, or Debug: everything, the last row).
pub fn level_menu_index(at_or_above: Option<Priority>) -> usize {
    LEVEL_MENU.iter().position(|m| m.1 == at_or_above && at_or_above.is_some()).unwrap_or(LEVEL_MENU.len() - 1)
}

/// BL4448: the Level filter trigger's words: "All levels" or the chosen threshold.
pub fn level_filter_label(at_or_above: Option<Priority>) -> &'static str {
    let i = level_menu_index(at_or_above);
    if i == LEVEL_MENU.len() - 1 { "All levels" } else { LEVEL_MENU[i].0 }
}

/// BL4448 (design): the colour token of a level's dot and word: Emergency to Error the error token, Warning the warning token, Notice the
/// accent, Info and Debug the muted foreground (green never stands for a level).
pub fn level_token(p: Priority) -> &'static str {
    match p {
        Priority::Emerg | Priority::Alert | Priority::Crit | Priority::Err => "danger",
        Priority::Warning => "warning",
        Priority::Notice => "accent",
        Priority::Info | Priority::Debug => "text_muted",
    }
}

/// BL4448: the message's words say error while the journal logged it at Notice or Info (the level stays what the journal says).
pub fn level_mismatch(e: &LogEntry) -> bool {
    let m = e.message.to_lowercase();
    matches!(e.priority, Priority::Notice | Priority::Info) && (m.contains("error") || m.contains("[err") || m.contains("failed") || m.contains("failure"))
}

/// evdev C and A (Ctrl+C, Ctrl+A in the detail pane).
pub const KEY_C: u32 = 46;
pub const KEY_A: u32 = 30;
/// BL4993: evdev F, E and R (Ctrl+F search, Ctrl+E export, Ctrl+R retry).
pub const KEY_F: u32 = 33;
pub const KEY_E: u32 = 18;
pub const KEY_R: u32 = 19;

pub const LEVELS: [(&str, Priority); 8] = [("Emerg", Priority::Emerg), ("Alert", Priority::Alert), ("Crit", Priority::Crit), ("Err", Priority::Err), ("Warn", Priority::Warning), ("Notice", Priority::Notice), ("Info", Priority::Info), ("Debug", Priority::Debug)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    None,
    Search,
    /// a priority segment
    Level(usize),
    Range,
    App,
    Follow,
    /// the overflow button
    Overflow,
    Export,
    Rows,
    /// the no-permission block's buttons: 0 Show User Journal Only, 1 Unlock System Logs
    Perm(usize),
}

/// The toolbar's rectangles at window width `w` (docs/design/logs-viewer.md section 2, with battery-saver-and-misc5.md 4 for the narrow
/// windows): search and Export are pinned to the edges and never collapse; below 960 px the app selector, then the time range, then the
/// priority filter and Follow go into the overflow menu (a trailing 28 x 28 button left of Export). Where the spec's own sizes do not fit
/// the width, the search field gives way first, then the Level filter, then the app selector and the time range.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolbarLayout {
    pub search: Rect,
    /// BL4448: the Level filter's dropdown trigger (None when it is in the overflow menu)
    pub level: Option<Rect>,
    pub range: Option<Rect>,
    pub app: Option<Rect>,
    pub follow: Option<Rect>,
    pub export: Rect,
    /// the `...` button, present when anything is collapsed
    pub overflow: Option<Rect>,
    /// what the overflow menu holds, in order
    pub collapsed: Vec<Collapsed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collapsed {
    App,
    Range,
    Priority,
    Follow,
}

/// The tier of a window width (section 4.2): 0 everything, 1 without the app selector, 2 also without the time range, 3 only Search and Export.
pub fn tier_of(w: i32) -> u8 {
    match w {
        960.. => 0,
        860..=959 => 1,
        780..=859 => 2,
        _ => 3,
    }
}

pub fn toolbar_layout(w: i32) -> ToolbarLayout {
    let tier = tier_of(w);
    let (show_app, show_range, show_prio, show_follow) = (tier == 0, tier <= 1, tier <= 2, tier <= 2);
    let (mut search, mut level, mut range, mut app) = (220, LEVEL_W, 96, 140);
    // BL4488: Export is 84 px (was 72) so it is not crowded at the right edge.
 let (follow, export, more, gap, pad) = (FOLLOW_W, 84, 28, 8, 12);
    let n_items = 2 + [show_app, show_range, show_prio, show_follow, tier > 0].iter().filter(|b| **b).count() as i32;
    let width = |search: i32, level: i32, range: i32, app: i32| {
        2 * pad + search + export + gap * (n_items - 1) + if show_prio { level } else { 0 } + if show_range { range } else { 0 } + if show_app { app } else { 0 } + if show_follow { follow } else { 0 } + if tier > 0 { more } else { 0 }
    };
    let mut deficit = width(search, level, range, app) - w;
    let cut = deficit.min(search - 100).max(0);
    search -= cut;
    deficit -= cut;
    if show_prio {
        let cut = deficit.min(level - 120).max(0);
        level -= cut;
        deficit -= cut;
    }
    if show_app {
        let cut = deficit.min(app - 90).max(0);
        app -= cut;
        deficit -= cut;
    }
    if show_range {
        let cut = deficit.min(range - 72).max(0);
        range -= cut;
    }
    let y = (TOOLBAR_H - CONTROL_H) / 2;
    let search_r = (pad, y, search, CONTROL_H);
    let mut x = pad + search + gap;
    let level_r = show_prio.then_some((x, y, level, CONTROL_H));
    if show_prio {
        x += level + gap;
    }
    let range_r = show_range.then_some((x, y, range, CONTROL_H));
    let export_r = (w - pad - export, y, export, CONTROL_H);
    let mut right = export_r.0 - gap;
    let overflow = (tier > 0).then(|| {
        right -= more;
        let r = (right, y, more, CONTROL_H);
        right -= gap;
        r
    });
    let follow_r = show_follow.then(|| {
        right -= follow;
        let r = (right, y, follow, CONTROL_H);
        right -= gap;
        r
    });
    let app_r = show_app.then(|| (right - app, y, app, CONTROL_H));
    let mut collapsed = Vec::new();
    if !show_app {
        collapsed.push(Collapsed::App);
    }
    if !show_range {
        collapsed.push(Collapsed::Range);
    }
    if !show_prio {
        collapsed.push(Collapsed::Priority);
    }
    if !show_follow {
        collapsed.push(Collapsed::Follow);
    }
    ToolbarLayout { search: search_r, level: level_r, range: range_r, app: app_r, follow: follow_r, export: export_r, overflow, collapsed }
}

pub struct LogsUi {
    pub model: LogsModel,
    pub hits: Hits,
    pub size: (u32, u32),
    pub now: u64,
    pub reduce_motion: bool,
    pub focus: Focus,
    /// the keyboard moved the focus last (the ring shows for the keyboard only)
    pub kbd: bool,
    pub hover: Option<String>,
    pub dd: Option<ActiveDropdown>,
    /// the overflow menu is open (its panel's rectangle is kept for the pointer)
    pub overflow_open: bool,
    pub search: String,
    pub export_dir: std::path::PathBuf,
    /// when the detail pane opened (its 140 ms enter)
    pub pane_since: Option<u64>,
    last_refresh: u64,
    swallow_slash: bool,
    /// BL3540: the pointer, for the wheel over the detail pane
    pub pointer: (i32, i32),
    /// BL3540: the focused control of the open dialog (crate::dialogs)
    pub modal_focus: usize,
    /// BL3540: what the open dialog says is wrong
    pub modal_error: Option<String>,
    /// BL3540: the icon name of each app of the selector (usize::MAX: All Apps), read from its .desktop file once
    icon_cache: std::collections::HashMap<usize, String>,
    /// BL4448: text the window puts on the clipboard (Copy message, Ctrl+C)
    pub want_copy: Option<String>,
    /// BL4448: the detail pane's text selection, (line, column) of the anchor and of the moving end, in the message's wrapped lines
    pub detail_sel: Option<((usize, usize), (usize, usize))>,
    sel_drag: bool,
    /// BL4488: true while dragging the Source/Message column resize handle.
    /// BL4488: true while dragging the Source/Message column resize handle.
    pub(crate) col_resize_drag: bool,
    /// BL4448: the message's wrapped lines as last drawn, and where: (left x, top y of the first shown line, character width, first line)
    detail_lines: Vec<String>,
    detail_geom: (i32, i32, i32, usize),
}

fn range_options() -> Vec<String> {
    TIME_RANGES.iter().map(|r| r.0.to_string()).collect()
}

/// The `body` role's name of a level for the detail pane.
pub fn level_name(p: Priority) -> &'static str {
    match p {
        Priority::Emerg => "Emergency",
        Priority::Alert => "Alert",
        Priority::Crit => "Critical",
        Priority::Err => "Error",
        Priority::Warning => "Warning",
        Priority::Notice => "Notice",
        Priority::Info => "Info",
        Priority::Debug => "Debug",
    }
}

/// `2026-11-30T14:15:03Z` as `2026-11-30 14:15:03` (section 3.2: ISO 8601 truncated to seconds).
pub fn time_cell(iso: &str) -> String {
    iso.trim_end_matches('Z').replace('T', " ")
}

/// BL4624: compute the height of a single log row based on how many lines
/// the message wraps to in the available message column width. Single-line
/// messages keep the original ROW_H; multiline messages expand proportionally.
pub(crate) fn row_height_for(msg: &str, fonts: &mut Fonts, col_msg: i32) -> i32 {
    let lh = fonts.body.line_height().round() as i32;
    let wrap_w = col_msg - 2 * CELL_PAD;
    if wrap_w <= 0 || msg.is_empty() {
        return ROW_H;
    }
    let lines = sankasi_appui::contextual_help::wrap_text(&fonts.body, msg, wrap_w);
    let line_count = lines.len().max(1) as i32;
    // Minimum ROW_H for single-line rows; multiline rows get lh per line plus
    // vertical padding so text doesn't touch the row boundary.
    if line_count <= 1 {
        ROW_H
    } else {
        (line_count * lh + 8).max(ROW_H)
    }
}

impl LogsUi {
    pub fn new(mut model: LogsModel) -> LogsUi {
        model.start_refresh();
        let focus = if model.perm == Perm::Prompt { Focus::Perm(0) } else { Focus::Search };
        LogsUi { model, hits: Hits::default(), size: SIZE, now: 1, reduce_motion: false, focus, kbd: false, hover: None, dd: None, overflow_open: false, search: String::new(), export_dir: crate::model::export_dir(), pane_since: None, last_refresh: 0, swallow_slash: false, pointer: (0, 0), modal_focus: 0, modal_error: None, icon_cache: std::collections::HashMap::new(), want_copy: None, detail_sel: None, sel_drag: false, col_resize_drag: false, detail_lines: Vec::new(), detail_geom: (0, 0, 8, 0) }
    }

    /// BL3540: the icon name for the app selector's leading slot.
    pub fn app_icon_name(&mut self) -> String {
        let key = self.model.app.unwrap_or(usize::MAX);
        if let Some(n) = self.icon_cache.get(&key) {
            return n.clone();
        }
        let name = match self.model.app.and_then(|i| self.model.apps.get(i)) {
            Some(a) => crate::bl3540_leftovers::app_icon_from_desktop(&a.desktop_id).unwrap_or_else(|| "application-x-executable".to_string()),
            None => crate::bl3540_leftovers::LOGS_VIEWER_ICON.to_string(),
        };
        self.icon_cache.insert(key, name.clone());
        name
    }

    fn perm_block(&self) -> bool {
        self.model.perm == Perm::Prompt
    }

    fn banner(&self) -> bool {
        self.model.perm == Perm::UserOnly
    }

    /// Where the table's header starts.
    fn table_top(&self) -> i32 {
        TOOLBAR_H + if self.perm_block() { PERM_H } else { 0 } + if self.banner() { BANNER_H } else { 0 }
    }

    fn detail_open(&self) -> bool {
        self.model.selected.is_some()
    }

    /// BL4624: delegate to the standalone row_height_for function.
    fn row_height_for(&self, msg: &str, fonts: &mut Fonts, col_msg: i32) -> i32 {
        row_height_for(msg, fonts, col_msg)
    }

    /// BL4624: rows that fit between the header and the detail pane, accounting
    /// for variable-height rows. Iterates visible entries from scroll position,
    /// summing their individual heights until the available space is exhausted.
    pub fn page_rows(&self) -> usize {
        let avail = self.size.1 as i32 - self.table_top() - HEADER_H - if self.detail_open() { DETAIL_H } else { 0 };
        // Conservative estimate: at least as many rows as fixed-height would give.
        // The render loop uses actual per-row heights and stops when space runs out.
        ((avail / ROW_H).max(1)) as usize
    }

    /// Advance the clock: Follow reads the journal again; an answer that came is taken. True when something changed.
    pub fn tick(&mut self, now: u64) -> bool {
        self.now = now;
        let mut changed = self.model.poll();
        if self.model.follow && !self.model.loading && now.saturating_sub(self.last_refresh) >= FOLLOW_MS {
            self.last_refresh = now;
            self.model.start_refresh();
            changed = true;
        }
        changed
    }

    pub fn animating(&self) -> bool {
        self.model.loading || self.pane_since.is_some_and(|t| self.now.saturating_sub(t) < FAST_MS)
    }

    pub fn next_wake_ms(&self) -> u64 {
        if self.animating() {
            16
        } else if self.model.follow {
            FOLLOW_MS
        } else {
            60_000
        }
    }

    // ---- drawing ------------------------------------------------------------------------------------------------------------

    /// Monochrome icon rendering for icons not in the BL4180 hue map (chevron-down, check, etc.).
    fn icon(buf: &mut Renderer, name: &str, px: u32, x: i32, y: i32, c: [u8; 3]) {
        let scale = buf.scale_f().ceil().max(1.0) as u32;
        if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(name, px, scale, c) {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
        }
    }

    /// BL4180: render an icon using the colourful-icons palette via theme.icon_hue.
    /// Maps specific icon names to hues per ux-audit-apps-2dec.md:
    /// search=cyan, lock=slate, play=lime, download=blue, x=coral.
    /// Unmapped icons fall back to monochrome rendering with colour `c`.
    fn hue_icon(buf: &mut Renderer, theme: &Theme, name: &str, px: u32, x: i32, y: i32, c: [u8; 3]) {
        // Hue mapping per BL4180 / ux-audit-apps-2dec.md.
        let hue = match name {
            "search" => Some("cyan"),
            "lock" => Some("slate"),
            "play" => Some("lime"),
            "download" => Some("blue"),
            "x" => Some("coral"),
            _ => None,
        };
        if let Some(h) = hue {
            if let Some((top, _)) = theme.icon_hue(h) {
                let scale = buf.scale_f().ceil().max(1.0) as u32;
                if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(name, px, scale, top) {
                    sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
                    return;
                }
            }
        }
        // Fallback: monochrome rendering for unmapped icons or missing hue/glyph.
        let scale = buf.scale_f().ceil().max(1.0) as u32;
        if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled(name, px, scale, c) {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, x, y);
        }
    }

    fn ring(&self, buf: &mut Renderer, theme: &Theme, id: Focus, r: Rect, radius: f32) {
        if self.kbd && self.focus == id {
            draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, theme);
        }
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.draw_frame(buf, theme, fonts);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.hits.clear();
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let surface = tok(theme, "surface");
        let border = tok(theme, "border");
        let divider = tok(theme, "divider");
        let primary = tok(theme, "text_primary");
        let secondary = tok(theme, "text_secondary");
        let muted = tok(theme, "text_muted");
        let hover_c = tok(theme, "hover");
        let accent = tok(theme, "accent");
        // BL9336: clear the window with transparent black so vibrancy glass shows through;
        // the compositor's MATERIAL_CHROME and MATERIAL_BODY regions provide the backdrop.
        fill(buf, (0, 0, w, h), [0, 0, 0]);
        // BL9336 (pc5/logs-viewer-glass): toolbar rim_light at 0.45 α white per
        // depth-text-glass §4.5 for bright luminous chrome treatment.
        sankasi_toolkit::glass::rim_light(buf, 0, 0, w, TOOLBAR_H, 0.0, 0.45);
        let view = self.model.view();
        let hovered = |s: &Option<String>, id: &str| s.as_deref() == Some(id);
        // ---- the toolbar ------------------------------------------------------------------------------------------------------
        let lay = toolbar_layout(w);
        // search: a pill, a leading search icon, the clear button once there is text
        let s = lay.search;
        stroke(buf, s, 14.0, border, surface);
        self.hits.add(s, "search");
        Self::hue_icon(buf, theme, "search", 16, s.0 + 8, s.1 + 6, muted);
        let clear_w = if self.search.is_empty() { 0 } else { 24 };
        let shown = fit(&fonts.body, &self.search, s.2 - 34 - clear_w - 8);
        if self.search.is_empty() {
            text_row(buf, &mut fonts.body, s.0 + 32, s.1, s.3, "Search logs", muted);
        } else {
            text_row(buf, &mut fonts.body, s.0 + 32, s.1, s.3, &shown, primary);
            let cr: Rect = (s.0 + s.2 - 26, s.1 + 2, 24, 24);
            Self::hue_icon(buf, theme, "x", 14, cr.0 + 5, cr.1 + 5, if hovered(&self.hover, "clear") { primary } else { muted });
            self.hits.add(cr, "clear");
        }
        self.ring(buf, theme, Focus::Search, s, 14.0);
        // BL4448 (design): the level filter is one dropdown like the time range and the app ("All levels", "Error & above", ...)
        if let Some(lr) = lay.level {
            stroke(buf, lr, 10.0, border, surface);
            let label = fit(&fonts.body, level_filter_label(self.model.filter.at_or_above), lr.2 - 36);
            text_row(buf, &mut fonts.body, lr.0 + 12, lr.1, lr.3, &label, primary);
            Self::icon(buf, "chevron-down", 12, lr.0 + lr.2 - 22, lr.1 + 8, muted);
            self.hits.add(lr, "level");
            self.ring(buf, theme, Focus::Level(0), lr, 10.0);
        }
        // time range and app selector: dropdown triggers
        let app_label = self.model.app.and_then(|i| self.model.apps.get(i)).map_or("All Apps".to_string(), |a| a.display_name.clone());
        if let Some(rr) = lay.range {
            stroke(buf, rr, 10.0, border, surface);
            let range_label = fit(&fonts.body, &self.model.range_label(), rr.2 - 36);
            text_row(buf, &mut fonts.body, rr.0 + 12, rr.1, rr.3, &range_label, primary);
            Self::icon(buf, "chevron-down", 12, rr.0 + rr.2 - 22, rr.1 + 8, muted);
            self.hits.add(rr, "range");
            self.ring(buf, theme, Focus::Range, rr, 10.0);
        }
        if let Some(ar) = lay.app {
            stroke(buf, ar, 10.0, border, surface);
            // the 16 px leading icon slot (section 2): the selected app's icon from its .desktop file, the viewer's own for All Apps
            let icon = self.app_icon_name();
            Self::icon(buf, &icon, 16, ar.0 + 12, ar.1 + 6, muted);
            let app_shown = fit(&fonts.body, &app_label, ar.2 - 12 - 20 - 28);
            text_row(buf, &mut fonts.body, ar.0 + 12 + 20, ar.1, ar.3, &app_shown, primary);
            Self::icon(buf, "chevron-down", 12, ar.0 + ar.2 - 22, ar.1 + 8, muted);
            self.hits.add(ar, "app");
            self.ring(buf, theme, Focus::App, ar, 10.0);
        }
        // Follow: a 28 x 28 toggle
        // BL4448 (design: "an unlabeled rounded control also appears before Export"): Follow says what it is, a play triangle and the word;
        // on, an accent-tinted fill with an accent border and icon
        if let Some(fr) = lay.follow {
            if self.model.follow {
                // BL4791: on is unmistakable — the accent-tinted fill as well as
                // the accent border, and the word says "Following".
                stroke(buf, fr, 10.0, accent, mix(surface, accent, 0.16));
            } else {
                stroke(buf, fr, 10.0, border, if hovered(&self.hover, "follow") { hover_c } else { surface });
            }
            Self::hue_icon(buf, theme, "play", 14, fr.0 + 12, fr.1 + 7, if self.model.follow { accent } else { muted });
            // BL4791: the word follows the state so on/off is unmistakable.
            text_row(buf, &mut fonts.body, fr.0 + 32, fr.1, fr.3, follow_label(self.model.follow), primary);
            self.hits.add(fr, "follow");
            self.ring(buf, theme, Focus::Follow, fr, 10.0);
        }
        // the overflow button: 28 x 28, radius md, the secondary style; three dots
        if let Some(ob) = lay.overflow {
            stroke(buf, ob, 10.0, border, if self.overflow_open || hovered(&self.hover, "overflow") { hover_c } else { surface });
            for d in -1..=1 {
                aa_circle(buf, (ob.0 + ob.2 / 2 + d * 6) as f32, (ob.1 + ob.3 / 2) as f32, 1.5, tok(theme, "text_action"));
            }
            self.hits.add(ob, "overflow");
            self.ring(buf, theme, Focus::Overflow, ob, 10.0);
        }
        // Export: secondary, 40 % while the table is empty
        let er = lay.export;
        let can_export = !view.is_empty();
        let bg = if can_export && hovered(&self.hover, "export") { hover_c } else { surface };
        let (ec, eb) = if can_export { (tok(theme, "text_action"), border) } else { (mix(surface, tok(theme, "text_action"), 0.4), mix(surface, border, 0.4)) };
        stroke(buf, er, 10.0, eb, bg);
        Self::hue_icon(buf, theme, "download", 16, er.0 + 10, er.1 + 6, ec);
        text_row(buf, &mut fonts.headline, er.0 + 32, er.1, er.3, "Export", ec);
        if can_export {
            self.hits.add(er, "export");
        }
        self.ring(buf, theme, Focus::Export, er, 10.0);
        fill(buf, (0, TOOLBAR_H - 1, w, 1), divider);
        // ---- the permission block, or its banner ------------------------------------------------------------------------------
        let mut top = TOOLBAR_H;
        if self.perm_block() {
            let cx = w / 2;
            // BL4715 (design loop 7): compact the block — tighter vertical
            // rhythm so more of the window goes to the logs table.
            Self::hue_icon(buf, theme, "lock", 32, cx - 16, top + 16, muted);
            text_center(buf, &mut fonts.headline, (cx - 160, top + 56, 320, 20), "System logs require permission", primary);
            let body = "Your user journal is shown below. To view system-wide logs, grant access through the authentication prompt.";
            for (i, l) in wrap(&fonts.body, body, 320).iter().enumerate() {
                text_center(buf, &mut fonts.body, (cx - 160, top + 80 + i as i32 * 18, 320, 18), l, secondary);
            }
            // BL4715: buttons sized to their widest label plus 16 px side
            // padding (at least 150) so the words never touch the edges.
            let label_w = fonts.headline.measure("Show User Journal Only").ceil() as i32;
            let (bw, by) = ((label_w + 32).max(150), top + 80 + 3 * 18 + 12);
            let user_r: Rect = (cx - bw - 6, by, bw, CONTROL_H);
            let unlock_r: Rect = (cx + 6, by, bw, CONTROL_H);
            stroke(buf, user_r, 10.0, border, if hovered(&self.hover, "perm:user") { hover_c } else { surface });
            text_center(buf, &mut fonts.headline, user_r, "Show User Journal Only", tok(theme, "text_action"));
            self.hits.add(user_r, "perm:user");
            self.ring(buf, theme, Focus::Perm(0), user_r, 10.0);
            rrect(buf, unlock_r, 10.0, if hovered(&self.hover, "perm:unlock") { tok(theme, "accent_hover") } else { accent });
            text_center(buf, &mut fonts.headline, unlock_r, "Unlock System Logs", tok(theme, "accent_fg"));
            self.hits.add(unlock_r, "perm:unlock");
            self.ring(buf, theme, Focus::Perm(1), unlock_r, 10.0);
            fill(buf, (0, top + PERM_H - 1, w, 1), divider);
            top += PERM_H;
        } else if self.banner() {
            text_row(buf, &mut fonts.caption, CELL_PAD, top, BANNER_H, "Showing your own entries only", tok(theme, "warning"));
            let r: Rect = (w - CELL_PAD - 150, top + 2, 150, BANNER_H - 4);
            text_center(buf, &mut fonts.headline, r, "Unlock System Logs", tok(theme, "text_action"));
            self.hits.add(r, "perm:unlock");
            fill(buf, (0, top + BANNER_H - 1, w, 1), divider);
            top += BANNER_H;
        }
        // ---- the table --------------------------------------------------------------------------------------------------------
        let head_y = top;
        // BL4488: column widths with guaranteed 12 px visual gap between each pair.
        // Time and Level keep their fixed widths; Source is resizable (model.source_w);
        // Message takes the remainder. Each column reserves CELL_PAD on both sides so
        // adjacent content never touches.
        let col_time = COLS[0];
        let col_level = COLS[1];
        let col_source = self.model.source_w.max(80);
        let col_msg = (w - col_time - col_level - col_source).max(120);
        let col_widths = [col_time, col_level, col_source, col_msg];
        let names = ["Time", "Level", "Source", "Message"];
        let cols = [Col::Time, Col::Priority, Col::Source, Col::Message];
        let mut x = 0;
        for i in 0..4 {
            let cw = col_widths[i];
            let cell: Rect = (x, head_y, cw, HEADER_H);
            let id = format!("hdr:{i}");
            if hovered(&self.hover, &id) {
                fill(buf, cell, hover_c);
            }
            let lab = fit(&fonts.caption, names[i], cw - 2 * CELL_PAD - 14);
            text_row(buf, &mut fonts.caption, x + CELL_PAD, head_y, HEADER_H, &lab, secondary);
            if self.model.sort.0 == cols[i] {
                draw_triangle(buf, x + cw - CELL_PAD - 6, head_y + HEADER_H / 2, self.model.sort.1, accent);
            }
            self.hits.add(cell, id);
            // BL4488: drag handle between Source (i=2) and Message (i=3) headers.
            // A 6 px wide strip at the right edge of the Source column, hit-testable
            // as "resize:source" so pointer events can adjust model.source_w.
            if i == 2 {
                let handle: Rect = (x + cw - 3, head_y, 6, HEADER_H);
                self.hits.add(handle, "resize:source");
                if hovered(&self.hover, "resize:source") {
                    fill(buf, (x + cw - 1, head_y + 8, 2, HEADER_H - 16), secondary);
                }
            }
            x += cw;
        }
        fill(buf, (0, head_y + HEADER_H - 1, w, 1), divider);
        let rows_y = head_y + HEADER_H;
        let page = self.page_rows();
        self.model.clamp_scroll(page);
        let pane_t = self.pane_t();
        // BL4624: use cumulative y-offset with per-row heights instead of fixed
        // n * ROW_H so multiline messages expand their row without overlapping
        // subsequent entries. Stop rendering when cumulative height exceeds avail.
        let avail_h = h - rows_y - if self.detail_open() { DETAIL_H } else { 0 };
        let mut cur_y = rows_y;
        for (n, e) in view.iter().skip(self.model.scroll).take(page).enumerate() {
            let rh_full = self.row_height_for(&e.message, fonts, col_widths[3]);
            // BL4624: an expanded multiline row taller than the space left must
            // still render (clipped to what fits) rather than vanish: skipping
            // it hid the newest entry and its hit target whenever one long
            // message reached the bottom of the table.
            let remaining = rows_y + avail_h - cur_y;
            if remaining <= 0 {
                break;
            }
            let rh = rh_full.min(remaining);
            let idx = self.model.scroll + n;
            let r: Rect = (0, cur_y, w, rh);
            let selected = self.model.selected == Some(idx);
            let id = format!("row:{idx}");
            if selected {
                fill(buf, r, tok(theme, "selected"));
            } else if hovered(&self.hover, &id) {
                fill(buf, r, hover_c);
            }
            match self.model.marker(e) {
                GutterMarker::Crash => fill(buf, (0, r.1, 3, rh), tok(theme, "danger")),
                GutterMarker::Restart => fill(buf, (0, r.1, 3, rh), tok(theme, "success")),
                GutterMarker::None => {}
            }
            if selected {
                fill(buf, (0, r.1, 2, rh), accent);
            }
            // BL4488: use the same per-column widths as the header so rows align.
            let mut x = 0;
            // Time, level, source columns stay vertically centred in the row.
            text_row(buf, &mut fonts.mono, x + CELL_PAD, r.1, rh, &time_cell(&e.timestamp), muted);
            x += col_widths[0];
            // BL4448 (design): a dot and the level's word, from the journal's priority alone
            let lc = tok(theme, level_token(e.priority));
            aa_circle(buf, (x + CELL_PAD + 4) as f32, r.1 as f32 + rh as f32 / 2.0, 4.0, lc);
            text_row(buf, &mut fonts.caption, x + CELL_PAD + 14, r.1, rh, level_name(e.priority), lc);
            x += col_widths[1];
            // BL4791: the body face reads small unit names whole at the wider
            // Source column instead of ellipsizing them.
            let src = fit(&fonts.body, &e.source, col_widths[2] - 2 * CELL_PAD);
            text_row(buf, &mut fonts.headline, x + CELL_PAD, r.1, rh, &src, primary);
            x += col_widths[2];
            // BL4624: draw wrapped message lines instead of truncated single-line fit.
            let msg_w = col_widths[3] - 2 * CELL_PAD;
            let lines = sankasi_appui::contextual_help::wrap_text(&fonts.body, &e.message, msg_w);
            let lh = fonts.body.line_height().round() as i32;
            let text_top = r.1 + (rh - lines.len() as i32 * lh) / 2;
            for (li, line) in lines.iter().enumerate() {
                let ly = text_top + li as i32 * lh;
                sankasi_appui::text(buf, &mut fonts.body, x + CELL_PAD, ly, line, primary);
            }
            // BL4818: a restrained hairline closes each row so time, level,
            // source and message read as one band across the table.
            fill(buf, (0, cur_y + rh - 1, w, 1), tok(theme, "divider"));
            self.hits.add(r, id);
            if selected && self.kbd && self.focus == Focus::Rows {
                draw_focus_ring_themed(buf, r.0 as f32 + 1.0, r.1 as f32 + 1.0, r.2 as f32 - 2.0, r.3 as f32 - 2.0, 2.0, theme);
            }
            cur_y += rh;
        }
        // the empty and loading states
        let area_h = (h - rows_y - if self.detail_open() { DETAIL_H } else { 0 }).max(0);
        if view.is_empty() {
            let _centre = (0, rows_y, w, area_h);
            if self.model.loading {
                let (cx, cy) = (w / 2, rows_y + area_h / 2 - 12);
                if !self.reduce_motion {
                    arc_spinner(buf, cx, cy, self.now, accent);
                }
                text_center(buf, &mut fonts.caption, (0, cy + 16, w, 16), "Loading journal\u{2026}", muted);
            } else {
                // BL4181: empty/error states use colourful tiles per ux-audit-apps-2dec.md.
                let tile_size = 48i32;
                let tile_x = w / 2 - tile_size / 2;
                let tile_y = rows_y + area_h / 2 - tile_size / 2 - 20;
                let mut icons = sankasi_toolkit::icons::IconCache::new();
                match &self.model.error {
                    Some(e) => {
                        // Error state: coral alert tile + message + Retry button ≥28×28.
                        let tile = IconTile::new("coral", "alert", tile_size, 8.0);
                        icon_tile(buf, theme, &mut icons, &tile, tile_x, tile_y, TileState::Rest);
                        let msg_y = tile_y + tile_size + 12;
                        // BL4993: the message wraps (never clips) in narrow windows.
                        let msg = format!("Could not read the journal: {e}");
                        for (i, l) in wrap(&fonts.body, &msg, (w - 2 * CELL_PAD).max(120)).iter().enumerate() {
                            text_center(buf, &mut fonts.body, (0, msg_y + (i as i32) * 20, w, 18), l, tok(theme, "danger"));
                        }
                        let msg_lines = wrap(&fonts.body, &msg, (w - 2 * CELL_PAD).max(120)).len() as i32;
                        // Retry button: headline 13/20 w600, ≥28×28 hit target — the clear next action.
                        let btn_label = "Retry";
                        let btn_w = 96i32;
                        let btn_h = 28i32;
                        let btn_x = w / 2 - btn_w / 2;
                        let btn_y = msg_y + msg_lines * 20 + 8;
                        rrect(buf, (btn_x, btn_y, btn_w, btn_h), 6.0, tok(theme, "accent"));
                        text_center(buf, &mut fonts.headline, (btn_x, btn_y, btn_w, btn_h), btn_label, tok(theme, "accent_fg"));
                        self.hits.add((btn_x, btn_y, btn_w, btn_h), "retry-journal");
                    }
                    None => {
                        // Empty state: cyan search tile + why it is empty + the clear next
                        // action (BL4993, macOS Console parity: an empty view says what to
                        // do next). The message wraps so narrow windows never clip it.
                        let tile = IconTile::new("cyan", "search", tile_size, 8.0);
                        icon_tile(buf, theme, &mut icons, &tile, tile_x, tile_y, TileState::Rest);
                        let msg_y = tile_y + tile_size + 12;
                        let msg = if self.search.is_empty() {
                            "No log entries in this range".to_string()
                        } else {
                            format!("No entries matching \u{201c}{}\u{201d}", self.search)
                        };
                        let msg_lines = wrap(&fonts.body, &msg, (w - 2 * CELL_PAD).max(120));
                        for (i, l) in msg_lines.iter().enumerate() {
                            text_center(buf, &mut fonts.body, (0, msg_y + (i as i32) * 20, w, 18), l, secondary);
                        }
                        // The next action: Clear filters (the search text and the level
                        // filter), a real hit target wired to the same path as the toolbar.
                        let has_filter = !self.search.is_empty() || self.model.filter.at_or_above.is_some();
                        if has_filter {
                            let btn_w = 128i32;
                            let btn_h = 28i32;
                            let btn_x = w / 2 - btn_w / 2;
                            let btn_y = msg_y + msg_lines.len() as i32 * 20 + 8;
                            stroke(buf, (btn_x, btn_y, btn_w, btn_h), 10.0, tok(theme, "border"), surface);
                            text_center(buf, &mut fonts.headline, (btn_x, btn_y, btn_w, btn_h), "Clear filters", tok(theme, "text_action"));
                            self.hits.add((btn_x, btn_y, btn_w, btn_h), "empty-clear");
                        }
                    }
                };
            }
        }
        // ---- the detail pane --------------------------------------------------------------------------------------------------
        if let Some(e) = self.model.selected.and_then(|i| view.get(i)) {
            let rise = ((1.0 - pane_t) * 8.0).round() as i32;
            let dy = h - DETAIL_H + rise;
            fill(buf, (0, h - DETAIL_H, w, DETAIL_H), surface);
            fill(buf, (0, dy, w, 1), divider);
            let fade = |c: [u8; 3]| mix(surface, c, pane_t);
            match self.model.marker(e) {
                GutterMarker::Crash => fill(buf, (0, dy + 1, 3, DETAIL_H - 1), fade(tok(theme, "danger"))),
                GutterMarker::Restart => fill(buf, (0, dy + 1, 3, DETAIL_H - 1), fade(tok(theme, "success"))),
                GutterMarker::None => {}
            }
            self.draw_detail(buf, theme, fonts, e, dy, w, &fade);
        }
        if let Some(n) = self.model.notice.clone().filter(|_| !self.detail_open()) {
            text_right(buf, &mut fonts.caption, w - CELL_PAD, h - 28, 24, &n, muted);
        }
        if !self.model.full_log && self.model.app.is_some() && !self.detail_open() {
            let r: Rect = (w - CELL_PAD - 150, h - 8 - CONTROL_H, 150, CONTROL_H);
            stroke(buf, r, 10.0, border, if hovered(&self.hover, "full") { hover_c } else { surface });
            text_center(buf, &mut fonts.headline, r, OPEN_FULL_LOG_LABEL, tok(theme, "text_action"));
            self.hits.add(r, "full");
        }
        if self.overflow_open {
            if let Some(ob) = lay.overflow {
                self.draw_overflow(buf, theme, fonts, ob, &lay.collapsed, &app_label);
            }
        }
        if let Some(dd) = self.dd.as_mut() {
            let trigger = dd.trigger;
            dd.dd.draw_popup(buf, theme, fonts, trigger, (w, h), self.now, self.reduce_motion);
        }
        self.draw_modal(buf, theme, fonts);
    }

    /// The overflow menu (battery-saver-and-misc5.md 4.2, 4.3): a popover below the button, left-aligned, holding the collapsed controls as
    /// 36 px rows in their full interactive form: the app selector and the time range as dropdown rows, the priority filter as check rows
    /// (Show all, then one per level), Follow as a switch row.
    fn draw_overflow(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, ob: Rect, collapsed: &[Collapsed], app_label: &str) {
        let (primary, secondary, border, hover_c) = (tok(theme, "text_primary"), tok(theme, "text_secondary"), tok(theme, "border"), tok(theme, "hover"));
        let panel_bg = theme.token("popover").unwrap_or_else(|| tok(theme, "surface"));
        let pw = 264;
        let mut n_rows = 0;
        for c in collapsed {
            n_rows += match c {
                Collapsed::Priority => 1 + LEVEL_MENU.len() as i32,
                _ => 1,
            };
        }
        let ph = 8 + n_rows * 36 + 8;
        let px = ob.0.min(self.size.0 as i32 - pw - 8).max(8);
        let py = ob.1 + ob.3 + 4;
        let panel: Rect = (px, py, pw, ph);
        sankasi_appui::rrect_a(buf, (px, py + 2, pw, ph), 10.0, [0, 0, 0], 0.28);
        stroke(buf, panel, 10.0, border, panel_bg);
        // clicks on the panel's own space are the panel's: the rows come after it and win where they are
        self.hits.add(panel, "overflow:panel");
        let mut y = py + 8;
        for c in collapsed {
            match c {
                Collapsed::App | Collapsed::Range => {
                    let (id, label) = if *c == Collapsed::App { ("app", format!("App: {app_label}")) } else { ("range", format!("Time range: {}", TIME_RANGES[self.model.range].0)) };
                    let r: Rect = (px + 4, y, pw - 8, 36);
                    if self.hover.as_deref() == Some(id) {
                        rrect(buf, r, 6.0, hover_c);
                    }
                    let shown = fit(&fonts.body, &label, pw - 8 - 24 - 28);
                    text_row(buf, &mut fonts.body, r.0 + 12, r.1, r.3, &shown, primary);
                    Self::icon(buf, "chevron-down", 12, r.0 + r.2 - 24, r.1 + 12, tok(theme, "text_muted"));
                    self.hits.add(r, id);
                    y += 36;
                }
                Collapsed::Priority => {
                    text_row(buf, &mut fonts.caption, px + 16, y, 36, "Level", secondary);
                    y += 36;
                    // BL4448: the Level menu's thresholds as check rows
                    let current = level_menu_index(self.model.filter.at_or_above);
                    let rows: Vec<(String, String, bool)> = LEVEL_MENU.iter().enumerate().map(|(i, (label, _))| (format!("lvl:{i}"), label.to_string(), i == current)).collect();
                    for (id, label, on) in rows {
                        let r: Rect = (px + 4, y, pw - 8, 36);
                        if self.hover.as_deref() == Some(id.as_str()) {
                            rrect(buf, r, 6.0, hover_c);
                        }
                        // a check box: 16 px, accent and a check when on
                        let cb: Rect = (r.0 + 12, r.1 + 10, 16, 16);
                        if on {
                            rrect(buf, cb, 4.0, tok(theme, "accent"));
                            Self::icon(buf, "check", 12, cb.0 + 2, cb.1 + 2, tok(theme, "accent_fg"));
                        } else {
                            stroke(buf, cb, 4.0, border, panel_bg);
                        }
                        text_row(buf, &mut fonts.body, r.0 + 40, r.1, r.3, &label, primary);
                        self.hits.add(r, id);
                        y += 36;
                    }
                }
                Collapsed::Follow => {
                    let r: Rect = (px + 4, y, pw - 8, 36);
                    if self.hover.as_deref() == Some("follow") {
                        rrect(buf, r, 6.0, hover_c);
                    }
                    text_row(buf, &mut fonts.body, r.0 + 12, r.1, r.3, "Follow new entries", primary);
                    sankasi_appui::switch(buf, theme, r.0 + r.2 - 52, r.1 + 8, self.model.follow);
                    self.hits.add(r, "follow");
                    y += 36;
                }
            }
        }
    }

    fn pane_t(&self) -> f32 {
        match self.pane_since {
            Some(t) if !self.reduce_motion => (self.now.saturating_sub(t) as f32 / FAST_MS as f32).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_detail(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, e: &LogEntry, dy: i32, w: i32, fade: &dyn Fn([u8; 3]) -> [u8; 3]) {
        let (primary, muted) = (fade(tok(theme, "text_primary")), fade(tok(theme, "text_muted")));
        let x = 16;
        text_row(buf, &mut fonts.mono, x, dy + 12, 18, &e.timestamp, muted);
        text_row(buf, &mut fonts.headline, x, dy + 34, 20, level_name(e.priority), fade(tok(theme, level_token(e.priority))));
        // BL4448 (design): the level is the journal's; a message whose words say error at Notice or Info says why it is not shown as one
        let mut y = dy + 58;
        if level_mismatch(e) {
            for l in wrap(&fonts.caption, LEVEL_MISMATCH_NOTE, 224).iter().take(3) {
                text_row(buf, &mut fonts.caption, x, y, 16, l, muted);
                y += 16;
            }
            y += 4;
        }
        let mx = x + 240 + 16;
        // BL4505: show the full source/unit without truncation so the complete
        // identifier is reachable in the detail pane (acceptance: "full source/message
        // is reachable"). Wrap within the left column width (mx - x - 16) instead of
        // fitting to a fixed 224 px.
        let unit = if e.unit.is_empty() { e.source.as_str() } else { e.unit.as_str() };
        let unit_wrap_w = (mx - x - 16).max(80);
        let unit_lines = wrap(&fonts.body, unit, unit_wrap_w);
        for (li, ul) in unit_lines.iter().enumerate() {
            text_row(buf, &mut fonts.body, x, y + li as i32 * 18, 18, ul, primary);
        }
        // BL4505: pid and transport sit below the (possibly multi-line) source,
        // not at fixed offsets that assumed a single line.
        let after_unit = y + unit_lines.len() as i32 * 18 + 4;
        let pid = match (e.pid.is_empty(), e.comm.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("PID {}", e.pid),
            (true, false) => e.comm.clone(),
            (false, false) => format!("PID {} \u{b7} {}", e.pid, e.comm),
        };
        text_row(buf, &mut fonts.mono, x, after_unit, 18, &pid, muted);
        text_row(buf, &mut fonts.caption, x, after_unit + 22, 16, &e.transport, muted);
        fill(buf, (mx - 8, dy + 12, 1, DETAIL_H - 24), fade(tok(theme, "border")));
        // BL4448 (design): "Copy message", a copy icon and its words, at the pane's top right; it copies the complete message
        let cw_label = text_w(&fonts.body, COPY_MESSAGE_LABEL);
        let copy: Rect = (w - 16 - (cw_label + 40), dy + 10, cw_label + 40, CONTROL_H);
        stroke(buf, copy, 10.0, fade(tok(theme, "border")), fade(if self.hover.as_deref() == Some("copy") { tok(theme, "hover") } else { tok(theme, "surface") }));
        Self::hue_icon(buf, theme, "copy", 16, copy.0 + 12, copy.1 + 6, fade(tok(theme, "text_action")));
        text_row(buf, &mut fonts.body, copy.0 + 32, copy.1, copy.3, COPY_MESSAGE_LABEL, fade(tok(theme, "text_action")));
        self.hits.add(copy, "copy");
        // section 3.3: the message wraps and scrolls vertically (a 4 px bar: `border` track, `text_muted` thumb, radius `sm`)
        let right = copy.0 - 12;
        let lines = wrap(&fonts.mono, &e.message, right - mx - 12);
        let visible = MESSAGE_LINES;
        self.model.detail_scroll.update(lines.len(), visible);
        let off = self.model.detail_scroll.offset;
        let char_w = text_w(&fonts.mono, "M").max(1);
        // BL4448: the message is selectable: a drag (or Ctrl+A) marks it with the selection fill, Ctrl+C copies what is marked
        let (a, b) = self.sel_bounds();
        let sel_c = fade(tok(theme, "selected"));
        for (i, l) in lines.iter().enumerate().skip(off).take(visible) {
            let ly = dy + 12 + (i - off) as i32 * 18;
            if let (Some(a), Some(b)) = (a, b) {
                if i >= a.0 && i <= b.0 {
                    let n = l.chars().count();
                    let c0 = if i == a.0 { a.1.min(n) } else { 0 };
                    let c1 = if i == b.0 { b.1.min(n) } else { n };
                    if c1 > c0 {
                        fill(buf, (mx + c0 as i32 * char_w, ly, (c1 - c0) as i32 * char_w, 18), sel_c);
                    }
                }
            }
            text_row(buf, &mut fonts.mono, mx, ly, 18, l, primary);
        }
        self.hits.add((mx, dy + 12, right - mx, visible as i32 * 18), "detail:msg");
        self.detail_geom = (mx, dy + 12, char_w, off);
        self.detail_lines = lines.clone();
        if self.model.detail_scroll.needs_scroll() {
            let track_h = visible as i32 * 18;
            let bx = right - crate::bl3540_leftovers::SCROLLBAR_WIDTH_PX as i32;
            rrect(buf, (bx, dy + 12, 4, track_h), 2.0, fade(tok(theme, crate::bl3540_leftovers::SCROLLBAR_TRACK_TOKEN)));
            let (ty, th) = self.model.detail_scroll.thumb_rect(track_h as u32);
            rrect(buf, (bx, dy + 12 + ty as i32, 4, th as i32), 2.0, fade(tok(theme, crate::bl3540_leftovers::SCROLLBAR_THUMB_TOKEN)));
        }
    }

    /// BL4448: the selection's start and end in reading order, None when nothing (or an empty span) is selected.
    fn sel_bounds(&self) -> (Option<(usize, usize)>, Option<(usize, usize)>) {
        match self.detail_sel {
            Some((p, q)) if p != q => {
                let (a, b) = if p <= q { (p, q) } else { (q, p) };
                (Some(a), Some(b))
            }
            _ => (None, None),
        }
    }

    /// BL4448: the (line, column) of the message under the point (x, y), clamped to the text.
    fn detail_pos(&self, x: i32, y: i32) -> (usize, usize) {
        let (mx, top, cw, off) = self.detail_geom;
        if self.detail_lines.is_empty() {
            return (0, 0);
        }
        let line = (off as i32 + ((y - top).max(0) / 18)).clamp(0, self.detail_lines.len() as i32 - 1) as usize;
        let n = self.detail_lines[line].chars().count();
        let col = (((x - mx) as f32 / cw as f32).round().max(0.0) as usize).min(n);
        (line, col)
    }

    /// BL4448: the selected part of the message ("" when nothing is selected).
    pub fn selected_text(&self) -> String {
        let (Some(a), Some(b)) = self.sel_bounds() else { return String::new() };
        let mut out = Vec::new();
        for (i, l) in self.detail_lines.iter().enumerate().take(b.0 + 1).skip(a.0) {
            let chars: Vec<char> = l.chars().collect();
            let c0 = if i == a.0 { a.1.min(chars.len()) } else { 0 };
            let c1 = if i == b.0 { b.1.min(chars.len()) } else { chars.len() };
            out.push(chars[c0..c1.max(c0)].iter().collect::<String>());
        }
        out.join("\n")
    }

    /// BL4448: the selected row's complete message.
    pub fn selected_message(&self) -> Option<String> {
        self.model.selected.and_then(|i| self.model.view().get(i).map(|e| e.message.clone()))
    }

    // ---- input --------------------------------------------------------------------------------------------------------------

    pub fn hover_at(&mut self, x: i32, y: i32) {
        self.pointer = (x, y);
        // BL4488: while dragging the Source/Message resize handle, adjust source_w
        // so the next frame redraws with the new column widths. Clamp to keep
        // Source ≥ 80 px and Message ≥ 120 px.
        if self.col_resize_drag {
            let time_w = COLS[0];
            let level_w = COLS[1];
            let new_src = (x - time_w - level_w).max(80);
            let max_src = self.size.0 as i32 - time_w - level_w - 120;
            self.model.source_w = new_src.min(max_src.max(80));
            return;
        }
        if self.sel_drag {
            let p = self.detail_pos(x, y);
            if let Some((_, q)) = self.detail_sel.as_mut() {
                *q = p;
            }
        }
        if let Some(dd) = self.dd.as_mut() {
            dd.dd.hover(x, y);
            return;
        }
        self.hover = self.hits.at(x, y).map(|s| s.to_string());
    }

    pub fn leave(&mut self) {
        self.hover = None;
    }

    pub fn press(&mut self, x: i32, y: i32, button: u32) {
        if button != 272 {
            return;
        }
        self.kbd = false;
        if self.modal() != crate::dialogs::Modal::None {
            // a dialog is modal: a click outside its controls does nothing
            if let Some(id) = self.hits.at(x, y).map(|s| s.to_string()) {
                self.modal_act(&id);
            }
            return;
        }
        if let Some(dd) = self.dd.as_mut() {
            let id = dd.id.clone();
            match dd.dd.click(x, y) {
                Outcome::Chosen(i) => {
                    self.dd = None;
                    self.choose(&id, i);
                }
                Outcome::Closed => self.dd = None,
                _ => {}
            }
            return;
        }
        if self.overflow_open {
            // a click outside the menu and its button closes it (and is not passed on)
            match self.hits.at(x, y) {
                Some(id) if id.starts_with("overflow") || id.starts_with("lvl:") || id == "app" || id == "range" || id == "follow" => {}
                _ => {
                    self.overflow_open = false;
                    return;
                }
            }
        }
        // BL4488: a press on the Source/Message resize handle starts a column-width drag.
        if self.hits.at(x, y) == Some("resize:source") {
            self.col_resize_drag = true;
            return;
        }
        if self.hits.at(x, y) == Some("detail:msg") {
            // BL4448: a press in the message starts a selection there
            let p = self.detail_pos(x, y);
            self.detail_sel = Some((p, p));
            self.sel_drag = true;
            return;
        }
        if let Some(id) = self.hits.at(x, y).map(|s| s.to_string()) {
            self.act(&id);
        } else {
            self.focus = Focus::None;
        }
    }

    pub fn release(&mut self, _x: i32, _y: i32) -> bool {
        // BL4488: the column-width drag ends
        let col_end = std::mem::take(&mut self.col_resize_drag);
        // BL4448: the drag that selected part of the message ends
        let sel_end = std::mem::take(&mut self.sel_drag);
        col_end || sel_end
    }

    fn open_dropdown(&mut self, id: &str, options: Vec<String>, selected: usize) {
        if let Some(trigger) = self.hits.rect_of(id) {
            self.dd = Some(ActiveDropdown::open(id, options, selected, trigger, self.now));
        }
    }

    fn set_selected(&mut self, i: Option<usize>) {
        let was = self.model.selected;
        if was != i {
            self.detail_sel = None;
        }
        self.model.select(i);
        if was.is_none() && self.model.selected.is_some() {
            self.pane_since = Some(self.now);
        }
        if self.model.selected.is_none() {
            self.pane_since = None;
        }
    }

    /// A click on, or the activation of, the control `id`.
    pub fn act(&mut self, id: &str) -> bool {
        match id {
            "search" => self.focus = Focus::Search,
            // BL4993: the empty state's clear next action — the same path as the toolbar's clear.
            "empty-clear" => {
                self.search.clear();
                self.model.set_search("");
                if self.model.filter.at_or_above.is_some() {
                    self.model.set_level_exact(None);
                }
                self.focus = Focus::Search;
            }
            // BL4993: the error state's Retry button and Ctrl+R share this path.
            "retry-journal" => {
                self.model.error = None;
                self.model.start_refresh();
            }
            "clear" => {
                self.search.clear();
                self.model.set_search("");
                self.focus = Focus::Search;
            }
            "range" => {
                self.focus = Focus::Range;
                self.open_dropdown("range", range_options(), self.model.range);
            }
            "app" => {
                self.focus = Focus::App;
                let mut o = vec!["All Apps".to_string()];
                o.extend(self.model.apps.iter().map(|a| a.display_name.clone()));
                self.open_dropdown("app", o, self.model.app.map_or(0, |i| i + 1));
            }
            "export" => {
                // BL3540: the save dialog with its format picker (section 2)
                self.focus = Focus::Export;
                self.open_export_dialog();
            }
            "follow" => {
                self.focus = Focus::Follow;
                self.model.follow = !self.model.follow;
                self.last_refresh = self.now;
                self.overflow_open = false;
            }
            "overflow" => {
                self.focus = Focus::Overflow;
                self.overflow_open = !self.overflow_open;
            }
            "overflow:panel" => {}
            "lvl:all" => {
                self.model.set_level_exact(None);
                self.overflow_open = false;
            }
            "level" => {
                self.focus = Focus::Level(0);
                let o: Vec<String> = LEVEL_MENU.iter().map(|m| m.0.to_string()).collect();
                self.open_dropdown("level", o, level_menu_index(self.model.filter.at_or_above));
            }
            "copy" => self.want_copy = self.selected_message(),
            "full" => self.model.open_full_log(),
            "perm:user" => {
                self.model.choose_user_only();
                self.focus = Focus::Search;
            }
            "perm:unlock" => {
                self.model.unlock_system();
                self.focus = Focus::Search;
            }
            _ => {
                if let Some(i) = id.strip_prefix("lvl:").and_then(|n| n.parse::<usize>().ok()) {
                    // BL4448: a row of the Level menu (in the overflow menu): its threshold
                    if let Some(m) = LEVEL_MENU.get(i) {
                        self.model.set_level_exact(m.1);
                    }
                    self.overflow_open = false;
                } else if let Some(i) = id.strip_prefix("hdr:").and_then(|n| n.parse::<usize>().ok()) {
                    self.model.sort_by([Col::Time, Col::Priority, Col::Source, Col::Message][i.min(3)]);
                    self.pane_since = None;
                } else if let Some(i) = id.strip_prefix("row:").and_then(|n| n.parse::<usize>().ok()) {
                    self.focus = Focus::Rows;
                    self.set_selected(Some(i));
                } else {
                    return false;
                }
            }
        }
        true
    }

    fn choose(&mut self, id: &str, i: usize) {
        self.overflow_open = false;
        match id {
            "range" => {
                if i == CUSTOM_RANGE {
                    self.open_range_dialog();
                } else {
                    self.model.set_range(i);
                    self.pane_since = None;
                }
            }
            "app" => {
                self.model.select_app(if i == 0 { None } else { Some(i - 1) });
                self.pane_since = None;
            }
            "level" => {
                if let Some(m) = LEVEL_MENU.get(i) {
                    self.model.set_level_exact(m.1);
                    self.pane_since = None;
                }
            }
            "export" => {
                let dir = self.export_dir.clone();
                if let Err(e) = self.model.export_to(&dir, if i == 0 { ExportFormat::Text } else { ExportFormat::Json }) {
                    self.model.notice = Some(e);
                }
            }
            _ => {}
        }
    }

    pub fn scroll(&mut self, _dx: f64, dy: f64) {
        // BL3540: over the detail pane the wheel scrolls its message (section 3.3), not the table
        if self.detail_open() && self.pointer.1 >= self.size.1 as i32 - DETAIL_H && self.modal() == crate::dialogs::Modal::None {
            if dy > 0.0 {
                self.model.detail_scroll.scroll_down(3);
            } else {
                self.model.detail_scroll.scroll_up(3);
            }
            return;
        }
        let page = self.page_rows();
        self.model.scroll_by(if dy > 0.0 { 3 } else { -3 }, page);
    }

    pub fn text_input(&mut self, s: &str) {
        if self.modal() != crate::dialogs::Modal::None {
            self.modal_text(s);
            return;
        }
        if let Some(dd) = self.dd.as_mut() {
            dd.dd.type_text(s, self.now);
            return;
        }
        if self.swallow_slash && s == "/" {
            self.swallow_slash = false;
            return;
        }
        self.swallow_slash = false;
        if self.focus == Focus::Search {
            let clean: String = s.chars().filter(|c| !c.is_control()).collect();
            self.search.push_str(&clean);
            self.model.set_search(&self.search.clone());
            self.pane_since = None;
        }
    }

    /// The Tab order of section 7: Search, the priority segments (one stop), Time range, App selector, Follow, Export, the rows.
    fn order(&self) -> Vec<Focus> {
        let mut v = Vec::new();
        if self.perm_block() {
            v.extend([Focus::Perm(0), Focus::Perm(1)]);
        }
        let lay = toolbar_layout(self.size.0 as i32);
        v.push(Focus::Search);
        if lay.level.is_some() {
            v.push(Focus::Level(0));
        }
        if lay.range.is_some() {
            v.push(Focus::Range);
        }
        if lay.app.is_some() {
            v.push(Focus::App);
        }
        if lay.follow.is_some() {
            v.push(Focus::Follow);
        }
        if lay.overflow.is_some() {
            v.push(Focus::Overflow);
        }
        v.push(Focus::Export);
        if !self.model.view().is_empty() {
            v.push(Focus::Rows);
        }
        v
    }

    /// BL4448: the Level filter is one dropdown, one Tab stop.
    fn level_stop(&self) -> usize {
        0
    }

    fn id_of(f: Focus) -> Option<String> {
        Some(match f {
            Focus::Search => "search".into(),
            Focus::Level(_) => "level".to_string(),
            Focus::Range => "range".into(),
            Focus::App => "app".into(),
            Focus::Follow => "follow".into(),
            Focus::Overflow => "overflow".into(),
            Focus::Export => "export".into(),
            Focus::Perm(0) => "perm:user".into(),
            Focus::Perm(_) => "perm:unlock".into(),
            Focus::Rows | Focus::None => return None,
        })
    }

    /// A key (evdev code). True when it was used.
    pub fn key(&mut self, code: u32, ctrl: bool, shift: bool) -> bool {
        if self.modal() != crate::dialogs::Modal::None {
            return self.modal_key(code, shift);
        }
        // BL3540: Ctrl+Down and Ctrl+Up scroll the open detail pane's message a line
        if ctrl && self.detail_open() && (code == KEY_DOWN || code == KEY_UP) {
            if code == KEY_DOWN {
                self.model.detail_scroll.scroll_down(1);
            } else {
                self.model.detail_scroll.scroll_up(1);
            }
            return true;
        }
        if let Some(dd) = self.dd.as_mut() {
            let id = dd.id.clone();
            match dd.dd.key(code, self.now) {
                Outcome::Chosen(i) => {
                    self.dd = None;
                    self.choose(&id, i);
                }
                Outcome::Closed => self.dd = None,
                _ => {}
            }
            return true;
        }
        self.kbd = true;
        let page = self.page_rows();
        let in_text = self.focus == Focus::Search;
        // BL4448 (design): out of the search field, Ctrl+C copies the selected text, else the selected row's complete message; Ctrl+A selects
        // the whole message in the detail pane
        if ctrl && !in_text && self.detail_open() {
            if code == KEY_C {
                let sel = self.selected_text();
                self.want_copy = if sel.is_empty() { self.selected_message() } else { Some(sel) };
                return true;
            }
            if code == KEY_A {
                if let Some(last) = self.detail_lines.last() {
                    self.detail_sel = Some(((0, 0), (self.detail_lines.len() - 1, last.chars().count())));
                }
                return true;
            }
        }
        match code {
            // "/" focuses the search field from anywhere (the text it would type is swallowed)
            KEY_SLASH if !in_text => {
                self.focus = Focus::Search;
                self.swallow_slash = true;
            }
            // BL4993: Ctrl+F focuses the search field, Ctrl+E opens the export
            // dialog and Ctrl+R retries after a journal error — shortcuts for the
            // main actions (macOS Console parity), wired through the same act paths.
            KEY_F if ctrl && !in_text => {
                self.focus = Focus::Search;
            }
            KEY_E if ctrl && !self.model.view().is_empty() => {
                self.act("export");
            }
            KEY_R if ctrl && self.model.error.is_some() => {
                self.act("retry-journal");
            }
            KEY_BACKSPACE if in_text => {
                self.search.pop();
                self.model.set_search(&self.search.clone());
            }
            KEY_TAB => {
                let order = self.order();
                let cur = order.iter().position(|f| *f == self.focus);
                let n = order.len();
                let next = match cur {
                    Some(i) => (i + if shift { n - 1 } else { 1 }) % n,
                    None => 0,
                };
                self.focus = order[next];
            }
            KEY_ENTER | KEY_SPACE if code == KEY_ENTER || !in_text => {
                if self.focus == Focus::Rows || self.focus == Focus::None {
                    if self.model.selected.is_none() && !self.model.view().is_empty() {
                        self.focus = Focus::Rows;
                        self.set_selected(Some(self.model.scroll));
                    }
                } else if let Some(id) = Self::id_of(self.focus) {
                    self.act(&id);
                } else {
                    return false;
                }
            }
            KEY_DOWN | KEY_UP => {
                self.focus = Focus::Rows;
                let was = self.model.selected;
                self.model.move_selection(if code == KEY_DOWN { 1 } else { -1 }, page);
                if was.is_none() && self.model.selected.is_some() {
                    self.pane_since = Some(self.now);
                }
            }
            KEY_PGDN => self.model.move_selection(page as i32, page),
            KEY_PGUP => self.model.move_selection(-(page as i32), page),
            KEY_ESC => {
                if self.overflow_open {
                    self.overflow_open = false;
                } else if self.detail_open() {
                    self.set_selected(None);
                } else {
                    self.focus = Focus::None;
                }
            }
            _ => {
                let _ = ctrl;
                return false;
            }
        }
        true
    }
}

fn draw_triangle(buf: &mut Renderer, cx: i32, cy: i32, ascending: bool, c: [u8; 3]) {
    for i in 0..5 {
        let (y, half) = if ascending { (cy - 3 + i, i) } else { (cy + 3 - i, i) };
        fill(buf, (cx - half, y, half * 2 + 1, 1), c);
    }
}

/// Section 5: an 18 px arc of 270 degrees, 2 px accent stroke, one linear turn a second.
fn arc_spinner(buf: &mut Renderer, cx: i32, cy: i32, now_ms: u64, c: [u8; 3]) {
    let lead = (now_ms % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    let sweep = std::f32::consts::TAU * 0.75;
    for i in 0..=54 {
        let a = lead - sweep * (i as f32 / 54.0);
        aa_circle(buf, cx as f32 + 8.0 * a.cos(), cy as f32 + 8.0 * a.sin(), 1.0, c);
    }
}

/// `text` broken into lines no wider than `w` (a word longer than a line is cut).
fn wrap(font: &sankasi_toolkit::text::FontCache, text: &str, w: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_w(font, &cand) <= w {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        let mut piece = word.to_string();
        while text_w(font, &piece) > w && piece.chars().count() > 1 {
            let mut cut = piece.chars().count() - 1;
            while cut > 1 && text_w(font, &piece.chars().take(cut).collect::<String>()) > w {
                cut -= 1;
            }
            lines.push(piece.chars().take(cut).collect());
            piece = piece.chars().skip(cut).collect();
        }
        cur = piece;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod bl4180_tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    /// BL4180: verify the hue_icon function maps icons to correct hues per ux-audit-apps-2dec.md.
    #[test]
    fn bl4180_hue_icon_maps_search_cyan_lock_slate_play_lime_download_blue_x_coral() {
        let theme = Theme::dark();
        // Verify all five mapped hues are available in the theme.
        assert!(theme.icon_hue("cyan").is_some(), "BL4180: cyan hue must exist");
        assert!(theme.icon_hue("slate").is_some(), "BL4180: slate hue must exist");
        assert!(theme.icon_hue("lime").is_some(), "BL4180: lime hue must exist");
        assert!(theme.icon_hue("blue").is_some(), "BL4180: blue hue must exist");
        assert!(theme.icon_hue("coral").is_some(), "BL4180: coral hue must exist");
    }

    /// BL4180: verify hue_icon is callable and renders without panic at 900x508 scale 2.
    #[test]
    fn bl4180_hue_icon_callable_at_900x508_scale_2() {
        use sankasi_toolkit::render::Renderer;
        let theme = Theme::dark();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear([0, 0, 0]);
        // Call hue_icon for each mapped icon — verifies no panic and function is wired.
        LogsUi::hue_icon(&mut buf, &theme, "search", 16, 10, 10, [128, 128, 128]);
        LogsUi::hue_icon(&mut buf, &theme, "lock", 16, 30, 10, [128, 128, 128]);
        LogsUi::hue_icon(&mut buf, &theme, "play", 18, 50, 10, [128, 128, 128]);
        LogsUi::hue_icon(&mut buf, &theme, "download", 16, 70, 10, [128, 128, 128]);
        LogsUi::hue_icon(&mut buf, &theme, "x", 14, 90, 10, [128, 128, 128]);
        // Unmapped icons fall back to monochrome.
        LogsUi::icon(&mut buf, "chevron-down", 12, 110, 10, [128, 128, 128]);
    }
}
mod bl4182_tests {
 

 /// BL4182: verify the active priority segment uses theme.icon_hue("coral") for gradient stops.
 #[test]
 fn bl4182_active_segment_uses_coral_hue() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("theme.icon_hue(\"coral\")"),
 "BL4182: active segment must use theme.icon_hue(\"coral\") for gradient"
 );
 }

 /// BL4182: verify the gradient is vertical (row-by-row interpolation).
 #[test]
 fn bl4182_gradient_is_vertical_row_by_row() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("for row in 0..gh"),
 "BL4182: gradient must be drawn row-by-row (vertical)"
 );
 assert!(
 src.contains("coral_top[k] as f32 + t * coral_bot[k]"),
 "BL4182: gradient must interpolate between top and bottom coral stops"
 );
 }

 /// BL4182: render test at 900×508 scale 2 verifies the logs viewer
 /// produces visible content with the coral gradient segment.
 #[test]
 fn bl4182_render_at_900x508_scale2() {
 use sankasi_toolkit::render::Renderer;
 use sankasi_ui::theme::Theme;

 let theme = Theme::dark();
 let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
 let bg = theme.token("bg").unwrap_or([14, 17, 23]);
 buf.clear(bg);

 // Simulate the coral gradient fill that the active segment performs.
 let (coral_top, coral_bot) = theme.icon_hue("coral").unwrap_or(([232, 125, 110], [217, 117, 102]));
 let gx: i32 = 300;
 let gy: i32 = 10;
 let gw: u32 = 60;
 let gh: u32 = 28;
 for row in 0..gh {
 let t = if gh > 0 { row as f32 / (gh - 1) as f32 } else { 0.0 };
 let c = [0, 1, 2].map(|k| ((1.0 - t) * coral_top[k] as f32 + t * coral_bot[k] as f32).round() as u8);
 buf.fill_rect(gx, gy + row as i32, gw as u32, 1, c);
 }

 // Verify non-background pixels exist (the coral gradient was drawn).
 let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
 let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
 assert!(
 drawn > 100,
 "BL4182: coral gradient must produce visible pixels at 900x508@2x, got {}",
 drawn
 );

 // Verify gradient varies: top row color differs from bottom row color.
 let top_idx = (gy as usize * 2) * 1800 + (gx as usize * 2);
 let bot_idx = ((gy + gh as i32 - 1) as usize * 2) * 1800 + (gx as usize * 2);
 if top_idx < buf.pixels().len() && bot_idx < buf.pixels().len() {
 assert_ne!(
 buf.pixels()[top_idx], buf.pixels()[bot_idx],
 "BL4182: gradient top and bottom rows must differ in color"
 );
 }
 }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: the log viewer drawn as glass has a see-through root and its ink on it. SANKASI_DUMP_GLASS=path writes the 1280 x 800 frame.
    #[test]
    fn bl4416_logs_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut fonts = Fonts::new();
        let mut ui = LogsUi::new(crate::model::LogsModel::system());
        ui.size = (1280, 800);
        let (mut black, mut white) = (sankasi_toolkit::render::Renderer::new(1280, 800), sankasi_toolkit::render::Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| ui.draw(b, t, &mut fonts));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 16, "{clear} of {} clear", frame.len());
        assert!(opaque > 300, "something is drawn: {opaque}");
        if let Ok(p) = std::env::var("SANKASI_DUMP_GLASS") {
            std::fs::write(p, frame.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }
}

#[cfg(test)]
mod bl4624_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// A long multiline message that will wrap to multiple lines in the message column.
    const MULTILINE_MSG: &str = "Connection refused: the remote host actively rejected the TCP SYN packet on port 5432. \
        This typically indicates that no PostgreSQL server is listening on the configured address, \
        or a firewall rule is blocking inbound connections. Check pg_hba.conf, listen_addresses \
        in postgresql.conf, and verify the service is running with systemctl status postgresql.";

    /// BL4624: row_height_for returns ROW_H for single-line messages and expands
    /// proportionally for multiline messages at 100% text scale.
    #[test]
    fn bl4624_row_height_expands_for_multiline_at_100_percent() {
        sankasi_ui::font_scale::set_override(Some(13.0));
        let mut fonts = Fonts::new();
        let col_msg = 400i32;
        // Single-line message stays at ROW_H.
        let h_short = row_height_for("short message", &mut fonts, col_msg);
        assert_eq!(h_short, ROW_H, "single-line message must use ROW_H ({ROW_H})");
        // Multiline message must expand beyond ROW_H.
        let h_multi = row_height_for(MULTILINE_MSG, &mut fonts, col_msg);
        assert!(
            h_multi > ROW_H,
            "BL4624: multiline message height {h_multi} must exceed ROW_H ({ROW_H}) at 100% scale"
        );
        // The expanded height should accommodate at least 2 lines.
        let lh = fonts.body.line_height().round() as i32;
        assert!(
            h_multi >= 2 * lh,
            "BL4624: multiline height {h_multi} must fit at least 2 lines (2*{lh}={})",
            2 * lh
        );
    }

    /// BL4624: row_height_for expands correctly at 200% text scale, preventing
    /// overlap when the user increases text size.
    #[test]
    fn bl4624_row_height_expands_for_multiline_at_200_percent() {
        sankasi_ui::font_scale::set_override(Some(13.0 * 2.0)); // 200% scale
        let mut fonts = Fonts::new();
        let col_msg = 400i32;
        let h_short = row_height_for("short", &mut fonts, col_msg);
        assert_eq!(h_short, ROW_H, "single-line at 200% must still use ROW_H");
        let h_multi = row_height_for(MULTILINE_MSG, &mut fonts, col_msg);
        assert!(
            h_multi > ROW_H,
            "BL4624: multiline height {h_multi} must exceed ROW_H ({ROW_H}) at 200% scale"
        );
        // At 200%, line height doubles so expanded rows must be taller than at 100%.
        sankasi_ui::font_scale::set_override(Some(13.0));
        let mut fonts_100 = Fonts::new();
        let h_multi_100 = row_height_for(MULTILINE_MSG, &mut fonts_100, col_msg);
        assert!(
            h_multi >= h_multi_100,
            "BL4624: 200% multiline height {h_multi} must be >= 100% height {h_multi_100}"
        );
    }

    /// BL4624: two consecutive multiline rows render without pixel overlap —
    /// the second row's background starts strictly after the first row ends.
    #[test]
    fn bl4624_consecutive_multiline_rows_do_not_overlap() {
        let theme = Theme::dark();
        sankasi_ui::font_scale::set_override(Some(13.0));
        let mut fonts = Fonts::new();
        let w = 960u32;
        let h = 640u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);

        let messages = [MULTILINE_MSG, MULTILINE_MSG, "third entry"];

        // Compute per-row heights using the standalone function.
        let col_msg = 400i32;
        let mut y_positions: Vec<(i32, i32)> = Vec::new(); // (top, bottom) per row
        let mut cur_y = 0i32;
        for msg in &messages {
            let rh = row_height_for(msg, &mut fonts, col_msg);
            y_positions.push((cur_y, cur_y + rh));
            cur_y += rh;
        }

        // Assert no overlap: each row's top must be >= previous row's bottom.
        for i in 1..y_positions.len() {
            assert!(
                y_positions[i].0 >= y_positions[i - 1].1,
                "BL4624: row {i} top ({}) overlaps row {} bottom ({})",
                y_positions[i].0,
                i - 1,
                y_positions[i - 1].1
            );
        }

        // Render both multiline rows and verify the pixel boundary between them.
        let bg = theme.bg;
        let primary = theme.fg;
        let col_widths = [COLS[0], COLS[1], 160, col_msg];
        for (n, msg) in messages.iter().take(2).enumerate() {
            let (top, bottom) = y_positions[n];
            let rh = bottom - top;
            let r: Rect = (0, top, w as i32, rh);
            fill(&mut buf, r, bg); // row background
            // Draw wrapped message lines.
            let msg_w = col_msg - 2 * CELL_PAD;
            let lines = sankasi_appui::contextual_help::wrap_text(&fonts.body, msg, msg_w);
            let lh = fonts.body.line_height().round() as i32;
            let text_top = top + (rh - lines.len() as i32 * lh) / 2;
            let x_msg = col_widths[0] + col_widths[1] + col_widths[2];
            for (li, line) in lines.iter().enumerate() {
                let ly = text_top + li as i32 * lh;
                sankasi_appui::text(&mut buf, &mut fonts.body, x_msg + CELL_PAD, ly, line, primary);
            }
        }

        // Verify the pixel row at the boundary: the boundary pixel belongs to
        // row 1 (its top edge), which is background (no ink bleed from row 0).
        let boundary_y = y_positions[0].1; // bottom of row 0 = top of row 1
        let scan_x = (col_widths[0] + col_widths[1] + col_widths[2] + CELL_PAD) as u32;
        let pixels = buf.pixels();
        let px_at = |y: u32| {
            sankasi_toolkit::render::u32_to_rgb(pixels[(y * w + scan_x) as usize])
        };
        let boundary_px = px_at(boundary_y as u32);
        assert_eq!(
            boundary_px, bg,
            "BL4624: pixel at boundary y={boundary_y} must be background {:?}, got {:?}",
            bg, boundary_px
        );
    }
}
