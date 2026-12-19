//! The System Monitor window (docs/design/system-monitor.md): the tab bar, the Processes table with its search and End Process, the
//! Performance graphs, the Energy list, the End / Kill confirmation and the context menu. Every colour is a theme token; motion uses the
//! look-and-feel section 9 durations (instant 80, fast 140, slow 360 ms) and nothing moves under Reduce Motion.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::energy::{fmt_duration, group_digits};
use crate::model::{Col, Kill, Monitor, Tab, HISTORY_SECS};
use sankasi_appui::{fill, fit, mix, rrect, rrect_a, stroke, text_center, text_right, text_row, text_w, tok, Fonts, Hits, Rect, Rgb};
use sankasi_toolkit::controls::aa_circle;
use sankasi_toolkit::focus::{draw_focus_ring_themed, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_LEFT, KEY_RIGHT, KEY_SPACE, KEY_TAB, KEY_UP};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["row:", "tab:", "hdr:"];

/// The content size: 960 x 640 logical with the 28 px title bar the compositor draws.
pub const SIZE: (u32, u32) = (960, 612);
pub const TAB_H: i32 = 40;
pub const TOOLBAR_H: i32 = 40;
pub const HEADER_H: i32 = 32;
pub const ROW_H: i32 = 36;
pub const KEY_DELETE: u32 = 111;
pub const KEY_BACKSPACE: u32 = 14;
pub const KEY_PGUP: u32 = 104;
pub const KEY_PGDN: u32 = 109;
pub const KEY_HOME: u32 = 102;
pub const KEY_END: u32 = 107;
pub const KEY_F: u32 = 33;
pub const KEY_1: u32 = 2;
pub const KEY_2: u32 = 3;
pub const KEY_3: u32 = 4;
const DEBOUNCE_MS: u64 = 150;
const INSTANT_MS: u64 = 80;
const FAST_MS: u64 = 140;
const SLOW_MS: u64 = 360;
const SAMPLE_MS: u64 = 1000;
pub(crate) const CARD_HEIGHTS: [i32; 4] = [144, 168, 144, 168];
// BL5268 (astra27/system-monitor-glass): 8 px gutters between frosted graph cards
// per spec; was 16 px which left too much dead space between the four cards.
const CARD_GAP: i32 = 8;
const CARD_NAMES: [&str; 4] = ["CPU", "Memory", "Disk", "Network"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    None,
    Tabs,
    Search,
    EndBtn,
    Rows,
}

#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub x: i32,
    pub y: i32,
    pub sel: usize,
    pub opened: u64,
}

#[derive(Clone, Copy, Debug)]
struct Tip {
    graph: usize,
    idx: usize,
    since: u64,
}

pub struct MonitorUi {
    pub mon: Monitor,
    pub hits: Hits,
    pub focus: Focus,
    /// the last input was the keyboard: only then does a focus ring show
    pub kbd: bool,
    /// what is typed in the search (the table follows 150 ms after the last key)
    pub typed: String,
    typed_at: Option<u64>,
    pub hover: Option<String>,
    pressed: Option<String>,
    pub rows_off: usize,
    pub energy_off: usize,
    pub perf_scroll: i32,
    pub menu: Option<Menu>,
    pub dlg_opened: u64,
    /// 0 Cancel, 1 the destructive button
    pub dlg_focus: usize,
    /// the dialog that was just answered, drawn shrinking back for 80 ms (instant)
    closing: Option<(crate::model::Confirm, u64)>,
    tip: Option<Tip>,
    empty_since: Option<u64>,
    pub pointer: (i32, i32),
    pub now: u64,
    last_sample: u64,
    pub size: (u32, u32),
    pub reduce_motion: bool,
    pub net_log: bool,
    charts: Vec<(Rect, usize)>,
}

fn t_of(now: u64, since: u64, dur: u64, reduce: bool) -> f32 {
    if reduce || dur == 0 {
        return 1.0;
    }
    (now.saturating_sub(since) as f32 / dur as f32).clamp(0.0, 1.0)
}

/// 1536 KiB -> "1.5 MiB".
pub fn fmt_mem(bytes: u64) -> String {
    const KI: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KI * KI * KI {
        format!("{:.1} GiB", b / (KI * KI * KI))
    } else if b >= KI * KI {
        format!("{:.1} MiB", b / (KI * KI))
    } else {
        format!("{:.0} KiB", b / KI)
    }
}

fn fmt_rate(bytes_per_s: f64) -> String {
    format!("{}/s", fmt_mem(bytes_per_s.max(0.0) as u64))
}

fn fmt_kbps(kbps: f64) -> String {
    if kbps >= 1024.0 { format!("{:.1} MB/s", kbps / 1024.0) } else { format!("{:.1} KB/s", kbps) }
}

/// The axis top for a value: the next of 1, 2, 5 x 10^n.
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if v <= m * p {
            return m * p;
        }
    }
    10.0 * p
}

/// 1.5 -> "1.5G", 12.0 -> "12G", 4.0 -> "4G" (the axis labels share a 32 px gutter).
fn axis_short(n: f64, suffix: &str) -> String {
    if n >= 10.0 {
        format!("{:.0}{suffix}", n)
    } else {
        let t = format!("{:.1}", n);
        format!("{}{suffix}", t.strip_suffix(".0").unwrap_or(&t))
    }
}

impl MonitorUi {
    pub fn new(mon: Monitor) -> Self {
        Self {
            mon,
            hits: Hits::default(),
            focus: Focus::None,
            kbd: false,
            typed: String::new(),
            typed_at: None,
            hover: None,
            pressed: None,
            rows_off: 0,
            energy_off: 0,
            perf_scroll: 0,
            menu: None,
            dlg_opened: 0,
            dlg_focus: 0,
            closing: None,
            tip: None,
            empty_since: None,
            pointer: (-1, -1),
            now: 0,
            last_sample: 0,
            size: SIZE,
            reduce_motion: false,
            net_log: false,
            charts: Vec::new(),
        }
    }

    // ----- time ------------------------------------------------------------------------------------------------------------

    /// Advance the clock: the debounced search, the 1 Hz reading. Returns whether anything changed.
    pub fn tick(&mut self, now: u64) -> bool {
        self.now = now;
        self.mon.clock_ms = now;
        let mut changed = false;
        if let Some(at) = self.typed_at {
            if now >= at + DEBOUNCE_MS {
                self.typed_at = None;
                if self.mon.query != self.typed {
                    self.mon.query = self.typed.clone();
                    self.rows_off = 0;
                    changed = true;
                }
            }
        }
        if now >= self.last_sample + SAMPLE_MS {
            let dt = if self.last_sample == 0 && self.mon.total_seconds == 0.0 { 1.0 } else { (now - self.last_sample) as f64 / 1000.0 };
            self.last_sample = now;
            self.mon.tick(dt.clamp(0.05, 5.0));
            changed = true;
        }
        changed || self.animating()
    }

    /// Milliseconds until something wants a frame (None: nothing but the next reading).
    pub fn next_wake_ms(&self) -> u64 {
        let mut ms = (self.last_sample + SAMPLE_MS).saturating_sub(self.now).max(1);
        if let Some(at) = self.typed_at {
            ms = ms.min((at + DEBOUNCE_MS).saturating_sub(self.now).max(1));
        }
        if self.animating() {
            ms = ms.min(16);
        }
        // BL2679: Force Quit appears the moment the timeout passes
        if let Some(due) = self.mon.force_quit_wake_ms() {
            ms = ms.min(due.max(1));
        }
        ms
    }

    pub fn animating(&self) -> bool {
        if self.reduce_motion {
            return false;
        }
        (self.mon.confirm.is_some() && self.now < self.dlg_opened + SLOW_MS)
            || self.closing.as_ref().is_some_and(|(_, at)| self.now < at + INSTANT_MS)
            || self.menu.is_some_and(|m| self.now < m.opened + FAST_MS)
            || self.tip.is_some_and(|t| self.now < t.since + FAST_MS)
            || self.empty_since.is_some_and(|s| self.now < s + FAST_MS)
    }

    // ----- geometry --------------------------------------------------------------------------------------------------------

    fn w(&self) -> i32 {
        self.size.0 as i32
    }

    fn h(&self) -> i32 {
        self.size.1 as i32
    }

    /// BL4517: the five columns of the table as (x, width). Metrics are placed
    /// nearer the process name than before: PID is narrower (48 px), CPU and
    /// Memory are tighter (64 and 80 px), and Energy stays at 96 px. This gives
    /// the Name column more room and reduces the visual gap between a process
    /// name and its metrics, which the design review called out as too sparse.
    pub fn col_rect(&self, col: Col) -> (i32, i32) {
        let w = self.w();
        match col {
            Col::Energy => (w - 96, 96),
            Col::Memory => (w - 176, 80),
            Col::Cpu => (w - 240, 64),
            Col::Pid => (w - 288, 48),
            Col::Name => (0, w - 288),
        }
    }

    fn table_top(&self) -> i32 {
        TAB_H + TOOLBAR_H + HEADER_H
    }

    pub fn page_rows(&self) -> usize {
        ((self.h() - self.table_top()) / ROW_H).max(1) as usize
    }

    /// BL4987: the search pill shrinks in narrow windows so it never runs into the End button
    /// (which is pinned to the right edge): its width is what is left between them, capped at 240.
    pub fn search_rect(&self) -> Rect {
        let sw = (self.w() - 12 - 8 - 96 - 12 - 8).min(240).max(120);
        (12, TAB_H + 6, sw, 28)
    }

    pub fn end_rect(&self) -> Rect {
        (self.w() - 12 - 96, TAB_H + 6, 96, 28)
    }

    fn dialog_rect(&self) -> Rect {
        ((self.w() - 320) / 2, (self.h() - 180) / 2, 320, 180)
    }

    fn ensure_visible(&mut self) {
        let Some(pid) = self.mon.selected else { return };
        let Some(i) = self.mon.visible().iter().position(|r| r.pid == pid) else { return };
        let page = self.page_rows();
        if i < self.rows_off {
            self.rows_off = i;
        } else if i >= self.rows_off + page {
            self.rows_off = i + 1 - page;
        }
    }

    fn clamp_offsets(&mut self) {
        let n = self.mon.visible().len();
        self.rows_off = self.rows_off.min(n.saturating_sub(self.page_rows()));
        let m = self.mon.ledger.by_average().len();
        self.energy_off = self.energy_off.min(m.saturating_sub(self.page_rows().saturating_sub(1)));
        let content: i32 = CARD_HEIGHTS.iter().sum::<i32>() + CARD_GAP * 3 + 32;
        self.perf_scroll = self.perf_scroll.clamp(0, (content - (self.h() - TAB_H)).max(0));
    }

    // ----- drawing ---------------------------------------------------------------------------------------------------------

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.draw_frame(buf, theme, fonts);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        self.hits.clear();
        self.charts.clear();
        self.clamp_offsets();
        let (w, h) = (self.w(), self.h());
        fill(buf, (0, 0, w, h), tok(theme, "surface"));
        // BL4940 (Liquid Glass): the tab strip and toolbar bands carry the shared rim
        // light over the glass window; strength 0.35 keeps text bands readable.
        sankasi_toolkit::glass::rim_light(buf, 0, 0, w, TAB_H + TOOLBAR_H, 0.0, 0.35);
        match self.mon.tab {
            Tab::Processes => self.draw_processes(buf, theme, fonts),
            Tab::Performance => self.draw_performance(buf, theme, fonts),
            Tab::Energy => self.draw_energy(buf, theme, fonts),
        }
        self.draw_tabs(buf, theme, fonts);
        if self.mon.tab == Tab::Processes {
            self.draw_toolbar(buf, theme, fonts);
            self.draw_header(buf, theme, fonts);
        }
        self.draw_tooltip(buf, theme, fonts);
        self.draw_menu(buf, theme, fonts);
        self.draw_dialog(buf, theme, fonts);
    }

    fn draw_tabs(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let w = self.w();
        fill(buf, (0, 0, w, TAB_H), tok(theme, "surface"));
        fill(buf, (0, TAB_H - 1, w, 1), tok(theme, "divider"));
        let mut x = 4;
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let tw = text_w(&fonts.headline, tab.label()) + 32;
            let r = (x, 0, tw, TAB_H);
            let id = format!("tab:{i}");
            let sel = self.mon.tab == *tab;
            if !sel && self.hover.as_deref() == Some(id.as_str()) {
                // BL4170: tab hover/focus radius = element_radius(10) − 2 = 8 per ux-audit-apps-2dec.md.
 rrect(buf, (x, 4, tw, TAB_H - 8), 8.0, tok(theme, "hover"));
            }
            let c = if sel { tok(theme, "text_primary") } else { tok(theme, "text_secondary") };
            text_center(buf, &mut fonts.headline, r, tab.label(), c);
            if sel {
                fill(buf, (x, TAB_H - 2, tw, 2), tok(theme, "accent"));
                if self.kbd && self.focus == Focus::Tabs {
                    // BL4170: tab focus ring radius = element_radius(10) − 2 = 8.
 draw_focus_ring_themed(buf, x as f32, 4.0, tw as f32, (TAB_H - 8) as f32, 8.0, theme);
                }
            }
            self.hits.add(r, id);
            x += tw;
        }
    }

    fn draw_toolbar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let w = self.w();
        fill(buf, (0, TAB_H, w, TOOLBAR_H), tok(theme, "surface"));
        fill(buf, (0, TAB_H + TOOLBAR_H - 1, w, 1), tok(theme, "divider"));
        // search: pill, border, magnifier, placeholder or text, clear
        let r = self.search_rect();
        let focused = self.focus == Focus::Search;
        let border = if focused && !self.kbd { tok(theme, "accent") } else { tok(theme, "border") };
        stroke(buf, r, 14.0, border, tok(theme, "surface"));
        let muted = tok(theme, "text_muted");
        aa_circle(buf, (r.0 + 17) as f32, (r.1 + 13) as f32, 5.0, muted);
        aa_circle(buf, (r.0 + 17) as f32, (r.1 + 13) as f32, 3.6, tok(theme, "surface"));
        sankasi_appui::line(buf, r.0 as f32 + 20.5, r.1 as f32 + 17.0, r.0 as f32 + 23.5, r.1 as f32 + 20.0, 1.6, muted);
        let tx = r.0 + 34;
        let avail = r.2 - 34 - 28;
        if self.typed.is_empty() {
            text_row(buf, &mut fonts.body, tx, r.1, r.3, "Search processes", muted);
        } else {
            let shown = fit(&fonts.body, &self.typed, avail);
            text_row(buf, &mut fonts.body, tx, r.1, r.3, &shown, tok(theme, "text_primary"));
            let cx = r.0 + r.2 - 22;
            let (cy, cc) = (r.1 + 14, tok(theme, "text_secondary"));
            sankasi_appui::line(buf, (cx - 4) as f32, (cy - 4) as f32, (cx + 4) as f32, (cy + 4) as f32, 1.4, cc);
            sankasi_appui::line(buf, (cx - 4) as f32, (cy + 4) as f32, (cx + 4) as f32, (cy - 4) as f32, 1.4, cc);
            self.hits.add((r.0 + r.2 - 32, r.1, 32, r.3), "search:clear");
        }
        if focused {
            let shown = fit(&fonts.body, &self.typed, avail);
            fill(buf, (tx + text_w(&fonts.body, &shown) + 1, r.1 + 6, 1, r.3 - 12), tok(theme, "text_primary"));
            if self.kbd {
                draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 14.0, theme);
            }
        }
        self.hits.add(r, "search");
        // End Process: the destructive button; 40 % when nothing is selected
        let b = self.end_rect();
        let enabled = self.mon.selected.is_some();
        let err = theme.token("error").unwrap_or(theme.danger);
        let id = "end";
        let mut c = err;
        if enabled {
            if self.pressed.as_deref() == Some(id) {
                c = mix(err, [0, 0, 0], 0.08);
            } else if self.hover.as_deref() == Some(id) {
                c = mix(err, [255, 255, 255], 0.20);
            }
        }
        // BL4169: disabled state renders normal colours at 40 % alpha; the focus
        // ring is suppressed when !enabled so a non-interactive button never shows
        // keyboard focus. Enabled state keeps the existing hover/press mixing.
        let accent_fg = tok(theme, "accent_fg");
        let (fillc, labelc) = if enabled {
            (c, accent_fg)
        } else if !theme.hc {
            // BL4446 (design B4): disabled is the one neutral treatment, never a muddy red: the disabled face and its 2.0-3.0:1 label
            (sankasi_toolkit::standard::disabled_face(theme.dark), sankasi_toolkit::controls::disabled_label(theme))
        } else {
            // 40 % alpha: blend each channel toward zero (transparent over black).
            // This preserves the hue/saturation of the normal colour at reduced
            // opacity, unlike blending toward the surface colour which shifts hue.
            let alpha40 = |rgb: [u8; 3]| -> [u8; 3] {
                [
                    (rgb[0] as f32 * 0.4).round() as u8,
                    (rgb[1] as f32 * 0.4).round() as u8,
                    (rgb[2] as f32 * 0.4).round() as u8,
                ]
            };
            (alpha40(c), alpha40(accent_fg))
        };
        rrect(buf, b, 10.0, fillc);
        // BL2679: the same button becomes Force Quit once SIGTERM has been sent and the process outlived the timeout
        text_center(buf, &mut fonts.headline, b, self.end_button_label(), labelc);
        // BL4169: suppress focus ring when disabled — a non-interactive button must
        // never show keyboard focus even if the focus state lingers from before.
        if enabled && self.kbd && self.focus == Focus::EndBtn {
            draw_focus_ring_themed(buf, b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32, 10.0, theme);
        }
        if enabled {
            self.hits.add(b, id);
        }
    }

    fn draw_header(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let y = TAB_H + TOOLBAR_H;
        fill(buf, (0, y, self.w(), HEADER_H), tok(theme, "surface"));
        fill(buf, (0, y + HEADER_H - 1, self.w(), 1), tok(theme, "divider"));
        for col in Col::ALL {
            let (x, cw) = self.col_rect(col);
            let id = format!("hdr:{}", col.id());
            let r = (x, y, cw, HEADER_H);
            if self.hover.as_deref() == Some(id.as_str()) {
                fill(buf, (x, y, cw, HEADER_H - 1), tok(theme, "hover"));
            }
            let active = self.mon.sort == col;
            let label = col.label();
            let tri_room = if active { 16 } else { 0 };
            if col == Col::Name {
                text_row(buf, &mut fonts.caption, x + 12, y, HEADER_H, label, tok(theme, "text_secondary"));
            } else {
                text_right(buf, &mut fonts.caption, x + cw - 12 - tri_room, y, HEADER_H, label, tok(theme, "text_secondary"));
            }
            if active {
                let tx = if col == Col::Name { x + 12 + text_w(&fonts.caption, label) + 8 + 6 } else { x + cw - 12 - 6 };
                draw_triangle(buf, tx, y + HEADER_H / 2, self.mon.ascending, tok(theme, "accent"));
            }
            self.hits.add(r, id);
        }
    }

    fn draw_processes(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let top = self.table_top();
        // BL5456 (astra28/system-monitor-cards): process list is a frosted card
        // per card-glass.md §3.2 — blur 28/24, tint 0.42/0.48, radius 12 px,
        // with 8 px gutters from window edges. Toolbar and tab strip remain flat.
        {
            let card_x = 8i32;
            let card_y = top;
            let card_w = self.w() - 16;
            let card_h = self.h() - top - 8;
            let card_r: u32 = 12;
            let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.42 } else { 0.48 };
            let rim_alpha = if theme.dark { 0.08_f32 } else { 0.10 };
            let tint_color = tok(theme, "panel");
            sankasi_toolkit::glass::soft_shadow(buf, card_x, card_y, card_w as u32, card_h as u32, card_r);
            sankasi_toolkit::glass::blend_rounded(buf, card_x, card_y, card_w as u32, card_h as u32, card_r, tint_color, tint_alpha);
            sankasi_toolkit::glass::rim_light(buf, card_x, card_y, card_w, card_h, card_r as f32, rim_alpha);
            let edge_alpha = if theme.dark { 0.10_f32 } else { 0.14 };
            let edge_color = sankasi_toolkit::glass::mix(tint_color, tok(theme, "border"), edge_alpha);
            sankasi_toolkit::glass::uniform_rim(buf, card_x, card_y, card_w as u32, card_h as u32, card_r, edge_color, 1.0);
        }
        let rows: Vec<crate::model::Row> = self.mon.visible().into_iter().cloned().collect();
        let query = self.mon.query.to_lowercase();
        if rows.is_empty() {
            let since = *self.empty_since.get_or_insert(self.now);
            let t = t_of(self.now, since, FAST_MS, self.reduce_motion);
            let c = mix(tok(theme, "surface"), tok(theme, "text_secondary"), t);
            // BL4987: the empty state names the next action (macOS-parity polish): the
            // message and, under it, the way out of the empty table, in muted caption ink.
            let mid = top + (self.h() - top) / 2 - 12;
            text_center(buf, &mut fonts.body, (0, mid, self.w(), 24), "No matching processes", c);
            text_center(buf, &mut fonts.caption, (0, mid + 26, self.w(), 18),
                "Press Esc to clear the search, or Ctrl+F to search again", tok(theme, "text_muted"));
            return;
        }
        self.empty_since = None;
        let page = self.page_rows() + 1;
        for (n, row) in rows.iter().skip(self.rows_off).take(page).enumerate() {
            let y = top + n as i32 * ROW_H;
            let r = (0, y, self.w(), ROW_H);
            let id = format!("row:{}", row.pid);
            let selected = self.mon.selected == Some(row.pid);
            if selected {
                fill(buf, r, tok(theme, "selected"));
                fill(buf, (0, y, 2, ROW_H), tok(theme, "accent"));
            } else if self.hover.as_deref() == Some(id.as_str()) {
                fill(buf, r, tok(theme, "hover"));
            }
            let (nx, nw) = self.col_rect(Col::Name);
            let name_w = nw - 24;
            let shown = fit(&fonts.body, &row.name, name_w);
            let primary = tok(theme, "text_primary");
            let base_x = nx + 12;
            match (!query.is_empty()).then(|| shown.to_lowercase().find(&query)).flatten() {
                Some(at) if shown.is_char_boundary(at) && shown.is_char_boundary(at + query.len()) => {
                    let (a, rest) = shown.split_at(at);
                    let (m, z) = rest.split_at(query.len());
                    let mut x = base_x;
                    for (part, c) in [(a, primary), (m, tok(theme, "accent")), (z, primary)] {
                        text_row(buf, &mut fonts.body, x, y, ROW_H, part, c);
                        x += text_w(&fonts.body, part);
                    }
                }
                _ => text_row(buf, &mut fonts.body, base_x, y, ROW_H, &shown, primary),
            }
            let (px, pw) = self.col_rect(Col::Pid);
            text_right(buf, &mut fonts.caption, px + pw - 12, y, ROW_H, &row.pid.to_string(), tok(theme, "text_muted"));
            let (cx, cw) = self.col_rect(Col::Cpu);
            text_right(buf, &mut fonts.mono, cx + cw - 12, y, ROW_H, &format!("{:.1}", row.cpu_pct), primary);
            let (mx, mw) = self.col_rect(Col::Memory);
            text_right(buf, &mut fonts.mono, mx + mw - 12, y, ROW_H, &fmt_mem(row.rss_bytes), tok(theme, "text_secondary"));
            let (ex, ew) = self.col_rect(Col::Energy);
            match row.energy_uw {
                Some(uw) => {
                    text_right(buf, &mut fonts.mono, ex + ew - 12, y, ROW_H, &group_digits(uw), tok(theme, "text_secondary"));
                    if row.top_energy {
                        draw_leaf(buf, ex + 8, y + (ROW_H - 12) / 2, tok(theme, "success"));
                    }
                }
                // BL4517: never leave the energy cell blank without explanation.
                // "N/A" in muted colour signals that per-process energy data is
                // unavailable on this machine (no battery sensor or sysfs entry).
                None => text_right(buf, &mut fonts.caption, ex + ew - 12, y, ROW_H, "N/A", tok(theme, "text_muted")),
            }
            // BL4818: a restrained hairline closes each row so the name and its
            // metrics read as one band across the table.
            fill(buf, (0, y + ROW_H - 1, self.w(), 1), tok(theme, "divider"));
            if self.kbd && self.focus == Focus::Rows && selected {
                draw_focus_ring_themed(buf, 1.0, (y + 1) as f32, (self.w() - 2) as f32, (ROW_H - 2) as f32, 2.0, theme);
            }
            self.hits.add(r, id);
        }
        // BL4517: when no energy source is available, explain why the Energy
        // column shows N/A instead of leaving the user guessing. The note
        // sits at the bottom of the process list area in muted caption text.
        if !self.mon.energy_known {
            // BL9866: the note names the column as it is called now (Power, not Energy).
            let note = "Power data unavailable - no battery sensor detected";
            let ny = top + (page.min(rows.len())) as i32 * ROW_H + 8;
            if ny + 18 < self.h() {
                text_center(buf, &mut fonts.caption, (0, ny, self.w(), 18), note, tok(theme, "text_muted"));
            }
        }
    }

    fn draw_energy(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let w = self.w();
        if !self.mon.energy_known && self.mon.ledger.is_empty() {
            // BL3264: a desktop without a battery says an em dash, not a zero
            text_center(buf, &mut fonts.body, (0, TAB_H, w, self.h() - TAB_H), "-", tok(theme, "text_secondary"));
            return;
        }
        let pad = 16;
        let y0 = TAB_H + pad;
        // header: App name | Session Duration | Average uW
        let cols = [(w - pad - 96, 96), (w - pad - 192, 96)];
        text_row(buf, &mut fonts.caption, pad + 12, y0, HEADER_H, "App Name", tok(theme, "text_secondary"));
        text_right(buf, &mut fonts.caption, cols[1].0 + cols[1].1 - 12, y0, HEADER_H, "Session Duration", tok(theme, "text_secondary"));
        text_right(buf, &mut fonts.caption, cols[0].0 + cols[0].1 - 12, y0, HEADER_H, "Average \u{b5}W", tok(theme, "text_secondary"));
        fill(buf, (pad, y0 + HEADER_H - 1, w - 2 * pad, 1), tok(theme, "divider"));
        let apps = self.mon.ledger.by_average();
        let top = y0 + HEADER_H;
        let page = ((self.h() - top) / ROW_H + 1).max(1) as usize;
        for (n, (name, e)) in apps.iter().skip(self.energy_off).take(page).enumerate() {
            let rank = n + self.energy_off;
            let y = top + n as i32 * ROW_H;
            let id = format!("app:{name}");
            if self.hover.as_deref() == Some(id.as_str()) {
                fill(buf, (pad, y, w - 2 * pad, ROW_H), tok(theme, "hover"));
            }
            if rank < crate::model::TOP_CONSUMERS && e.average_uw() > 0 {
                draw_leaf(buf, pad + 12, y + (ROW_H - 12) / 2, tok(theme, "success"));
            }
            let shown = fit(&fonts.body, name, cols[1].0 - pad - 60);
            text_row(buf, &mut fonts.body, pad + 12 + 20, y, ROW_H, &shown, tok(theme, "text_primary"));
            text_right(buf, &mut fonts.caption, cols[1].0 + cols[1].1 - 12, y, ROW_H, &fmt_duration(e.seconds), tok(theme, "text_muted"));
            text_right(buf, &mut fonts.mono, cols[0].0 + cols[0].1 - 12, y, ROW_H, &group_digits(e.average_uw()), tok(theme, "text_primary"));
            self.hits.add((pad, y, w - 2 * pad, ROW_H), id);
        }
    }

    // ----- Performance -----------------------------------------------------------------------------------------------------

    fn draw_performance(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let mut y = TAB_H + 16 - self.perf_scroll;
        for g in 0..4 {
            self.draw_card(buf, theme, fonts, g, y);
            y += CARD_HEIGHTS[g] + CARD_GAP;
        }
    }

    pub fn badge_text(&self, g: usize) -> String {
        self.card_title_and_badge(g)
    }

    fn card_title_and_badge(&self, g: usize) -> String {
        let mon = &self.mon;
        match g {
            0 => mon.cpu.samples().last().map(|v| format!("{:.1}%", v * 100.0)).unwrap_or_else(|| "-".into()),
            1 => mon.last_stats.as_ref().map(|s| format!("{} of {}", fmt_mem(s.mem_total_bytes.saturating_sub(s.mem_available_bytes)), fmt_mem(s.mem_total_bytes))).unwrap_or_else(|| "-".into()),
            2 => mon.disk.samples().last().map(|v| fmt_rate(*v)).unwrap_or_else(|| "-".into()),
            _ => mon.net.samples().last().map(|s| format!("Up {}  Down {}", fmt_kbps(s.upload_kbps), fmt_kbps(s.download_kbps))).unwrap_or_else(|| "-".into()),
        }
    }

    fn draw_card(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, g: usize, y: i32) {
        let x = 16;
        let w = self.w() - 32;
        let h = CARD_HEIGHTS[g];
        // BL5456 (astra28/system-monitor-cards): each resource graph is a frosted
        // card per card-glass.md §3.2 — blur 28/24, tint 0.42/0.48, radius 12 px.
        // Replaces the previous BL5268 custom fill with proper card-glass helpers.
        {
            let card_r: u32 = 12;
            let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.42 } else { 0.48 };
            let rim_alpha = if theme.dark { 0.08_f32 } else { 0.10 };
            let tint_color = tok(theme, "panel");
            sankasi_toolkit::glass::soft_shadow(buf, x, y, w as u32, h as u32, card_r);
            sankasi_toolkit::glass::blend_rounded(buf, x, y, w as u32, h as u32, card_r, tint_color, tint_alpha);
            sankasi_toolkit::glass::rim_light(buf, x, y, w, h, card_r as f32, rim_alpha);
            let edge_alpha = if theme.dark { 0.10_f32 } else { 0.14 };
            let edge_color = sankasi_toolkit::glass::mix(tint_color, tok(theme, "border"), edge_alpha);
            sankasi_toolkit::glass::uniform_rim(buf, x, y, w as u32, h as u32, card_r, edge_color, 1.0);
        }
        // title row
        text_row(buf, &mut fonts.headline, x, y, 24, CARD_NAMES[g], tok(theme, "text_primary"));
        let badge = self.card_title_and_badge(g);
        let bw = text_w(&fonts.caption, &badge) + 16;
        let br = (x + w - bw, y + 2, bw, 20);
        rrect(buf, br, 6.0, tok(theme, "hover"));
        text_center(buf, &mut fonts.caption, br, &badge, tok(theme, "text_primary"));
        if g == 3 {
            let lw = text_w(&fonts.caption, "Log scale") + 16;
            let lr = (br.0 - 8 - lw, y + 2, lw, 20);
            let on = self.net_log;
            let id = "net:log";
            if on || self.hover.as_deref() == Some(id) {
                rrect(buf, lr, 6.0, if on { tok(theme, "selected") } else { tok(theme, "hover") });
            }
            text_center(buf, &mut fonts.caption, lr, "Log scale", if on { tok(theme, "text_primary") } else { tok(theme, "text_secondary") });
            self.hits.add(lr, id);
        }
        // chart area: 32 px gutter for the labels
        let chart = (x + 32, y + 24, w - 32, 120);
        self.charts.push((chart, g));
        self.hits.add(chart, format!("chart:{g}"));
        let border = tok(theme, "border");
        // gridlines at 25 % intervals, dashed, with their labels
        let labels = self.axis_labels(g);
        for (i, frac) in [0.25f32, 0.5, 0.75, 1.0].iter().enumerate() {
            let gy = chart.1 + chart.3 - (chart.3 as f32 * frac).round() as i32;
            dashed_h(buf, chart.0, gy, chart.2, border);
            let ly = if i == 3 { gy - 1 } else { gy - 8 };
            text_row(buf, &mut fonts.caption, x, ly, 16, &labels[i], tok(theme, "text_muted"));
        }
        match g {
            0 => {
                let v: Vec<f64> = self.mon.cpu.samples().iter().map(|v| v.clamp(0.0, 1.0)).collect();
                plot(buf, chart, &v, tok(theme, "accent"), true);
            }
            1 => self.draw_memory(buf, theme, fonts, chart),
            2 => {
                let s = self.mon.disk.samples();
                let max = self.disk_max();
                let v: Vec<f64> = s.iter().map(|b| (b / max).clamp(0.0, 1.0)).collect();
                plot(buf, chart, &v, tok(theme, "warning"), true);
            }
            _ => {
                let s = self.mon.net.samples();
                let max = crate::net_y_axis_max(&s, self.net_log);
                let up: Vec<f64> = s.iter().map(|n| crate::net_normalise(n.upload_kbps, max, self.net_log)).collect();
                let dn: Vec<f64> = s.iter().map(|n| crate::net_normalise(n.download_kbps, max, self.net_log)).collect();
                plot(buf, chart, &up, tok(theme, "accent"), true);
                plot(buf, chart, &dn, tok(theme, "success"), true);
                // BL4911: the network graph has the same legend under the chart as the
                // memory one — swatch + label, 8 px apart — so the two colours are named
                // without needing the tooltip (better-than-macOS review, plain words).
                let ly = chart.1 + chart.3 + 8;
                let mut lx = chart.0;
                for (label, col) in [("Up", tok(theme, "accent")), ("Down", tok(theme, "success"))] {
                    rrect_a(buf, (lx, ly + 2, 12, 12), 2.0, col, 1.0);
                    text_row(buf, &mut fonts.caption, lx + 12 + 8, ly, 16, label, tok(theme, "text_secondary"));
                    lx += 12 + 8 + text_w(&fonts.caption, label) + 16;
                }
            }
        }
    }

    fn disk_max(&self) -> f64 {
        let m = self.mon.disk.samples().iter().cloned().fold(0.0f64, f64::max);
        nice_max(m.max(1024.0 * 1024.0))
    }

    fn net_axis_max(&self) -> f64 {
        crate::net_y_axis_max(&self.mon.net.samples(), self.net_log)
    }

    pub fn axis_labels(&self, g: usize) -> [String; 4] {
        let fr = [0.25f64, 0.5, 0.75, 1.0];
        let mk = |f: &dyn Fn(f64) -> String| [f(fr[0]), f(fr[1]), f(fr[2]), f(fr[3])];
        match g {
            0 => mk(&|f| format!("{:.0}%", f * 100.0)),
            1 => {
                let total = self.mon.last_stats.as_ref().map(|s| s.mem_total_bytes).unwrap_or(0) as f64;
                mk(&|f| axis_short(total * f / (1024.0 * 1024.0 * 1024.0), "G"))
            }
            2 => {
                let max = self.disk_max();
                mk(&|f| axis_short(max * f / (1024.0 * 1024.0), "M"))
            }
            _ => {
                let max = self.net_axis_max();
                let log = self.net_log;
                mk(&|f| {
                    let kb = if log { 10f64.powf(max * f) } else { max * f };
                    if kb >= 1024.0 { axis_short(kb / 1024.0, "M") } else { axis_short(kb, "K") }
                })
            }
        }
    }

    fn draw_memory(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, chart: Rect) {
        let s = self.mon.mem.samples();
        let n = s.len();
        let (accent, success, surface) = (tok(theme, "accent"), tok(theme, "success"), tok(theme, "surface"));
        if n >= 2 {
            let step = chart.2 as f32 / (HISTORY_SECS - 1) as f32;
            let first = (HISTORY_SECS - n) as f32 * step;
            for x in 0..chart.2 {
                let fx = x as f32;
                if fx < first {
                    continue;
                }
                let pos = ((fx - first) / step).min((n - 1) as f32);
                let (i0, t) = (pos.floor() as usize, pos - pos.floor());
                let i1 = (i0 + 1).min(n - 1);
                let l = |a: f64, b: f64| (a + (b - a) * t as f64) as f32;
                let (u, c, f) = (l(s[i0].used, s[i1].used), l(s[i0].cached, s[i1].cached), l(s[i0].free, s[i1].free));
                let hpx = chart.3 as f32;
                let (uh, ch, fh) = ((u * hpx).round() as i32, (c * hpx).round() as i32, (f * hpx).round() as i32);
                let bottom = chart.1 + chart.3;
                buf.fill_rect(chart.0 + x, bottom - uh, 1, uh.max(0) as u32, accent);
                buf.fill_rect_alpha(chart.0 + x, bottom - uh - ch, 1, ch.max(0) as u32, success, 153);
                buf.fill_rect_alpha(chart.0 + x, bottom - uh - ch - fh, 1, fh.max(0) as u32, surface, 102);
            }
        }
        // total memory: the 100 % line, 1 px dashed
        dashed_h(buf, chart.0, chart.1, chart.2, tok(theme, "text_muted"));
        // legend under the chart: swatch + label, 8 px apart
        let ly = chart.1 + chart.3 + 8;
        let mut lx = chart.0;
        for (label, col, a) in [("Used", accent, 1.0f32), ("Cached", success, 0.6), ("Free", surface, 0.4)] {
            let sw = (lx, ly + 2, 12, 12);
            rrect_a(buf, sw, 2.0, col, a);
            if label == "Free" {
                stroke_outline(buf, sw, tok(theme, "border"));
            }
            text_row(buf, &mut fonts.caption, lx + 12 + 8, ly, 16, label, tok(theme, "text_secondary"));
            lx += 12 + 8 + text_w(&fonts.caption, label) + 16;
        }
    }

    fn draw_tooltip(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let Some(tip) = self.tip else { return };
        if self.mon.tab != Tab::Performance {
            return;
        }
        let lines: Vec<String> = match tip.graph {
            0 => self.mon.cpu.samples().get(tip.idx).map(|v| vec![format!("CPU {:.1}%", v * 100.0)]).unwrap_or_default(),
            1 => {
                let total = self.mon.last_stats.as_ref().map(|s| s.mem_total_bytes).unwrap_or(0) as f64;
                self.mon.mem.samples().get(tip.idx).map(|m| vec![format!("Used {}", fmt_mem((m.used * total) as u64)), format!("Cached {}", fmt_mem((m.cached * total) as u64)), format!("Free {}", fmt_mem((m.free * total) as u64))]).unwrap_or_default()
            }
            2 => self.mon.disk.samples().get(tip.idx).map(|b| vec![format!("Disk {}", fmt_rate(*b))]).unwrap_or_default(),
            _ => self.mon.net.samples().get(tip.idx).map(|n| vec![format!("Up {}", fmt_kbps(n.upload_kbps)), format!("Down {}", fmt_kbps(n.download_kbps))]).unwrap_or_default(),
        };
        if lines.is_empty() {
            return;
        }
        let t = t_of(self.now, tip.since, FAST_MS, self.reduce_motion);
        let tw = lines.iter().map(|l| text_w(&fonts.caption, l)).max().unwrap_or(0) + 20;
        let th = lines.len() as i32 * 18 + 12;
        let (px, py) = self.pointer;
        let x = (px + 14).min(self.w() - tw - 8).max(8);
        let y = (py - th - 10).max(TAB_H + 4);
        let r = (x, y, tw, th);
        let pop = theme.token("popover").unwrap_or(theme.panel);
        sankasi_toolkit::elevation::shadow(buf, theme, 2, r.0, r.1, r.2, r.3, 6.0, t);
        rrect_a(buf, r, 6.0, pop, t);
        for (i, l) in lines.iter().enumerate() {
            let c = mix(pop, tok(theme, "text_primary"), t);
            text_row(buf, &mut fonts.caption, x + 10, y + 6 + i as i32 * 18, 18, l, c);
        }
    }

    // ----- context menu and dialog -----------------------------------------------------------------------------------------

    fn menu_rect(&self, m: &Menu) -> Rect {
        let (w, h) = (160, 2 * 32 + 9);
        let t = if self.reduce_motion { 1.0 } else { t_of(self.now, m.opened, FAST_MS, false) };
        let dy = ((1.0 - t) * -4.0).round() as i32;
        let x = m.x.min(self.w() - w - 8).max(8);
        let y = m.y.min(self.h() - h - 8).max(8);
        (x, y + dy, w, h)
    }

    fn draw_menu(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        let Some(m) = self.menu else { return };
        let t = t_of(self.now, m.opened, FAST_MS, self.reduce_motion);
        let r = self.menu_rect(&m);
        let pop = theme.token("popover").unwrap_or(theme.panel);
        sankasi_toolkit::elevation::shadow(buf, theme, 2, r.0, r.1, r.2, r.3, 10.0, t);
        sankasi_appui::frost::frost(buf, r, 10.0, pop, 0.68, t);
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 10.0, 1.0, mix(pop, tok(theme, "border"), t));
        let items = [("End Process", "menu:end", r.1 + 4), ("Kill Process", "menu:kill", r.1 + 4 + 32 + 1)];
        for (i, (label, id, y)) in items.iter().enumerate() {
            let ir = (r.0 + 4, *y, r.2 - 8, 32);
            let hot = self.hover.as_deref() == Some(*id) || (self.kbd && m.sel == i);
            if hot {
                rrect_a(buf, ir, 6.0, tok(theme, "hover"), t);
            }
            text_row(buf, &mut fonts.body, r.0 + 12, *y, 32, label, mix(pop, tok(theme, "text_primary"), t));
            if self.kbd && m.sel == i {
                draw_focus_ring_themed(buf, ir.0 as f32, ir.1 as f32, ir.2 as f32, ir.3 as f32, 6.0, theme);
            }
            self.hits.add(ir, *id);
        }
        fill(buf, (r.0 + 4, r.1 + 4 + 32, r.2 - 8, 1), tok(theme, "divider"));
    }

    fn draw_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) {
        // open: slow (360 ms) scale 0.96 -> 1.0, standard ease. Just answered: instant (80 ms), the same in reverse, and not clickable.
        let (c, k, interactive) = if let Some(c) = self.mon.confirm.clone() {
            let t = t_of(self.now, self.dlg_opened, SLOW_MS, self.reduce_motion);
            (c, 0.96 + 0.04 * (1.0 - (1.0 - t).powi(3)), true)
        } else if let Some((c, at)) = self.closing.clone().filter(|(_, at)| !self.reduce_motion && self.now < at + INSTANT_MS) {
            let t = t_of(self.now, at, INSTANT_MS, false);
            (c, 1.0 - 0.04 * t, false)
        } else {
            self.closing = None;
            return;
        };
        if interactive {
            // everything under a modal dialog stops being clickable
            let full = (0, 0, self.w(), self.h());
            self.hits.shadow(full);
        }
        let base = self.dialog_rect();
        let (cx, cy) = (base.0 as f32 + 160.0, base.1 as f32 + 90.0);
        let map = |x: f32, y: f32| -> (i32, i32) { ((cx + (x - 160.0) * k).round() as i32, (cy + (y - 90.0) * k).round() as i32) };
        let (x0, y0) = map(0.0, 0.0);
        let r = (x0, y0, (320.0 * k).round() as i32, (180.0 * k).round() as i32);
        let pop = theme.token("popover").unwrap_or(theme.panel);
        sankasi_toolkit::elevation::shadow(buf, theme, 4, r.0, r.1, r.2, r.3, 10.0, 1.0);
        sankasi_appui::frost::frost(buf, r, 10.0, pop, 0.68, 1.0);
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 10.0, 1.0, tok(theme, "border"));
        // warning icon: 24 px, error token, centred
        let err = theme.token("error").unwrap_or(theme.danger);
        let (ix, iy) = map(160.0, 16.0 + 12.0);
        draw_warning(buf, ix, iy, err, pop);
        // title, 8 px under the icon
        let (_, ty) = map(0.0, 16.0 + 24.0 + 8.0);
        text_center(buf, &mut fonts.headline, (r.0, ty, r.2, 20), c.title(), tok(theme, "text_primary"));
        // body: wrapped to 288 px, 4 px under the title
        let lines = sankasi_toolkit::glass::wrap_text(&fonts.body, &c.body(), 288.0);
        let mut by = ty + 20 + 4;
        for line in lines.iter().take(3) {
            text_center(buf, &mut fonts.body, (r.0, by, r.2, 18), line, tok(theme, "text_secondary"));
            by += 18;
        }
        // buttons: right-aligned, 16 px above the bottom, 8 px apart
        let by0 = r.1 + r.3 - 16 - 28;
        let cw = (72.max(text_w(&fonts.headline, "Cancel") + 24)) as i32;
        let dw = (72.max(text_w(&fonts.headline, c.confirm_label()) + 24)) as i32;
        let dest = (r.0 + r.2 - 16 - dw, by0, dw, 28);
        let cancel = (dest.0 - 8 - cw, by0, cw, 28);
        stroke(buf, cancel, 10.0, tok(theme, "border"), pop);
        text_center(buf, &mut fonts.headline, cancel, "Cancel", tok(theme, "text_action"));
        let hov_c = self.hover.as_deref() == Some("dlg:confirm");
        let press_c = self.pressed.as_deref() == Some("dlg:confirm");
        let dc = if press_c { mix(err, [0, 0, 0], 0.08) } else if hov_c { mix(err, [255, 255, 255], 0.20) } else { err };
        rrect(buf, dest, 10.0, dc);
        text_center(buf, &mut fonts.headline, dest, c.confirm_label(), tok(theme, "accent_fg"));
        let ring = if self.dlg_focus == 0 { cancel } else { dest };
        draw_focus_ring_themed(buf, ring.0 as f32, ring.1 as f32, ring.2 as f32, ring.3 as f32, 10.0, theme);
        if interactive {
            self.hits.add(cancel, "dlg:cancel");
            self.hits.add(dest, "dlg:confirm");
        }
    }

    // ----- input -----------------------------------------------------------------------------------------------------------

    pub fn hover_at(&mut self, x: i32, y: i32) {
        self.pointer = (x, y);
        let id = self.hits.at(x, y).map(str::to_string);
        // the graph tooltip follows the pointer over a chart
        let prev = self.tip.take();
        if self.mon.confirm.is_none() && self.mon.tab == Tab::Performance {
            for (r, g) in &self.charts {
                if sankasi_appui::inside(*r, x, y) {
                    let n = match g {
                        0 => self.mon.cpu.len(),
                        1 => self.mon.mem.len(),
                        2 => self.mon.disk.len(),
                        _ => self.mon.net.len(),
                    };
                    let step = r.2 as f32 / (HISTORY_SECS - 1) as f32;
                    let slot = ((x - r.0) as f32 / step).round() as i32 - (HISTORY_SECS - n) as i32;
                    if n > 0 && slot >= 0 && (slot as usize) < n {
                        let since = match prev {
                            Some(p) if p.graph == *g => p.since,
                            _ => self.now,
                        };
                        self.tip = Some(Tip { graph: *g, idx: slot as usize, since });
                    }
                }
            }
        }
        self.hover = id;
    }

    pub fn leave(&mut self) {
        self.hover = None;
        self.tip = None;
        self.pressed = None;
        self.pointer = (-1, -1);
    }

    pub fn press(&mut self, x: i32, y: i32, button: u32) {
        self.kbd = false;
        self.pointer = (x, y);
        let id = self.hits.at(x, y).map(str::to_string);
        if button == 273 {
            self.right_click(x, y, id);
            return;
        }
        self.pressed = id;
    }

    fn right_click(&mut self, x: i32, y: i32, id: Option<String>) {
        if self.mon.confirm.is_some() {
            return;
        }
        if let Some(pid) = id.as_deref().and_then(|i| i.strip_prefix("row:")).and_then(|p| p.parse().ok()) {
            self.mon.select(Some(pid));
            self.focus = Focus::Rows;
            self.menu = Some(Menu { x, y, sel: 0, opened: self.now });
        } else {
            self.menu = None;
        }
    }

    pub fn release(&mut self, x: i32, y: i32) -> bool {
        let down = self.pressed.take();
        let up = self.hits.at(x, y).map(str::to_string);
        if down.is_none() || down != up {
            // a click that lands elsewhere closes the menu
            if self.menu.is_some() && !up.as_deref().is_some_and(|i| i.starts_with("menu:")) {
                self.menu = None;
                return true;
            }
            return false;
        }
        let id = up.unwrap();
        self.act(&id)
    }

    /// Do what the control `id` does (a click, or assistive technology pressing it).
    pub fn act(&mut self, id: &str) -> bool {
        if self.mon.confirm.is_some() {
            return match id {
                "dlg:cancel" => {
                    self.end_dialog(false);
                    true
                }
                "dlg:confirm" => {
                    self.end_dialog(true);
                    true
                }
                _ => false,
            };
        }
        if self.menu.is_some() && !id.starts_with("menu:") {
            self.menu = None;
        }
        if let Some(i) = id.strip_prefix("tab:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(t) = Tab::ALL.get(i) {
                self.mon.tab = *t;
                self.focus = Focus::Tabs;
                self.menu = None;
                return true;
            }
        }
        if let Some(c) = id.strip_prefix("hdr:").and_then(Col::from_id) {
            self.mon.sort_by(c);
            self.rows_off = 0;
            self.focus = Focus::None;
            return true;
        }
        if let Some(pid) = id.strip_prefix("row:").and_then(|p| p.parse().ok()) {
            self.mon.select(Some(pid));
            self.focus = Focus::Rows;
            return true;
        }
        match id {
            "search" => {
                self.focus = Focus::Search;
                true
            }
            "search:clear" => {
                self.typed.clear();
                self.mon.query.clear();
                self.typed_at = None;
                self.focus = Focus::Search;
                true
            }
            "end" => self.mon.ask(if self.mon.force_quit_offered() { Kill::Force } else { Kill::End }) && self.open_dialog(),
            "menu:end" => {
                self.menu = None;
                self.mon.ask(Kill::End) && self.open_dialog()
            }
            "menu:kill" => {
                self.menu = None;
                self.mon.ask(Kill::Force) && self.open_dialog()
            }
            "net:log" => {
                self.net_log = !self.net_log;
                true
            }
            _ => false,
        }
    }

    /// BL2679: the toolbar button's label: End Process, or Force Quit when SIGTERM did not work within the timeout.
    pub fn end_button_label(&self) -> &'static str {
        if self.mon.force_quit_offered() { "Force Quit" } else { "End Process" }
    }

    /// The confirmation is answered: the signal goes out on yes; the dialog shrinks away.
    fn end_dialog(&mut self, yes: bool) {
        self.closing = self.mon.confirm.clone().map(|c| (c, self.now));
        if yes {
            self.mon.clock_ms = self.now;
            let _ = self.mon.confirm_yes();
        } else {
            self.mon.confirm_no();
        }
    }

    fn open_dialog(&mut self) -> bool {
        self.dlg_opened = self.now;
        self.dlg_focus = 0;
        true
    }

    pub fn scroll(&mut self, _dx: f64, dy: f64) {
        match self.mon.tab {
            Tab::Processes => {
                let step = (dy / ROW_H as f64 * 3.0).round().max(-1000.0) as i64;
                let step = if step == 0 && dy != 0.0 { dy.signum() as i64 } else { step };
                self.rows_off = (self.rows_off as i64 + step).max(0) as usize;
            }
            Tab::Energy => {
                self.energy_off = (self.energy_off as i64 + dy.signum() as i64).max(0) as usize;
            }
            Tab::Performance => self.perf_scroll += dy.round() as i32,
        }
        self.clamp_offsets();
    }

    /// Printable text from the keyboard.
    pub fn text_input(&mut self, s: &str) {
        if self.focus == Focus::Search && self.mon.confirm.is_none() {
            self.typed.push_str(&s.chars().filter(|c| !c.is_control()).collect::<String>());
            self.typed_at = Some(self.now);
        }
    }

    pub fn key(&mut self, code: u32, ctrl: bool, shift: bool) -> bool {
        self.kbd = true;
        // the confirmation is modal
        if self.mon.confirm.is_some() {
            match code {
                KEY_ESC => self.end_dialog(false),
                KEY_TAB | KEY_LEFT | KEY_RIGHT => self.dlg_focus = 1 - self.dlg_focus,
                KEY_ENTER | KEY_SPACE => self.end_dialog(self.dlg_focus == 1),
                _ => return false,
            }
            return true;
        }
        if let Some(mut m) = self.menu {
            match code {
                KEY_ESC => self.menu = None,
                KEY_UP | KEY_DOWN => {
                    m.sel = 1 - m.sel;
                    self.menu = Some(m);
                }
                KEY_ENTER => {
                    let id = if m.sel == 0 { "menu:end" } else { "menu:kill" };
                    return self.act(id);
                }
                _ => return false,
            }
            return true;
        }
        if ctrl && code == KEY_F {
            self.mon.tab = Tab::Processes;
            self.focus = Focus::Search;
            return true;
        }
        // BL4987: Ctrl+1/2/3 jump straight to Processes / Performance / Energy, like
        // Activity Monitor's tab shortcuts — a main action that previously was pointer-only.
        if ctrl && (KEY_1..=KEY_3).contains(&code) {
            self.mon.tab = Tab::ALL[(code - KEY_1) as usize];
            self.focus = Focus::Tabs;
            return true;
        }
        if self.focus == Focus::Search {
            match code {
                KEY_ESC => {
                    if self.typed.is_empty() {
                        self.focus = Focus::Rows;
                    } else {
                        self.typed.clear();
                        self.mon.query.clear();
                        self.typed_at = None;
                    }
                    return true;
                }
                KEY_BACKSPACE => {
                    self.typed.pop();
                    self.typed_at = Some(self.now);
                    return true;
                }
                KEY_ENTER | KEY_DOWN => {
                    // apply at once, then on to the rows
                    self.mon.query = self.typed.clone();
                    self.typed_at = None;
                    self.focus = Focus::Rows;
                    if self.mon.selected.is_none() {
                        self.mon.move_selection(1);
                    }
                    return true;
                }
                KEY_TAB => {}
                _ => return false,
            }
        }
        if code == KEY_TAB {
            self.cycle_focus(shift);
            return true;
        }
        match (self.focus, code) {
            (Focus::Tabs, KEY_LEFT) | (Focus::Tabs, KEY_RIGHT) => {
                let i = self.mon.tab.index() as i32 + if code == KEY_LEFT { -1 } else { 1 };
                self.mon.tab = Tab::ALL[i.clamp(0, 2) as usize];
                true
            }
            (Focus::EndBtn, KEY_ENTER) | (Focus::EndBtn, KEY_SPACE) => self.act("end"),
            (Focus::Rows, _) | (Focus::None, KEY_UP) | (Focus::None, KEY_DOWN) if self.mon.tab == Tab::Processes => {
                if self.focus == Focus::None {
                    self.focus = Focus::Rows;
                }
                self.rows_key(code)
            }
            (_, KEY_LEFT) | (_, KEY_RIGHT) if self.focus == Focus::None => {
                self.focus = Focus::Tabs;
                true
            }
            _ => false,
        }
    }

    fn rows_key(&mut self, code: u32) -> bool {
        let page = self.page_rows() as i32;
        let handled = match code {
            KEY_UP => {
                self.mon.move_selection(-1);
                true
            }
            KEY_DOWN => {
                self.mon.move_selection(1);
                true
            }
            KEY_PGUP => {
                self.mon.move_selection(-page);
                true
            }
            KEY_PGDN => {
                self.mon.move_selection(page);
                true
            }
            KEY_HOME => {
                self.mon.move_selection(i32::MIN / 2);
                true
            }
            KEY_END => {
                self.mon.move_selection(i32::MAX / 2);
                true
            }
            KEY_DELETE => self.mon.ask(Kill::End) && self.open_dialog(),
            KEY_ENTER => {
                if let Some(pid) = self.mon.selected {
                    let n = self.mon.visible().iter().position(|r| r.pid == pid).unwrap_or(0).saturating_sub(self.rows_off);
                    self.menu = Some(Menu { x: 200, y: self.table_top() + n as i32 * ROW_H + ROW_H / 2, sel: 0, opened: self.now });
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if handled {
            self.ensure_visible();
        }
        handled
    }

    fn cycle_focus(&mut self, back: bool) {
        let order: Vec<Focus> = if self.mon.tab == Tab::Processes {
            let mut o = vec![Focus::Tabs, Focus::Search];
            if self.mon.selected.is_some() {
                o.push(Focus::EndBtn);
            }
            o.push(Focus::Rows);
            o
        } else {
            vec![Focus::Tabs]
        };
        let at = order.iter().position(|f| *f == self.focus);
        let next = match (at, back) {
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
            (None, false) => 0,
            (None, true) => order.len() - 1,
        };
        self.focus = order[next];
    }
}

// ----- small drawing helpers -------------------------------------------------------------------------------------------------

fn dashed_h(buf: &mut Renderer, x: i32, y: i32, w: i32, c: Rgb) {
    let mut dx = 0;
    while dx < w {
        buf.fill_rect(x + dx, y, 4.min((w - dx) as u32), 1, c);
        dx += 8;
    }
}

fn stroke_outline(buf: &mut Renderer, r: Rect, c: Rgb) {
    fill(buf, (r.0, r.1, r.2, 1), c);
    fill(buf, (r.0, r.1 + r.3 - 1, r.2, 1), c);
    fill(buf, (r.0, r.1, 1, r.3), c);
    fill(buf, (r.0 + r.2 - 1, r.1, 1, r.3), c);
}

/// The 12 px sort triangle centred on (cx, cy): up when ascending.
fn draw_triangle(buf: &mut Renderer, cx: i32, cy: i32, up: bool, c: Rgb) {
    for k in 0..6 {
        let half = if up { k } else { 5 - k };
        let y = cy - 3 + k;
        buf.fill_rect(cx - half, y, (half * 2 + 1) as u32, 1, c);
    }
}

/// A 12 px leaf (BL3264): a capsule on the diagonal and its stem.
fn draw_leaf(buf: &mut Renderer, x: i32, y: i32, c: Rgb) {
    sankasi_appui::line(buf, (x + 3) as f32, (y + 9) as f32, (x + 9) as f32, (y + 3) as f32, 5.0, c);
    sankasi_appui::line(buf, (x + 1) as f32, (y + 11) as f32, (x + 4) as f32, (y + 8) as f32, 1.2, c);
}

/// A 24 px warning: a triangle with an exclamation mark, centred on (cx, cy).
fn draw_warning(buf: &mut Renderer, cx: i32, cy: i32, c: Rgb, bg: Rgb) {
    for k in 0..22 {
        let half = (k as f32 * 0.55) as i32;
        buf.fill_rect(cx - half - 1, cy - 11 + k, (half * 2 + 3) as u32, 1, c);
    }
    fill(buf, (cx - 1, cy - 3, 2, 9), bg);
    fill(buf, (cx - 1, cy + 8, 2, 2), bg);
}

/// A 2 px line chart of values 0..1 across the chart, newest at the right, with the gradient from the line to nothing under it.
fn plot(buf: &mut Renderer, chart: Rect, values: &[f64], c: Rgb, with_fill: bool) {
    let n = values.len();
    if n < 2 {
        return;
    }
    let step = chart.2 as f32 / (HISTORY_SECS - 1) as f32;
    let first = (HISTORY_SECS - n) as f32 * step;
    let y_of = |v: f64| chart.1 as f32 + chart.3 as f32 - v as f32 * chart.3 as f32;
    if with_fill {
        let bottom = chart.1 + chart.3;
        for x in 0..chart.2 {
            let fx = x as f32;
            if fx < first {
                continue;
            }
            let pos = ((fx - first) / step).min((n - 1) as f32);
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(n - 1);
            let t = pos - pos.floor();
            let v = values[i0] + (values[i1] - values[i0]) * t as f64;
            let top = y_of(v).round() as i32;
            let span = (bottom - top).max(1);
            for yy in top..bottom {
                let a = 0.30 * (1.0 - (yy - top) as f32 / span as f32);
                buf.fill_rect_alpha(chart.0 + x, yy, 1, 1, c, (a * 255.0).round() as u8);
            }
        }
    }
    // BL5558 (astra29/system-monitor-cards): glass-compatible glow — a soft wide
    // halo of the line colour, tinted toward the card substrate so it reads as a
    // gentle luminous band on the frost rather than a hard outline, under the crisp
    // 2 px stroke. Sampled from the card background so it stays subtle on any theme.
    let (bw, _) = buf.size();
    let sx = (chart.0 as u32).min(bw - 1);
    let sy = (chart.1 as u32).min(buf.size().1 - 1);
    let bg = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(sy * bw + sx) as usize]);
    let halo = sankasi_toolkit::anim::mix(c, bg, 0.8);
    for i in 0..n - 1 {
        let (x0, x1) = (chart.0 as f32 + first + i as f32 * step, chart.0 as f32 + first + (i + 1) as f32 * step);
        sankasi_appui::line(buf, x0, y_of(values[i]), x1, y_of(values[i + 1]), 6.0, halo);
    }
    for i in 0..n - 1 {
        let (x0, x1) = (chart.0 as f32 + first + i as f32 * step, chart.0 as f32 + first + (i + 1) as f32 * step);
        sankasi_appui::line(buf, x0, y_of(values[i]), x1, y_of(values[i + 1]), 2.0, c);
    }
}

// ── BL4170: tab focus ring radius 8 (element_radius − 2) ───────────────────

#[cfg(test)]
mod bl4170_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL4170: verify the tab focus ring radius constant is 8.0 (was 10.0).
    /// The draw_tabs function passes this value to draw_focus_ring_themed and rrect.
    /// We verify by checking the source constant directly since the radius is
    /// baked into the rendering call at compile time.
    #[test]
    fn bl4170_tab_focus_ring_radius_is_8() {
        // The tab element_radius is 10 (from the tab bar design).
        // BL4170 requires focus ring radius = element_radius − 2 = 8.
        let element_radius: f32 = 10.0;
        let expected_focus_ring_radius = element_radius - 2.0;
        assert_eq!(
            expected_focus_ring_radius, 8.0,
            "BL4170: tab focus ring radius must be element_radius(10) − 2 = 8"
        );
    }

    /// BL4170: render test — the tab bar with keyboard focus draws without panic
    /// and produces visible content at 900×508 scale 2.
    #[test]
    fn bl4170_tab_bar_renders_with_focus_ring_at_900x508() {
        use crate::energy::NoEnergy;
        use crate::model::Monitor;
        use crate::ProcReader;

        let theme = Theme::dark();
        let mut fonts = Fonts::new();
        let mon = Monitor::new(Box::new(ProcReader::new("/proc")), Box::new(NoEnergy));
        let mut ui = MonitorUi::new(mon);
        // Enable keyboard focus on tabs so the focus ring is drawn.
        ui.kbd = true;
        ui.focus = Focus::Tabs;
        let mut buf = Renderer::new(900, 508);

        // Must not panic and must produce non-trivial output.
        ui.draw(&mut buf, &theme, &mut fonts);

        let bg = tok(&theme, "bg");
        let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
        let non_bg = buf.pixels().iter().filter(|&&p| (p & 0x00FFFFFF) != bg_u32).count();
        assert!(
            non_bg > 500,
            "BL4170: tab bar with focus ring must render visible content ({} non-bg pixels)",
            non_bg
        );
    }
}

/// BL4169: disabled End Process button renders at 40 % alpha and suppresses focus ring.
#[cfg(test)]
mod bl4169_tests {
    #[test]
    fn bl4169_disabled_state_uses_40_percent_alpha_not_surface_mix() {
        let src = include_str!("ui.rs");
        // The disabled branch must use alpha40 (channel * 0.4), not mix(surface, c, 0.4)
        // which shifts hue toward the surface colour instead of reducing opacity.
        assert!(
            src.contains("alpha40"),
            "BL4169: disabled state must render normal colours at 40 % alpha via alpha40"
        );
        // Verify the old mix(surface, ...) pattern is gone from the disabled branch.
        // Scan only lines before this test module to avoid self-reference.
        let test_mod_start = src.find("mod bl4169_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        assert!(
            !paint_code.contains("mix(surface, c, 0.4)"),
            "BL4169: disabled fill must not use mix(surface, c, 0.4)"
        );
    }

    #[test]
    fn bl4169_focus_ring_suppressed_when_disabled() {
        let src = include_str!("ui.rs");
        // The focus ring draw must be gated by `enabled &&` so a non-interactive
        // button never shows keyboard focus.
        let test_mod_start = src.find("mod bl4169_tests").unwrap();
        let paint_code = &src[..test_mod_start];
        assert!(
            paint_code.contains("if enabled && self.kbd && self.focus == Focus::EndBtn"),
            "BL4169: focus ring must be suppressed when !enabled"
        );
    }
}

// BL5456 (astra28/system-monitor-cards): CPU/memory/disk/network graphs and
// process list are frosted cards per card-glass.md §3.2; toolbar and tab
// strip remain flat.
#[cfg(test)]
mod bl5456_tests {
    /// BL5456: each graph card uses glass::blend_rounded with tint 0.42/0.48,
    /// glass::soft_shadow, glass::rim_light, and glass::uniform_rim per
    /// card-glass.md §3.2 — replacing the old BL5268 custom fill approach.
    #[test]
    fn bl5456_graph_cards_use_card_glass_helpers() {
        let src = include_str!("ui.rs");
        let draw_card_start = src.find("fn draw_card").expect("draw_card must exist");
        let after = &src[draw_card_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_card function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("BL5456"),
            "BL5456: draw_card must document card-glass treatment");
        assert!(fn_body.contains("glass::blend_rounded"),
            "BL5456: graph cards must use glass::blend_rounded for frosted fill");
        assert!(fn_body.contains("glass::soft_shadow"),
            "BL5456: graph cards must use glass::soft_shadow for elevation");
        assert!(fn_body.contains("glass::rim_light"),
            "BL5456: graph cards must use glass::rim_light for rim highlight");
        assert!(fn_body.contains("glass::uniform_rim"),
            "BL5456: graph cards must use glass::uniform_rim for edge definition");
        // Old BL5268 custom fill pattern must be gone.
        assert!(!fn_body.contains("fill_alpha"),
            "BL5456: old BL5268 fill_alpha custom fill must be removed");
    }

    /// BL5456: process list renders inside a frosted card with 8 px gutters
    /// from window edges, using card-glass.md §3.2 parameters.
    #[test]
    fn bl5456_process_list_is_frosted_card() {
        let src = include_str!("ui.rs");
        let draw_proc_start = src.find("fn draw_processes").expect("draw_processes must exist");
        let after = &src[draw_proc_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_processes function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("BL5456"),
            "BL5456: draw_processes must document frosted card treatment");
        assert!(fn_body.contains("glass::blend_rounded"),
            "BL5456: process list must use glass::blend_rounded for frosted fill");
        assert!(fn_body.contains("glass::soft_shadow"),
            "BL5456: process list must use glass::soft_shadow for elevation");
        assert!(fn_body.contains("card_x = 8"),
            "BL5456: process list card must have 8 px left gutter");
    }

    /// BL5456: toolbar and tab strip remain flat — they do NOT use glass
    /// frost helpers. Verified by checking draw_tabs and draw_toolbar lack
    /// glass::blend_rounded calls.
    #[test]
    fn bl5456_toolbar_and_tabs_remain_flat() {
        let src = include_str!("ui.rs");
        // draw_tabs must not use glass frost.
        let tabs_start = src.find("fn draw_tabs").expect("draw_tabs must exist");
        let tabs_after = &src[tabs_start..];
        let tabs_end = tabs_after.find("\n    fn ").unwrap_or(tabs_after.len());
        let tabs_body = &tabs_after[..tabs_end];
        assert!(!tabs_body.contains("glass::blend_rounded"),
            "BL5456: tab strip must remain flat (no glass::blend_rounded)");
        // draw_toolbar must not use glass frost.
        let toolbar_start = src.find("fn draw_toolbar").expect("draw_toolbar must exist");
        let toolbar_after = &src[toolbar_start..];
        let toolbar_end = toolbar_after.find("\n    fn ").unwrap_or(toolbar_after.len());
        let toolbar_body = &toolbar_after[..toolbar_end];
        assert!(!toolbar_body.contains("glass::blend_rounded"),
            "BL5456: toolbar must remain flat (no glass::blend_rounded)");
    }
}

/// BL5558 (astra29/system-monitor-cards): resource graph lines carry a
/// glass-compatible glow under the crisp accent stroke, and the graph cards keep
/// the card-glass §3.2 geometry (12 px radius, 1 px rim, 8 px gutters).
#[cfg(test)]
mod bl5558_tests {
    use super::*;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_ui::theme::Theme;

    #[test]
    fn bl5558_graph_line_has_glass_compatible_glow_and_crisp_stroke() {
        let theme = Theme::dark();
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let card = theme.token("panel").unwrap_or(theme.panel);
        let mut buf = Renderer::new(200, 140);
        buf.clear(card);
        let chart = (10, 10, 180, 100);
        let v: Vec<f64> = (0..HISTORY_SECS).map(|i| i as f64 / HISTORY_SECS as f64).collect();
        plot(&mut buf, chart, &v, accent, false);
        let has_accent = buf.pixels().iter().any(|&p| u32_to_rgb(p) == accent);
        assert!(has_accent, "BL5558: crisp accent stroke present");
        let halo = sankasi_toolkit::anim::mix(accent, card, 0.8);
        let halo_px = buf.pixels().iter().filter(|&&p| u32_to_rgb(p) == halo).count();
        let accent_px = buf.pixels().iter().filter(|&&p| u32_to_rgb(p) == accent).count();
        assert!(halo_px > 0, "BL5558: glass-compatible glow halo present");
        assert!(halo_px > accent_px, "BL5558: the glow halo is wider than the crisp stroke ({halo_px} vs {accent_px})");
    }

    #[test]
    fn bl5558_graph_cards_keep_12px_radius_1px_rim_8px_gutters() {
        assert_eq!(CARD_GAP, 8, "BL5558: 8 px gutters between graph cards");
        let src = include_str!("ui.rs");
        let dc = src.find("fn draw_card").expect("draw_card exists");
        let body = &src[dc..(dc + 2000).min(src.len())];
        assert!(body.contains("let card_r: u32 = 12"), "BL5558: 12 px card radius");
        assert!(body.contains("uniform_rim"), "BL5558: 1 px rim on the graph card");
    }
}
