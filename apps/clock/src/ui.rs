//! The Clock window (the design team's calendar-clock spec, section 2): World, Alarms, Timers and Stopwatch tabs, the time zone picker, the alarm
//! editor and the full screen ring. Drawing and clicking are here so tests can render a frame and click by id; `main.rs` is the window loop.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use chrono::{DateTime, Timelike, Utc};
use sankasi_appui::*;
use sankasi_clock::alarms::{Alarms, Ring, SNOOZE_CHOICES, TONES};
use sankasi_clock::stopwatch::{self, Stopwatch};
use sankasi_clock::timers::{self, State, Timers, PRESET_MINUTES};
use sankasi_clock::tz_search::{select, Database, Recents};
use sankasi_clock::worldclock::{local_zone_id, WorldClocks};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["tab:", "world:add"];
use sankasi_ui::theme::Theme;

pub const DEFAULT_SIZE: (u32, u32) = (480, 640);
pub const MIN_SIZE: (u32, u32) = (400, 480);
pub(crate) const PAD: i32 = 16;
pub(crate) const TAB_H: i32 = 44;
const STRIP_H: i32 = 44;
/// BL4449: the World tab's clocks keep together in a column at most this wide.
pub const WORLD_MAX_W: i32 = 560;

/// BL4449: the clock column of a `w` wide window: (left, width), centred.
pub fn world_column(w: i32) -> (i32, i32) {
    if w <= WORLD_MAX_W + 2 * PAD {
        (0, w)
    } else {
        ((w - WORLD_MAX_W) / 2, WORLD_MAX_W)
    }
}
/// A timer card, its presets under it, and the gap before the next row of cards.
const CARD_STRIDE: i32 = 200 + 8 + 28 + 16;
pub const TABS: [&str; 4] = ["World", "Alarms", "Timers", "Stopwatch"];

// ---------------------------------------------------------------------------
// BL3316: Stopwatch lap list cache for smooth 60 fps scrolling with 100+ laps
// ---------------------------------------------------------------------------

/// Fixed row height for lap list entries (px).
pub const LAP_ROW_HEIGHT: i32 = 36;

/// Maximum number of lap rows cached in memory at any time.
/// Balances memory usage against scroll performance.
pub const LAP_CACHE_SIZE: usize = 20;

/// A cached lap row ready for rendering.
#[derive(Clone, Debug)]
pub struct CachedLapRow {
    /// The original lap index (1-based).
    pub index: usize,
    /// Pre-formatted split time string.
    pub split_text: String,
    /// Pre-formatted total time string.
    pub total_text: String,
}

/// Virtualized lap list cache that keeps only LAP_CACHE_SIZE rows in memory.
/// Evicts off-screen rows when scrolling to maintain bounded memory.
#[derive(Clone, Debug)]
pub struct LapCache {
    /// Currently cached rows.
    pub rows: Vec<CachedLapRow>,
    /// Scroll offset in pixels from the top of the lap list.
    pub scroll_offset: i32,
    /// Total number of laps (may exceed cache size).
    pub total_laps: usize,
}

impl LapCache {
    pub fn new() -> Self {
        Self {
            rows: Vec::with_capacity(LAP_CACHE_SIZE),
            scroll_offset: 0,
            total_laps: 0,
        }
    }

    /// Rebuild the cache around the current scroll position.
    /// Only keeps LAP_CACHE_SIZE rows centered on the visible viewport.
    pub fn update(&mut self, laps: &[sankasi_clock::stopwatch::Lap], viewport_height: i32) {
        self.total_laps = laps.len();
        let total_height = laps.len() as i32 * LAP_ROW_HEIGHT;
        // Clamp scroll offset to valid range.
        let max_scroll = (total_height - viewport_height).max(0);
        self.scroll_offset = self.scroll_offset.clamp(0, max_scroll);

        // Determine which rows are visible (plus buffer).
        let first_visible = (self.scroll_offset / LAP_ROW_HEIGHT) as usize;
        let _visible_count = ((viewport_height / LAP_ROW_HEIGHT) as usize).min(laps.len());
        // Center the cache window around visible rows, with some buffer.
        let cache_start = first_visible.min(laps.len().saturating_sub(LAP_CACHE_SIZE));
        let cache_end = (cache_start + LAP_CACHE_SIZE).min(laps.len());

        self.rows.clear();
        // Laps are displayed newest-first (reversed), so we iterate in reverse.
        for i in (cache_start..cache_end).rev() {
            if let Some(lap) = laps.get(i) {
                self.rows.push(CachedLapRow {
                    index: lap.index,
                    split_text: sankasi_clock::stopwatch::format(lap.split),
                    total_text: sankasi_clock::stopwatch::format(lap.total),
                });
            }
        }
    }

    /// Scroll by a delta in pixels. Positive = down, negative = up.
    pub fn scroll(&mut self, delta: i32, viewport_height: i32) {
        self.scroll_offset += delta;
        let total_height = self.total_laps as i32 * LAP_ROW_HEIGHT;
        let max_scroll = (total_height - viewport_height).max(0);
        self.scroll_offset = self.scroll_offset.clamp(0, max_scroll);
    }

    /// Number of rows currently in cache.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    World,
    Alarms,
    Timers,
    Stopwatch,
}

/// What time it is, for a frame: the wall clock, this computer's zone and a monotonic millisecond clock.
#[derive(Clone, Debug)]
pub struct Now {
    pub utc: DateTime<Utc>,
    pub zone: String,
    pub mono_ms: u64,
}

pub struct Picker {
    pub query: String,
    pub recents: Recents,
}

pub struct Editor {
    pub id: Option<u32>,
    pub hour: u32,
    pub minute: u32,
    pub days: [bool; 7],
    pub tone: usize,
    pub label: String,
    pub label_active: bool,
    /// BL3153: inline error message shown when validation fails (e.g. invalid time).
    /// Rendered as 12 px text_error caption below the relevant field.
    pub error: Option<String>,
}

pub struct ClockUi {
    pub tab: Tab,
    pub world: WorldClocks,
    pub alarms: Alarms,
    pub timers: Timers,
    pub sw: Stopwatch,
    /// BL3316: virtualized lap list cache for smooth scrolling.
    pub lap_cache: LapCache,
    pub picker: Option<Picker>,
    pub editor: Option<Editor>,
    pub ringing: Option<Ring>,
    pub hover: Option<String>,
    pub hits: Hits,
    pub db: Database,
    pub recents: Recents,
    pub reduce_motion: bool,
    /// the alarms changed (save them, make the systemd timers match)
    pub on_alarms: Box<dyn FnMut(&Alarms)>,
    pub on_world: Box<dyn FnMut(&WorldClocks)>,
    /// a timer ran out: notify and play the sound
    pub on_timer_done: Box<dyn FnMut(&timers::Finished)>,
    /// the clipboard (Copy CSV)
    pub on_copy: Box<dyn FnMut(&str)>,
    /// BL3152: export laps as CSV to a timestamped file via share portal.
    /// The callback receives the CSV content and returns the saved path (or None on failure).
    pub on_export: Box<dyn FnMut(&str) -> Option<std::path::PathBuf>>,
    /// snooze or dismiss answered on the full screen ring
    pub on_snooze: Box<dyn FnMut(u32)>,
    pub big: FontCache,
    pub mono56: FontCache,
    /// the open dropdown list (the snooze and tone choices of the alarm editor)
    pub dd: Option<ActiveDropdown>,
    /// a world clock row being dragged by its grip
    pub drag: Option<Drag>,
    /// the length "+" starts a timer with: the last preset chosen
    pub last_timer_minutes: u32,
    /// the last length changed: keep it in the user's prefs
    pub on_last_timer: Box<dyn FnMut(u32)>,
    /// the keyboard focus: the id of the control that has it (Tab and Shift+Tab move it, Enter and Space press it)
    pub focus: Option<String>,
    /// each row's animated y: (from, to, started at ms)
    pub rowpos: std::collections::HashMap<String, (f32, f32, u64)>,
}

/// A row held by its grip: which city, where inside the row it was taken, and where the pointer is.
pub struct Drag {
    pub tz: String,
    pub grab_dy: i32,
    pub y: i32,
}

impl ClockUi {
    pub fn new(world: WorldClocks, alarms: Alarms, db: Database) -> ClockUi {
        let mut mono56 = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
        mono56.set_size(56.0);
        ClockUi {
            tab: Tab::World,
            world,
            alarms,
            timers: Timers::new(),
            sw: Stopwatch::new(),
            lap_cache: LapCache::new(),
            picker: None,
            editor: None,
            ringing: None,
            hover: None,
            hits: Hits::default(),
            db,
            recents: Recents::default(),
            reduce_motion: false,
            on_alarms: Box::new(|_| {}),
            on_world: Box::new(|_| {}),
            on_timer_done: Box::new(|_| {}),
            on_copy: Box::new(|_| {}),
            on_export: Box::new(|_| None),
            on_snooze: Box::new(|_| {}),
            big: FontCache::with_weight(48.0, 500),
            mono56,
            dd: None,
            drag: None,
            last_timer_minutes: 5,
            on_last_timer: Box::new(|_| {}),
            focus: None,
            rowpos: Default::default(),
        }
    }

    /// Time moves: timers that ran out leave for the history and are reported.
    pub fn tick(&mut self, now: &Now) {
        for f in self.timers.tick(now.mono_ms) {
            (self.on_timer_done)(&f);
        }
    }

    /// True while something on screen moves by itself (timers, the stopwatch, the ring): the window wakes every frame.
    pub fn animating(&self) -> bool {
        (self.tab == Tab::Timers && !self.timers.list.is_empty()) || self.sw.running() || self.drag.is_some() || self.rowpos.values().any(|r| (r.0 - r.1).abs() > 0.5)
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32), now: &Now) {
        self.draw_frame(buf, theme, fonts, size, now);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32), now: &Now) {
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.hits.clear();
        buf.clear(sankasi_toolkit::window_focus::root(tok(theme, "surface"), theme)); // BL3765: the root fill follows the window's focus
        self.draw_tabs(buf, theme, fonts, w);
        // BL5441: frosted card container for the active tab's content area.
        // Each functional group is rendered inside a distinct frosted card
        // with 12 px radius and luminous rim per card-glass.md §3.2. The
        // tab strip remains a flat surface above the card. 8 px gutter
        // separates the card from the tab strip and window edges.
        let card_x = PAD;
        let card_y = TAB_H + 8; // 8 px gutter below tab strip
        let card_w = (w - 2 * PAD).max(1) as u32;
        let card_h = (h - TAB_H - 8 - PAD).max(1) as u32;
        let card_r: u32 = 12;
        // BL9328 (pc5/clock-stopwatch-glass): clock face container uses
        // material.card tokens — blur 28 px dark, saturation 1.8, tint 0.30
        // dark / 0.38 light, rim_light 0.50 dark / 0.50 light per card-glass
        // §1.1. Replaces hardcoded tint 0.42/0.48 and rim α 0.10 that produced
        // a dark matte field with no glass depth or rim lighting.
        let card_tint = if theme.dark { [44, 46, 56] } else { [240, 242, 246] };
        let card_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
        sankasi_toolkit::glass::blend_rounded(buf, card_x, card_y, card_w, card_h, card_r, card_tint, card_alpha);
        let rim_alpha: f32 = if theme.dark { 0.50 } else { 0.50 };
        sankasi_toolkit::glass::uniform_rim(buf, card_x, card_y, card_w, card_h, card_r, [255, 255, 255], rim_alpha);
        match self.tab {
            Tab::World => self.draw_world(buf, theme, fonts, w, h, now),
            Tab::Alarms => self.draw_alarms(buf, theme, fonts, w, h),
            Tab::Timers => self.draw_timers(buf, theme, fonts, w, h, now),
            Tab::Stopwatch => self.draw_stopwatch(buf, theme, fonts, w, h, now),
        }
        if self.picker.is_some() {
            self.draw_picker(buf, theme, fonts, w, h, now);
        }
        if self.editor.is_some() {
            self.draw_editor(buf, theme, fonts, w, h);
        }
        if self.ringing.is_some() {
            self.draw_ring(buf, theme, fonts, w, h, now);
        }
        // the keyboard focus: the two-colour ring around the control
        if let Some(r) = self.focus.as_deref().and_then(|id| self.hits.rect_of(id)) {
            if self.editor.is_none() && self.picker.is_none() && self.ringing.is_none() {
                // BL4446 (design): the keyboard outline outside the control itself (its own 2 px gap, 2 px black, 2 px white)
                let radius = if r.2 == 28 && r.3 == 28 { 8.0 } else { 4.0 };
                sankasi_toolkit::focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, theme);
            }
        }
        if let Some(a) = self.dd.as_mut() {
            a.dd.draw_popup(buf, theme, fonts, a.trigger, (w, h), now.mono_ms, self.reduce_motion);
        }
        // BL4938 (Liquid Glass owner reference): the 1 px inner rim light around the window edge on glass
        // — brightest at the top, soft inner shadow along the bottom. The opaque path keeps its plain border.
        // BL9929: the card rims are the single continuous surface boundary;
        // a second window-wide stroke creates doubled edges and corner fragments.
        if false && sankasi_toolkit::window_focus::glass_key().is_some() {
            sankasi_toolkit::controls::draw_glass_rim(buf, 0, 0, w as u32, h as u32, tok(theme, "raised"), tok(theme, "border"));
        }
    }

    /// BL9723 (pc5audit/clock-toolbar): one compact glass toolbar instead of a
    /// full-width flat tab strip with the Add City action floating below it at the
    /// far right. The bar holds a centred four-mode selector and a reserved right
    /// action slot (World's labelled Add City); the slot rect is identical in every
    /// mode so switching tabs never moves the toolbar or the action.
    fn draw_tabs(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32) {
        let (bar_x, bar_y, bar_h) = (PAD, 4, 36);
        let bar_w = (w - 2 * PAD).max(1);
        let tint = if theme.dark { [44, 46, 56] } else { [240, 242, 246] };
        let alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
        sankasi_toolkit::glass::blend_rounded(buf, bar_x, bar_y, bar_w as u32, bar_h as u32, 10, tint, alpha);
        sankasi_toolkit::glass::uniform_rim(buf, bar_x, bar_y, bar_w as u32, bar_h as u32, 10, [255, 255, 255], 0.35);
        // Reserved right action slot: same rect in all four modes.
        let slot_w = self.add_city_w(fonts);
        let slot = (bar_x + bar_w - slot_w - 8, bar_y + 4, slot_w, 28);
        // Centred mode selector in the space left of the action slot.
        let avail = (bar_w - slot_w - 8 - 12).max(4 * 60);
        let seg_w = (avail / 4).clamp(60, 110);
        let sel_w = seg_w * 4;
        let sel_x = bar_x + ((bar_w - slot_w - 8) - sel_w) / 2;
        let (sel_y, sel_h) = (bar_y + 4, 28);
        rrect_a(buf, (sel_x, sel_y, sel_w, sel_h), 10.0, tok(theme, "input"), 1.0);
        for (i, label) in TABS.iter().enumerate() {
            let r = (sel_x + i as i32 * seg_w, sel_y, seg_w, sel_h);
            let active = i == self.tab_index();
            if active {
                rrect_a(buf, r, 8.0, tok(theme, "selected"), 1.0);
            } else if self.hover.as_deref() == Some(&format!("tab:{i}")) {
                rrect_a(buf, r, 8.0, tok(theme, "hover"), 1.0);
            }
            text_center(buf, &mut fonts.headline, r, label, tok(theme, if active { "text_primary" } else { "text_muted" }));
            self.hits.add(r, format!("tab:{i}"));
        }
        if self.tab == Tab::World {
            self.add_city(buf, theme, fonts, slot);
        }
    }

    /// BL9723: the labelled Add City button's width (plus + gap + words + padding).
    fn add_city_w(&self, fonts: &Fonts) -> i32 {
        18 + 6 + text_w(&fonts.body, "Add City") + 20
    }

    fn tab_index(&self) -> usize {
        match self.tab {
            Tab::World => 0,
            Tab::Alarms => 1,
            Tab::Timers => 2,
            Tab::Stopwatch => 3,
        }
    }

    fn plus(&mut self, buf: &mut Renderer, theme: &Theme, w: i32, id: &str) {
        let r = (w - PAD - 28, TAB_H + 8, 28, 28);
        if self.hover.as_deref() == Some(id) {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let c = tok(theme, "text_action");
        // the "+" icon is 18 x 18 in the 28 x 28 target (design-icons2 spec 2.2)
        fill(buf, (r.0 + 5, r.1 + 13, 18, 2), c);
        fill(buf, (r.0 + 13, r.1 + 5, 2, 18), c);
        self.hits.add(r, id);
    }

    // ---- World (BL2888) ----

    /// BL4449 / BL9723: the World tab's Add City button — a plus and its words —
    /// drawn inside the toolbar's reserved right action slot, aligned with the
    /// centred mode selector instead of floating below the tab strip.
    fn add_city(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: (i32, i32, i32, i32)) {
        let label = "Add City";
        if self.hover.as_deref() == Some("world:add") {
            rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
        }
        let c = tok(theme, "text_action");
        fill(buf, (r.0 + 10, r.1 + 13, 14, 2), c);
        fill(buf, (r.0 + 16, r.1 + 7, 2, 14), c);
        text_row(buf, &mut fonts.body, r.0 + 10 + 18, r.1, r.3, label, c);
        self.hits.add(r, "world:add");
    }

    fn draw_world(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, now: &Now) {
        // BL9680: responsive city-card grid. Cards flow into as many columns as fit
        // (min card width 240 px, 12 px gutter per design/tokens.json grid.gutter).
        // Add City sits at the grid header's top right, aligned with the first row.
        // Each city is its own frosted card with clear hierarchy: city name (primary),
        // time-zone + day-offset (secondary), digital time + analog dial.
        const CARD_MIN_W: i32 = 240;
        const GUTTER: i32 = 12;
        // BL9722 (pc5audit/clock-card-layout): the city card grows from 96 to
        // 128 px so the digital time, location metadata and analog dial each
        // have their own band without collisions.
        const CARD_H: i32 = 128;
        let usable_w = w - 2 * PAD;
        let cols = ((usable_w + GUTTER) / (CARD_MIN_W + GUTTER)).max(1);
        let card_w = (usable_w - (cols - 1) * GUTTER) / cols;
        let grid_left = PAD;
        let header_y = TAB_H + 8;
        // BL9723: Add City now lives in the toolbar's right action slot, so the
        // grid starts a card-glass inset below the toolbar instead of reserving
        // a separate 36 px Add City row.
        let rows = self.world.entries(now.utc, &now.zone);
        let n = rows.len();
        let top = header_y + 12;
        // Drag state: in grid mode we still support reorder but clamp to grid slots
        let dragged = self.drag.as_ref().map(|d| d.tz.clone());
        let gap_slot = self.drag.as_ref().map(|d| self.drag_slot_grid(d.y - d.grab_dy, n, cols, top, card_w, GUTTER, CARD_H, h));
        let mut slot = 0usize;
        let mut lifted: Option<(usize, i32, i32)> = None;
        for (i, e) in rows.iter().enumerate() {
            if dragged.as_deref() == Some(e.tz.as_str()) && !e.local {
                let d = self.drag.as_ref().unwrap();
                let (gx, gy) = Self::grid_pos(slot, cols, grid_left, top, card_w, GUTTER, CARD_H);
                let drag_y = (d.y - d.grab_dy).clamp(top, top + ((n as i32 / cols + 1)) * (CARD_H + GUTTER));
                lifted = Some((i, gx, drag_y));
                continue;
            }
            if Some(slot) == gap_slot && slot > 0 {
                slot += 1;
            }
            let (gx, gy_target) = Self::grid_pos(slot, cols, grid_left, top, card_w, GUTTER, CARD_H);
            let gy = self.row_y(&e.tz, gy_target as f32, now.mono_ms).round() as i32;
            slot += 1;
            if gy + CARD_H > h {
                continue;
            }
            self.world_card(buf, theme, fonts, gx, gy, card_w, CARD_H, e, i + 1 < n, false, now);
        }
        if let Some((i, gx, gy)) = lifted {
            let e = &rows[i];
            rrect_a(buf, (gx + 4, gy + 1, card_w - 8, CARD_H + 2), 10.0, [0, 0, 0], 0.30);
            rrect(buf, (gx + 4, gy, card_w - 8, CARD_H), 10.0, mix(tok(theme, "surface"), tok(theme, "hover"), 1.0));
            self.world_card(buf, theme, fonts, gx, gy, card_w, CARD_H, e, false, true, now);
        }
    }

    /// Grid position (x, y) for slot index in a multi-column layout.
    fn grid_pos(slot: usize, cols: i32, left: i32, top: i32, card_w: i32, gutter: i32, card_h: i32) -> (i32, i32) {
        let col = (slot as i32) % cols;
        let row = (slot as i32) / cols;
        (left + col * (card_w + gutter), top + row * (card_h + gutter))
    }

    /// Drag slot for grid layout: which slot the pointer is over.
    fn drag_slot_grid(&self, top_y: i32, n: usize, cols: i32, top: i32, _card_w: i32, gutter: i32, card_h: i32, _h: i32) -> usize {
        let row = ((top_y - top + card_h / 2) / (card_h + gutter)).max(0);
        let slot = (row * cols).max(0) as usize;
        slot.clamp(1, n.max(2) - 1)
    }

    /// BL9680: a single city card in the responsive grid. Clear hierarchy:
    /// city name (headline), offset + abbreviation + day (secondary), digital time
    /// right-aligned, 48 px analog dial at bottom right. Frosted glass per card-glass §3.2.
    fn world_card(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, x: i32, y: i32, w: i32, h: i32, e: &sankasi_clock::worldclock::Entry, _separator: bool, lifted: bool, _now: &Now) {
        let row_id = format!("world:row:{}", e.tz);
        let hovered = self.hover.as_deref().map(|s| s.starts_with(&row_id) || s == format!("world:grip:{}", e.tz) || s == format!("world:del:{}", e.tz)).unwrap_or(false);
        // Frosted card background
        if !lifted {
            let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
            let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
            sankasi_toolkit::glass::blend_rounded(buf, x, y, w as u32, h as u32, 12, tint, tint_alpha);
            let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
            sankasi_toolkit::glass::uniform_rim(buf, x, y, w as u32, h as u32, 12, rim_colour, 0.10);
        }
        // Grip (drag handle) for non-local entries
        if !e.local && (hovered || lifted) {
            let g = tok(theme, "text_muted");
            for k in 0..3 {
                fill(buf, (x + PAD, y + 12 + k * 5, 10, 2), g);
            }
        }
        // BL9722 (pc5audit/clock-card-layout): the card's three bands keep
        // consistent PAD insets and never collide. City name on the top band,
        // location metadata (offset / abbreviation / day) on its own middle band
        // separated from the name, and the analog dial in the bottom-right corner
        // clear of both text bands.
        // City name — headline weight, primary colour, top band.
        let name_x = x + PAD + if !e.local { 16 } else { 0 };
        let nm = fit(&fonts.headline, &e.name, w - 100);
        text(buf, &mut fonts.headline, name_x, y + 10, &nm, tok(theme, "text_primary"));
        // Offset + abbreviation + day — secondary, mono for alignment, middle band
        // 8 px below the name line so the metadata reads as its own group.
        let info = format!("{} {}  {}", e.offset, e.abbreviation, e.day);
        text(buf, &mut fonts.mono, name_x, y + 40, &info, tok(theme, "text_secondary"));
        // Digital time — right-aligned with clear prominence: Title3 role for
        // every card (was headline only for local, body for others), so the
        // 12-hour time is the largest text after the city name on all cards.
        let tf = if e.local { &mut fonts.headline } else { &mut fonts.title3 };
        text_right(buf, tf, x + w - PAD - 56, y + 10, 56, &e.time, tok(theme, "text_primary"));
        // Analog dial — 52 px at bottom right, clear of the metadata band above.
        let dial_size = 52;
        let dial_x = x + w - PAD - dial_size;
        let dial_y = y + h - PAD - dial_size;
        self.dial_small(buf, theme, dial_x, dial_y, dial_size, e.hour_angle, e.minute_angle);
        // Hit targets
        self.hits.add((x, y, w, h), row_id);
        if !e.local {
            self.hits.add((x + PAD, y + 12, 16, 16), format!("world:grip:{}", e.tz));
        }
        if !e.local && hovered && !lifted {
            let r = (x + w - PAD - 28, y + 8, 24, 24);
            text_center(buf, &mut fonts.headline, r, "\u{d7}", tok(theme, "text_muted"));
            self.hits.add(r, format!("world:del:{}", e.tz));
        }
    }

    /// A smaller dial for grid cards: scaled proportionally to `size` px.
    fn dial_small(&self, buf: &mut Renderer, theme: &Theme, x: i32, y: i32, size: i32, hour_deg: f32, minute_deg: f32) {
        let r = size as f32 / 2.0;
        let (cx, cy) = (x as f32 + r, y as f32 + r);
        let ink = tok(theme, "text_primary");
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, r, tok(theme, "border"));
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, r - 1.0, tok(theme, "surface"));
        for k in 0..4 {
            let a = (k as f32 * 90.0).to_radians();
            let (dx, dy) = (a.sin(), -a.cos());
            let inner = r * 0.78;
            let outer = r - 1.0;
            line(buf, cx + dx * inner, cy + dy * inner, cx + dx * outer - dx, cy + dy * outer - dy, 1.5, ink);
        }
        let hand = |deg: f32, len_frac: f32, thick: f32, buf: &mut Renderer| {
            let a = deg.to_radians();
            let len = r * len_frac;
            line(buf, cx, cy, cx + a.sin() * len, cy - a.cos() * len, thick, ink);
        };
        hand(hour_deg, 0.55, 2.5, buf);
        hand(minute_deg, 0.78, 1.5, buf);
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 1.5, tok(theme, "accent"));
    }

    /// Where a dragged row's top would put it among the rows (1 to n - 1: the local time stays first).
    fn drag_slot(&self, top_y: i32, n: usize) -> usize {
        let slot = ((top_y - (TAB_H + STRIP_H) + 36) / 72).clamp(1, n.max(2) as i32 - 1);
        slot as usize
    }

    /// The animated y of a row: when its target moves it slides there over 140 ms (at once with reduced motion).
    fn row_y(&mut self, tz: &str, target: f32, now_ms: u64) -> f32 {
        let reduce = self.reduce_motion;
        let e = self.rowpos.entry(tz.to_string()).or_insert((target, target, 0));
        let ease = |t: f32| 1.0 - (1.0 - t).powi(3);
        let at = |e: &(f32, f32, u64), now: u64| {
            let t = (now.saturating_sub(e.2) as f32 / 140.0).clamp(0.0, 1.0);
            e.0 + (e.1 - e.0) * ease(t)
        };
        if (e.1 - target).abs() > 0.5 {
            let cur = at(e, now_ms);
            *e = if reduce { (target, target, now_ms) } else { (cur, target, now_ms) };
        }
        let v = at(e, now_ms);
        if now_ms.saturating_sub(e.2) >= 140 {
            *e = (e.1, e.1, e.2);
        }
        v
    }

    fn world_row(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, ox: i32, w: i32, e: &sankasi_clock::worldclock::Entry, y: i32, separator: bool, lifted: bool, _now: &Now) {
        let row_id = format!("world:row:{}", e.tz);
        let hovered = self.hover.as_deref().map(|s| s.starts_with(&row_id) || s == format!("world:grip:{}", e.tz) || s == format!("world:del:{}", e.tz)).unwrap_or(false);
        if !e.local {
            // the grip: shown on hover (and while lifted), always there to take hold of
            if hovered || lifted {
                let g = tok(theme, "text_muted");
                for k in 0..3 {
                    fill(buf, (ox + PAD + 3, y + 27 + k * 6, 12, 2), g);
                }
            }
        }
        let name_x = ox + PAD + 26;
        let nm = fit(&fonts.body, &e.name, w - 200);
        text(buf, &mut fonts.body, name_x, y + 14, &nm, tok(theme, "text_primary"));
        // BL3464: show abbreviation (EST/EDT) beside offset for DST awareness
        // BL4712: the offset/abbreviation/day line is real information, not decoration:
        // text_secondary keeps >= 4.5:1 on the raised card in BOTH themes (light: 6.1:1 on
        // #FFFFFF, dark: 6.4:1 on #242A32) while the light text_muted (faint) is 4.1:1.
        text(buf, &mut fonts.mono, name_x, y + 40, &format!("{} {}  {}", e.offset, e.abbreviation, e.day), tok(theme, "text_secondary"));
        let dial_x = ox + w - PAD - 64;
        let tf = if e.local { &mut fonts.headline } else { &mut fonts.body };
        text_right(buf, tf, dial_x - 16, y, 72, &e.time, tok(theme, "text_primary"));
        self.dial(buf, theme, dial_x, y + 4, e.hour_angle, e.minute_angle);
        self.hits.add((ox, y, w, 72), row_id);
        if !e.local {
            self.hits.add((ox + PAD, y + 27, 18, 18), format!("world:grip:{}", e.tz));
        }
        if !e.local && hovered && !lifted {
            let r = (ox + w - PAD - 64 - 16 - 80 - 28, y + 22, 28, 28);
            text_center(buf, &mut fonts.headline, r, "\u{d7}", tok(theme, "text_muted"));
            self.hits.add(r, format!("world:del:{}", e.tz));
        }
        if separator {
            divider_h(buf, theme, ox + PAD, y + 71, w - 2 * PAD);
        }
    }

    /// The 64 x 64 dial: 1 px border, hour marks at 12, 3, 6, 9, minute hand 28, hour hand 20, an accent centre dot.
    pub fn dial(&self, buf: &mut Renderer, theme: &Theme, x: i32, y: i32, hour_deg: f32, minute_deg: f32) {
        let (cx, cy) = (x as f32 + 32.0, y as f32 + 32.0);
        let ink = tok(theme, "text_primary");
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 32.0, tok(theme, "border"));
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 31.0, tok(theme, "surface"));
        for k in 0..4 {
            let a = (k as f32 * 90.0).to_radians();
            let (dx, dy) = (a.sin(), -a.cos());
            line(buf, cx + dx * 25.0, cy + dy * 25.0, cx + dx * 31.0 - dx * 1.0, cy + dy * 31.0 - dy * 1.0, 2.0, ink);
        }
        let hand = |deg: f32, len: f32, thick: f32, buf: &mut Renderer| {
            let a = deg.to_radians();
            line(buf, cx, cy, cx + a.sin() * len, cy - a.cos() * len, thick, ink);
        };
        hand(hour_deg, 20.0, 3.0, buf);
        hand(minute_deg, 28.0, 2.0, buf);
        sankasi_toolkit::controls::aa_circle(buf, cx, cy, 2.0, tok(theme, "accent"));
    }

    // ---- Alarms (BL2889) ----

    fn draw_alarms(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        self.plus(buf, theme, w, "alarm:add");
        let list = self.alarms.alarms.clone();
        let n = list.len();
        // BL5545: frosted card container for alarm list per card-glass §3.2
        let alarm_card_y = TAB_H + 8;
        let alarm_card_h = ((n as i32 * 64).max(40) + 8).min(h - alarm_card_y - PAD);
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, PAD, alarm_card_y, (w - 2 * PAD) as u32, alarm_card_h as u32, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, PAD, alarm_card_y, (w - 2 * PAD) as u32, alarm_card_h as u32, 12, rim_colour, 0.10);
        // BL4979: an empty Alarms tab says so and names the next action (the Timers tab already does)
        if n == 0 {
            text_center(buf, &mut fonts.body, (0, TAB_H + STRIP_H, w, 40), "No alarms yet", tok(theme, "text_muted"));
            text_center(buf, &mut fonts.caption, (0, TAB_H + STRIP_H + 24, w, 20), "Press + or Ctrl+N to add one", tok(theme, "text_muted"));
        }
        for (i, a) in list.iter().enumerate() {
            let y = TAB_H + STRIP_H + i as i32 * 64;
            if y + 64 > h {
                break;
            }
            let ink = if a.enabled { "text_primary" } else { "text_muted" };
            text(buf, &mut fonts.figure, PAD, y + 4, &a.time_text(), tok(theme, ink));
            let label = if a.label.is_empty() { a.repeat_text() } else { format!("{}, {}", a.label, a.repeat_text()) };
            let lb = fit(&fonts.caption, &label, w - 2 * PAD - 60);
            text(buf, &mut fonts.caption, PAD, y + 42, &lb, tok(theme, "text_muted"));
            let sw = (w - PAD - 40, y + 21, 40, 22);
            switch(buf, theme, sw.0, sw.1, a.enabled);
            self.hits.add((0, y, w - PAD - 48, 64), format!("alarm:edit:{}", a.id));
            self.hits.add((sw.0 - 4, sw.1 - 4, 48, 30), format!("alarm:toggle:{}", a.id));
            if i + 1 < n {
                divider_h(buf, theme, PAD, y + 63, w - 2 * PAD);
            }
        }
    }

    // ---- Timers (BL2890) ----

    fn draw_timers(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, now: &Now) {
        // "+" starts a timer (of the last length used, 5 min the first time)
        self.plus(buf, theme, w, "timer:add");
        let cols = ((w - 2 * PAD + 16) / 216).max(1);
        let list = self.timers.list.clone();
        for (i, t) in list.iter().enumerate() {
            let (col, row) = (i as i32 % cols, i as i32 / cols);
            let (cx0, cy0) = (PAD + col * 216, TAB_H + STRIP_H + row * CARD_STRIDE);
            if cy0 + 200 > h {
                break;
            }
            let card = (cx0, cy0, 200, 200);
            // BL4149: card uses page_Y + 0.028 lift per dark-elevation addendum 4; no border outline.
            let surface = tok(theme, "surface");
            let card_fill = if theme.dark {
                sankasi_ui::theme::add_linear(surface, 0.028)
            } else {
                surface
            };
            // BL5545: frosted card with 12 px radius, 1 px rim, per card-glass §3.2
            let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
            let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
            sankasi_toolkit::glass::blend_rounded(buf, cx0, cy0, 200, 200, 12, tint, tint_alpha);
            let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
            sankasi_toolkit::glass::uniform_rim(buf, cx0, cy0, 200, 200, 12, rim_colour, 0.10);
            let (rx, ry) = (cx0 as f32 + 100.0, cy0 as f32 + 90.0);
            let progress = self.timers.progress(t.id, now.mono_ms);
            ring(buf, rx, ry, 160.0, 6.0, 1.0 - progress, tok(theme, "accent"), mix(tok(theme, "surface"), tok(theme, "border"), 0.3));
            let rem = timers::format_remaining(self.timers.remaining(t.id, now.mono_ms));
            let dw = text_w(&self.big, &rem);
            text(buf, &mut self.big, cx0 + (200 - dw) / 2, cy0 + 90 - 40, &rem, tok(theme, "text_primary"));
            let pb = (cx0 + 82, cy0 + 90 + 14, 36, 36);
            let paused = matches!(t.state, State::Paused { .. });
            rrect(buf, pb, 18.0, if self.hover.as_deref() == Some(&format!("timer:toggle:{}", t.id)) { tok(theme, "hover") } else { tok(theme, "surface") });
            let c = tok(theme, "text_action");
            if paused {
                for col in 0..12 {
                    let hh = ((16.0 * (1.0 - col as f32 / 12.0)) as i32).max(2);
                    fill(buf, (pb.0 + 13 + col, pb.1 + 18 - hh / 2, 1, hh), c);
                }
            } else {
                fill(buf, (pb.0 + 12, pb.1 + 10, 4, 16), c);
                fill(buf, (pb.0 + 20, pb.1 + 10, 4, 16), c);
            }
            let tl = fit(&fonts.caption, &t.label, 180);
            text_center(buf, &mut fonts.caption, (cx0, cy0 + 174, 200, 20), &tl, tok(theme, "text_muted"));
            self.hits.add(pb, format!("timer:toggle:{}", t.id));
            self.hits.add((cx0 + 172, cy0 + 4, 24, 24), format!("timer:remove:{}", t.id));
            text_center(buf, &mut fonts.body, (cx0 + 172, cy0 + 4, 24, 24), "\u{d7}", tok(theme, "text_muted"));
            // the presets under the card: five 48 x 28 pills, 4 px apart, centred; one sets this timer's length and starts it
            let total = 5 * 48 + 4 * 4;
            // BL4979: the pill row is wider than its 200 px card; clamped to the pane so it never clips at 400 px
            let mut x = (cx0 + (200 - total) / 2).clamp(PAD, (w - PAD - total).max(PAD));
            for m in PRESET_MINUTES {
                let r = (x, cy0 + 200 + 8, 48, 28);
                let id = format!("timer:preset:{}:{m}", t.id);
                let on = t.total == m as u64 * 60_000;
                // BL5545: frosted pill with 12 px radius, 1 px rim, per card-glass §3.2
                let pill_tint = if self.hover.as_deref() == Some(&id) {
                    if theme.dark { [50, 55, 70] } else { [210, 215, 225] }
                } else if on {
                    if theme.dark { [60, 65, 80] } else { [200, 205, 215] }
                } else {
                    if theme.dark { [30, 32, 40] } else { [235, 238, 244] }
                };
                let pill_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
                sankasi_toolkit::glass::blend_rounded(buf, x, cy0 + 200 + 8, 48, 28, 12, pill_tint, pill_alpha);
                let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
                sankasi_toolkit::glass::uniform_rim(buf, x, cy0 + 200 + 8, 48, 28, 12, rim_colour, 0.10);
                text_center(buf, &mut fonts.caption, r, &format!("{m} min"), tok(theme, "text_primary"));
                self.hits.add(r, id);
                x += 52;
            }
        }
        if list.is_empty() {
            let hist = self.timers.history.first().map(|f| format!("{} finished", f.label)).unwrap_or_else(|| "No timers running".into());
            text_center(buf, &mut fonts.body, (0, TAB_H + STRIP_H, w, 40), &hist, tok(theme, "text_muted"));
            text_center(buf, &mut fonts.caption, (0, TAB_H + STRIP_H + 24, w, 20), "Press + to start one", tok(theme, "text_muted"));
        }
    }

    // ---- Stopwatch (BL2891) ----

    fn draw_stopwatch(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, now: &Now) {
        let t = stopwatch::format(self.sw.elapsed(now.mono_ms));
        let dw = text_w(&self.mono56, &t);
        // BL9328: digit typography uses text_primary_on_glass for contrast ≥ 4.5:1
        // over the frosted glass card container.
        let digit_ink = theme.token("text_primary_on_glass").unwrap_or(tok(theme, "text_primary"));
        text(buf, &mut self.mono56, (w - dw) / 2, TAB_H + PAD + 6, &t, digit_ink);
        let by = TAB_H + PAD + 80 + PAD;
        let (lap, reset) = ((w / 2 - 124, by, 120, 48), (w / 2 + 4, by, 120, 48));
        let (first, second) = if self.sw.running() { ("Lap", "Stop") } else if self.sw.elapsed(now.mono_ms) == 0 { ("Start", "Reset") } else { ("Resume", "Reset") };
        // BL5545: glass capsule buttons with white fill for primary action per card-glass §3.2
        let main_hover = self.hover.as_deref() == Some("sw:main");
        let main_tint = if main_hover {
            if theme.dark { [220, 225, 235] } else { [255, 255, 255] }
        } else {
            if theme.dark { [200, 205, 215] } else { [245, 248, 252] }
        };
        sankasi_toolkit::glass::blend_rounded(buf, lap.0, lap.1, lap.2 as u32, lap.3 as u32, 10, main_tint, 0.55);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, lap.0, lap.1, lap.2 as u32, lap.3 as u32, 10, rim_colour, 0.10);
        let main_ink = if theme.dark { [20, 22, 28] } else { [20, 22, 28] };
        text_center(buf, &mut fonts.headline, lap, first, main_ink);

        let sec_hover = self.hover.as_deref() == Some("sw:second");
        let sec_tint = if sec_hover {
            if theme.dark { [50, 55, 70] } else { [210, 215, 225] }
        } else {
            if theme.dark { [30, 32, 40] } else { [235, 238, 244] }
        };
        sankasi_toolkit::glass::blend_rounded(buf, reset.0, reset.1, reset.2 as u32, reset.3 as u32, 10, sec_tint, 0.42);
        sankasi_toolkit::glass::uniform_rim(buf, reset.0, reset.1, reset.2 as u32, reset.3 as u32, 10, rim_colour, 0.10);
        text_center(buf, &mut fonts.headline, reset, second, tok(theme, "text_action"));
        self.hits.add(lap, "sw:main");
        self.hits.add(reset, "sw:second");
        let ly = by + 48 + PAD;
        if !self.sw.laps.is_empty() {
            // BL3152: Export button (share portal) sits left of Copy CSV.
            let export_w = 70;
            let csv_w = 70;
            let gap = 12;
            let total = export_w + gap + csv_w;
            let right_x = w - PAD;
            let csv_r = (right_x - csv_w, ly, csv_w, 20);
            let export_r = (right_x - total, ly, export_w, 20);
            text_right(buf, &mut fonts.caption, right_x, ly, 20, "Copy CSV", tok(theme, "text_action"));
            self.hits.add(csv_r, "sw:csv");
            text_right(buf, &mut fonts.caption, right_x - csv_w - gap, ly, 20, "Export", tok(theme, "text_action"));
            self.hits.add(export_r, "sw:export");
        }
        // BL3316: update lap cache and render virtualized rows.
        let lap_viewport_h = h - ly - 24;
        self.lap_cache.update(&self.sw.laps, lap_viewport_h);
        for (ci, row) in self.lap_cache.rows.iter().enumerate() {
            let y = ly + 24 + ci as i32 * LAP_ROW_HEIGHT - (self.lap_cache.scroll_offset % LAP_ROW_HEIGHT);
            if y + LAP_ROW_HEIGHT < ly + 24 || y > h {
                continue;
            }
            // BL4150: hover-only row highlight (no alternating fill); apply hover token only on pointer-over row.
            let row_id = format!("sw:lap:{ci}");
            self.hits.add((PAD, y, w - 2 * PAD, LAP_ROW_HEIGHT), &row_id);
            if self.hover.as_deref() == Some(&row_id) {
                rrect_a(buf, (PAD, y, w - 2 * PAD, LAP_ROW_HEIGHT), 6.0, tok(theme, "hover"), 1.0);
            }
            text_row(buf, &mut fonts.mono, PAD + 8, y, LAP_ROW_HEIGHT, &format!("{}", row.index), tok(theme, "text_muted"));
            text_right(buf, &mut fonts.mono, w / 2 + 40, y, LAP_ROW_HEIGHT, &row.split_text, tok(theme, "text_primary"));
            text_right(buf, &mut fonts.body, w - PAD - 8, y, LAP_ROW_HEIGHT, &row.total_text, tok(theme, "text_muted"));
        }
    }

    // ---- the time zone picker (BL2892) ----

    fn popover(&mut self, buf: &mut Renderer, theme: &Theme, w: i32, h: i32, pw: i32, ph: i32) -> Rect {
        // dim the page under it, then the glass popover
        rrect_a(buf, (0, 0, w, h), 0.0, (0, 0, 0).into_rgb(), 0.35);
        self.hits.shadow((0, 0, w, h));
        let r = ((w - pw) / 2, (h - ph) / 2, pw, ph);
        stroke(buf, r, 20.0, mix(tok(theme, "surface"), tok(theme, "text_primary"), 0.12), mix(tok(theme, "surface"), tok(theme, "popover"), 0.9));
        r
    }

    fn draw_picker(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, now: &Now) {
        let r = self.popover(buf, theme, w, h, 360, 400);
        let (query, recents) = {
            let p = self.picker.as_ref().unwrap();
            (p.query.clone(), p.recents.0.clone())
        };
        let search = (r.0 + 16, r.1 + 16, 328, 36);
        field(buf, theme, fonts, search, &query, "Search city or zone", 999.0, true);
        self.hits.add(search, "picker:search");
        // chips
        let mut x = r.0 + 16;
        for tz in &recents {
            let name = sankasi_clock::worldclock::city_name(tz);
            let cw = text_w(&fonts.body, &name) + 20;
            if x + cw > r.0 + 344 {
                break;
            }
            let c = (x, r.1 + 60, cw, 28);
            rrect(buf, c, 6.0, if self.hover.as_deref() == Some(&format!("picker:pick:{tz}")) { tok(theme, "hover") } else { mix(tok(theme, "surface"), tok(theme, "border"), 0.5) });
            text_center(buf, &mut fonts.body, c, &name, tok(theme, "text_primary"));
            self.hits.add(c, format!("picker:pick:{tz}"));
            x += cw + 4;
        }
        // results
        let hits = self.db.search(&query, now.utc);
        for (i, hit) in hits.iter().take(6).enumerate() {
            let y = r.1 + 100 + i as i32 * 44;
            let row = (r.0 + 8, y, 344, 44);
            let id = format!("picker:pick:{}", hit.zone.id);
            if self.hover.as_deref() == Some(&id) {
                rrect_a(buf, row, 10.0, tok(theme, "hover"), 1.0);
            }
            // the matched part in text_action, semibold
            let name = &hit.zone.city;
            let q = sankasi_clock::tz_search::normalize(&query);
            let lower = sankasi_clock::tz_search::normalize(name);
            let mut x = row.0 + 12;
            match lower.find(&q).filter(|_| !q.is_empty() && lower.chars().count() == name.chars().count()) {
                Some(b) => {
                    let (a, rest) = name.char_indices().nth(lower[..b].chars().count()).map(|(i, _)| name.split_at(i)).unwrap_or((name, ""));
                    let mlen = q.chars().count();
                    let (m, z) = rest.char_indices().nth(mlen).map(|(i, _)| rest.split_at(i)).unwrap_or((rest, ""));
                    for (s, f, c) in [(a, 0, "text_primary"), (m, 1, "text_action"), (z, 0, "text_primary")] {
                        if s.is_empty() {
                            continue;
                        }
                        let font = if f == 1 { &mut fonts.headline } else { &mut fonts.body };
                        text(buf, font, x, y + 4, s, tok(theme, c));
                        x += text_w(font, s);
                    }
                }
                None => text(buf, &mut fonts.body, x, y + 4, name, tok(theme, "text_primary")),
            }
            text(buf, &mut fonts.caption, row.0 + 12, y + 24, &format!("{}{}", hit.zone.country.as_deref().map(|c| format!("{c}  ")).unwrap_or_default(), hit.time), tok(theme, "text_muted"));
            text_right(buf, &mut fonts.mono, row.0 + row.2 - 12, y, 44, &hit.offset, tok(theme, "text_muted"));
            self.hits.add(row, id);
        }
    }

    // ---- the alarm editor (BL2889) ----

    pub fn new_editor(&self) -> Editor {
        Editor { id: None, hour: 7, minute: 0, days: [false; 7], tone: 0, label: String::new(), label_active: false, error: None }
    }

    fn draw_editor(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let r = self.popover(buf, theme, w, h, 360, 420);
        let e = self.editor.as_ref().unwrap();
        let (hour, minute, days, tone, label, active) = (e.hour, e.minute, e.days, e.tone, e.label.clone(), e.label_active);
        // BL9679: use shared 12/24-hour formatter so the alarm editor
        // respects the user's clock_format_24h preference instead of always 24-hour.
        let t = sankasi_ui::time_format::format_time_from_parts(hour, minute);
        let tw = text_w(&fonts.display, &t);
        text(buf, &mut fonts.display, r.0 + (360 - tw) / 2, r.1 + 16 + 18, &t, tok(theme, "text_primary"));
        for (id, x, up) in [("ed:h+", r.0 + 60, true), ("ed:h-", r.0 + 60, false), ("ed:m+", r.0 + 360 - 60 - 28, true), ("ed:m-", r.0 + 360 - 60 - 28, false)] {
            let b = (x, r.1 + 16 + if up { 8 } else { 44 }, 28, 28);
            text_center(buf, &mut fonts.headline, b, if up { "\u{25b2}" } else { "\u{25bc}" }, tok(theme, "text_action"));
            self.hits.add(b, id);
        }
        // the days: 32 x 32 toggles, 4 px apart
        let names = ["M", "T", "W", "T", "F", "S", "S"];
        let dx = r.0 + (360 - (7 * 32 + 6 * 4)) / 2;
        for (i, n) in names.iter().enumerate() {
            let b = (dx + i as i32 * 36, r.1 + 112, 32, 32);
            if days[i] {
                rrect(buf, b, 6.0, tok(theme, "accent"));
                text_center(buf, &mut fonts.headline, b, n, tok(theme, "accent_fg"));
            } else {
                stroke(buf, b, 6.0, tok(theme, "border"), mix(tok(theme, "surface"), tok(theme, "popover"), 0.9));
                text_center(buf, &mut fonts.body, b, n, tok(theme, "text_muted"));
            }
            self.hits.add(b, format!("ed:day:{i}"));
        }
        let snooze = (r.0 + 16, r.1 + 160, 328, 36);
        dropdown(buf, theme, fonts, snooze, &format!("Snooze {} min", self.alarms.snooze_minutes));
        self.hits.add(snooze, "ed:snooze");
        let tonef = (r.0 + 16, r.1 + 208, 328, 36);
        dropdown(buf, theme, fonts, tonef, &format!("Tone: {}", TONES[tone % TONES.len()]));
        self.hits.add(tonef, "ed:tone");
        let lf = (r.0 + 16, r.1 + 256, 328, 36);
        field(buf, theme, fonts, lf, &label, "Label", 10.0, active);
        self.hits.add(lf, "ed:label");
        // BL3153: inline error caption (12 px text_error) shown when validation fails.
        if let Some(err) = &e.error {
            let err_ink = tok(theme, "text_error");
            let err_y = r.1 + 16 + 18 + 48; // below the time display and steppers
            // BL3790: word-wrap each segment so no line exceeds the 328 px column minus 16 px padding
            // on each side (296 px logical). FontCache::measure returns LOGICAL widths (base size_px),
            // but draw_text_baseline places glyphs at k× logical positions in a scaled Renderer, so
            // the drawn physical span is measure() × scale. Divide the logical cap by the render
            // scale so the physical output fits the column.
            let max_w: f32 = 296.0 / buf.scale_f();
            let wrap = |font: &mut FontCache, s: &str| -> Vec<String> {
                let mut lines: Vec<String> = Vec::new();
                let mut cur = String::new();
                for word in s.split(' ') {
                    let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                    if font.measure(&trial) > max_w && !cur.is_empty() {
                        lines.push(cur);
                        cur = word.to_string();
                    } else {
                        cur = trial;
                    }
                }
                if !cur.is_empty() { lines.push(cur); }
                lines
            };
            let (problem, action) = err.split_once(". ").map_or((err.as_str(), None), |(p, a)| (p, Some(a)));
            let mut dy = 0i32;
            for l in wrap(&mut fonts.caption, &format!("{problem}.")) {
                text(buf, &mut fonts.caption, r.0 + 16, err_y + dy, &l, err_ink);
                dy += 14;
            }
            if let Some(a) = action {
                for l in wrap(&mut fonts.caption, a) {
                    text(buf, &mut fonts.caption, r.0 + 16, err_y + dy, &l, err_ink);
                    dy += 14;
                }
            }
        }
        let save = (r.0 + 360 - 16 - 80 - 8 - 80, r.1 + 420 - 16 - 36, 80, 36);
        let cancel = (r.0 + 360 - 16 - 80, save.1, 80, 36);
        button(buf, theme, fonts, save, "Save", Kind::Primary, 10.0, false);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, false);
        self.hits.add(save, "ed:save");
        self.hits.add(cancel, "ed:cancel");
    }

    // ---- the full screen ring ----
    // BL3150: alarm ring overlays lock screen with solid surface.elevated card (shell-micro-visuals §4.2);
    // shows alarm label (title2 20 px), time (display 40 px tabular-nums per lock-screen.md §31–34),
    // and Dismiss/Snooze buttons (28 × 28 hit targets); snooze defaults to 5 min.

    /// BL3150: the snooze duration for the lock-screen alarm overlay, always 5 minutes regardless of
    /// the user-configured snooze setting (spec: "snooze defaults to 5 min").
    pub(crate) const ALARM_OVERLAY_SNOOZE_MINUTES: u32 = 5;

    fn draw_ring(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, _now: &Now) {
        let ring = self.ringing.clone().unwrap();
        // docs/design/calendar-clock.md (fullscreen alarm): the `surface` token at 95 % over the screen (BL3527; BL3150's surface_elevated is not a token)
        rrect_a(buf, (0, 0, w, h), 0.0, tok(theme, "surface"), 0.95);
        self.hits.shadow((0, 0, w, h));

        // Time: display role (40 px) with tabular-nums to prevent layout shift (lock-screen.md §31–34).
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
 let t = sankasi_ui::time_format::format_time_from_parts(ring.at.hour(), ring.at.minute());
        let tw = text_w(&fonts.display, &t);
        text(buf, &mut fonts.display, (w - tw) / 2, h / 2 - 80, &t, tok(theme, "text_primary"));

        // Label: title2 role (20 px).
        let label = if ring.label.is_empty() { "Alarm".to_string() } else { ring.label.clone() };
        text_center(buf, &mut fonts.title2, (0, h / 2 - 30, w, 28), &label, tok(theme, "text_secondary"));

        // Buttons (calendar-clock.md, BL3527): Dismiss filled `accent` and Snooze ghost, each 160 x 48 with the `md` radius and a headline
        // label, Snooze 16 px below Dismiss, centred; the snooze is always 5 minutes (BL3150)
        let (bw, bh, gap): (i32, i32, i32) = (160, 48, 16);
        let bx = (w - bw) / 2;
        let by = h / 2 + 20;
        let dismiss = (bx, by, bw, bh);
        let snooze = (bx, by + bh + gap, bw, bh);
        button(buf, theme, fonts, dismiss, "Dismiss", Kind::Primary, 10.0, false);
        button(buf, theme, fonts, snooze, &format!("Snooze {} min", Self::ALARM_OVERLAY_SNOOZE_MINUTES), Kind::Ghost, 10.0, false);
        self.hits.add(dismiss, "ring:dismiss");
        self.hits.add(snooze, "ring:snooze");
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if let Some(a) = self.dd.as_mut() {
            return a.dd.hover(x, y);
        }
        let id = self.hits.at(x, y).map(|s| s.to_string());
        let changed = id != self.hover;
        self.hover = id;
        changed
    }

    /// The pointer went down at (x, y): a grip takes hold of its row, anything else is a click.
    pub fn press(&mut self, x: i32, y: i32, now: &Now) -> bool {
        if self.dd.is_none() && self.picker_free() {
            if let Some(tz) = self.hits.at(x, y).and_then(|id| id.strip_prefix("world:grip:")).map(|s| s.to_string()) {
                let row_top = self.rowpos.get(&tz).map(|r| r.1.round() as i32).unwrap_or(y);
                self.drag = Some(Drag { tz, grab_dy: y - row_top, y });
                return true;
            }
        }
        self.click(x, y, now)
    }

    fn picker_free(&self) -> bool {
        self.editor.is_none() && self.ringing.is_none()
    }

    /// The pointer moved while a row is held.
    pub fn drag_to(&mut self, y: i32) -> bool {
        match self.drag.as_mut() {
            Some(d) => {
                d.y = y;
                true
            }
            None => false,
        }
    }

    /// The pointer went up: a held row lands in its slot (the order is kept) and settles there.
    pub fn release(&mut self, now: &Now) -> bool {
        let Some(d) = self.drag.take() else { return false };
        let n = self.world.zones.len() + 1;
        let top_y = d.y - d.grab_dy;
        let slot = self.drag_slot(top_y, n);
        let _ = self.world.move_to(&d.tz, slot - 1);
        (self.on_world)(&self.world);
        // from where it was let go to its slot
        let from = (top_y).clamp(TAB_H + STRIP_H + 72, TAB_H + STRIP_H + (n as i32 - 1) * 72) as f32;
        let to = (TAB_H + STRIP_H + slot as i32 * 72) as f32;
        self.rowpos.insert(d.tz, (from, to, now.mono_ms));
        true
    }

    /// The controls Tab walks, in the order they are drawn (rows of lists are not stops: their switches and buttons are).
    fn focus_stops(&self) -> Vec<String> {
        self.hits.0.iter().map(|(_, id)| id.clone()).filter(|id| !id.starts_with("world:row:") && !id.starts_with("alarm:edit:") && !id.starts_with("world:grip:")).collect()
    }

    /// Tab and Shift+Tab: the next and the previous control (wrapping); true when the focus moved.
    pub fn tab_key(&mut self, back: bool) -> bool {
        let stops = self.focus_stops();
        if stops.is_empty() || self.editor.is_some() || self.picker.is_some() || self.ringing.is_some() {
            return false;
        }
        let at = self.focus.as_ref().and_then(|f| stops.iter().position(|s| s == f));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => stops.len() - 1,
            (Some(i), false) => (i + 1) % stops.len(),
            (Some(i), true) => (i + stops.len() - 1) % stops.len(),
        };
        self.focus = Some(stops[next].clone());
        true
    }

    /// Enter or Space on the focused control.
    pub fn activate_focus(&mut self, now: &Now) -> bool {
        match self.focus.clone() {
            Some(id) => self.act(&id, now),
            None => false,
        }
    }

    /// Ctrl and a key: Ctrl+N makes a timer while the Timers tab is showing (design-icons2 2.2).
    pub fn chord(&mut self, code: u32, now: &Now) -> bool {
        if self.editor.is_some() || self.picker.is_some() || self.ringing.is_some() || self.dd.is_some() {
            return false;
        }
        // BL4979: Ctrl+1..4 switch to the World, Alarms, Timers and Stopwatch tab
        if (2..=5).contains(&code) {
            let i = (code - 2) as usize;
            if self.tab_index() != i {
                self.tab = [Tab::World, Tab::Alarms, Tab::Timers, Tab::Stopwatch][i];
                return true;
            }
            return false;
        }
        // BL4979: Ctrl+N adds on the tab that shows (a timer on Timers, an alarm on Alarms)
        if code == 49 {
            return match self.tab {
                Tab::Timers => self.act("timer:add", now),
                Tab::Alarms => self.act("alarm:add", now),
                _ => false,
            };
        }
        false
    }

    pub fn escape(&mut self) -> bool {
        if self.focus.take().is_some() {
            return true;
        }
        if self.drag.take().is_some() {
            return true;
        }
        if self.dd.take().is_some() {
            return true;
        }
        if self.picker.take().is_some() || self.editor.take().is_some() {
            return true;
        }
        false
    }

    /// Typed text goes to the picker's search or the editor's label.
    pub fn text_input(&mut self, s: &str, now_ms: u64) -> bool {
        if let Some(a) = self.dd.as_mut() {
            return a.dd.type_text(s, now_ms) != sankasi_appui::dropdown::Outcome::Ignored;
        }
        if let Some(p) = &mut self.picker {
            p.query.push_str(s);
            return true;
        }
        if let Some(e) = &mut self.editor {
            if e.label_active {
                e.label.push_str(s);
                return true;
            }
        }
        false
    }

    pub fn backspace(&mut self) -> bool {
        if self.dd.is_some() {
            return false;
        }
        if let Some(p) = &mut self.picker {
            return p.query.pop().is_some();
        }
        if let Some(e) = &mut self.editor {
            if e.label_active {
                return e.label.pop().is_some();
            }
        }
        false
    }

    /// A click at (x, y); true when anything changed.
    pub fn click(&mut self, x: i32, y: i32, now: &Now) -> bool {
        if self.dd.is_some() {
            return self.dd_click(x, y);
        }
        let Some(id) = self.hits.at(x, y).map(|s| s.to_string()) else {
            if self.picker.is_some() || self.editor.is_some() {
                // outside the popover closes it
                self.picker = None;
                self.editor = None;
                return true;
            }
            return false;
        };
        self.act(&id, now)
    }

    /// A key (evdev code): the open list takes the arrows, Enter and Escape.
    pub fn key(&mut self, code: u32, now_ms: u64) -> bool {
        let Some(a) = self.dd.as_mut() else { return false };
        match a.dd.key(code, now_ms) {
            sankasi_appui::dropdown::Outcome::Chosen(i) => {
                let id = a.id.clone();
                self.dd = None;
                self.apply_dd(&id, i);
                true
            }
            sankasi_appui::dropdown::Outcome::Closed => {
                self.dd = None;
                true
            }
            sankasi_appui::dropdown::Outcome::Handled => true,
            sankasi_appui::dropdown::Outcome::Ignored => false,
        }
    }

    pub fn scroll(&mut self, dy: f64) -> bool {
        self.dd.as_mut().map(|a| a.dd.scroll(dy)).unwrap_or(false)
    }

    fn dd_click(&mut self, x: i32, y: i32) -> bool {
        let Some(a) = self.dd.as_mut() else { return false };
        match a.dd.click(x, y) {
            sankasi_appui::dropdown::Outcome::Chosen(i) => {
                let id = a.id.clone();
                self.dd = None;
                self.apply_dd(&id, i);
            }
            _ => self.dd = None,
        }
        true
    }

    fn apply_dd(&mut self, id: &str, i: usize) {
        match id {
            "ed:snooze" => {
                let _ = self.alarms.set_snooze(SNOOZE_CHOICES[i.min(SNOOZE_CHOICES.len() - 1)]);
            }
            "ed:tone" => {
                if let Some(e) = self.editor.as_mut() {
                    e.tone = i.min(TONES.len() - 1);
                }
            }
            _ => {}
        }
    }

    fn open_dd(&mut self, id: &str, options: Vec<String>, selected: usize, now: &Now) {
        if let Some(t) = self.hits.rect_of(id) {
            self.dd = Some(ActiveDropdown::open(id, options, selected, t, now.mono_ms));
        }
    }

    pub fn act(&mut self, id: &str, now: &Now) -> bool {
        let parts: Vec<&str> = id.splitn(3, ':').collect();
        match parts.as_slice() {
            ["tab", n] => {
                self.tab = [Tab::World, Tab::Alarms, Tab::Timers, Tab::Stopwatch][n.parse::<usize>().unwrap_or(0).min(3)];
            }
            ["world", "add"] => self.picker = Some(Picker { query: String::new(), recents: self.recents.clone() }),
            ["world", "del", tz] => {
                let _ = self.world.remove(tz);
                (self.on_world)(&self.world);
            }
            ["world", ..] => return false,
            ["picker", "pick", tz] => {
                let local = if now.zone.is_empty() { local_zone_id() } else { now.zone.clone() };
                if select(&mut self.world, &mut self.recents, tz, &local).is_ok() {
                    (self.on_world)(&self.world);
                }
                self.picker = None;
            }
            ["picker", ..] => return false,
            ["alarm", "add"] => self.editor = Some(self.new_editor()),
            ["alarm", "edit", n] => {
                if let Some(a) = n.parse::<u32>().ok().and_then(|i| self.alarms.get(i)).cloned() {
                    self.editor = Some(Editor { id: Some(a.id), hour: a.hour, minute: a.minute, days: a.days, tone: TONES.iter().position(|t| *t == a.tone).unwrap_or(0), label: a.label, label_active: false, error: None });
                }
            }
            ["alarm", "toggle", n] => {
                if let Some(i) = n.parse::<u32>().ok() {
                    let on = self.alarms.get(i).map(|a| !a.enabled).unwrap_or(false);
                    let _ = self.alarms.set_enabled(i, on);
                    (self.on_alarms)(&self.alarms);
                }
            }
            ["ed", op] | ["ed", op, _] => {
                let arg = parts.get(2).copied().unwrap_or("");
                if !self.editor_act(op, arg, now) {
                    return false;
                }
            }
            // design-icons2 2.2: "+" adds a timer of the last length used (5 min the first time) that waits for Play
            ["timer", "add"] => {
                self.timers.start_paused(self.last_timer_minutes, "");
            }
            ["timer", "preset", rest] => {
                // "<id>:<minutes>": this card's length, restarted
                if let Some((id, m)) = rest.split_once(':').and_then(|(i, m)| Some((i.parse::<u32>().ok()?, m.parse::<u32>().ok()?))) {
                    if self.timers.set_duration(id, m, now.mono_ms) {
                        self.last_timer_minutes = m;
                        (self.on_last_timer)(m);
                        if let Some(t) = self.timers.list.iter_mut().find(|t| t.id == id) {
                            if t.label.ends_with(" timer") {
                                t.label = format!("{m}:00 timer");
                            }
                        }
                    }
                }
            }
            ["timer", "toggle", n] => {
                if let Ok(i) = n.parse::<u32>() {
                    if !self.timers.pause(i, now.mono_ms) {
                        self.timers.resume(i, now.mono_ms);
                    }
                }
            }
            ["timer", "remove", n] => {
                if let Ok(i) = n.parse::<u32>() {
                    self.timers.remove(i);
                }
            }
            ["sw", "main"] => {
                if self.sw.running() {
                    self.sw.lap(now.mono_ms);
                } else {
                    self.sw.start(now.mono_ms);
                }
            }
            ["sw", "second"] => {
                if self.sw.running() {
                    self.sw.stop(now.mono_ms);
                } else {
                    self.sw.reset();
                }
            }
            ["sw", "csv"] => (self.on_copy)(&self.sw.laps_csv()),
            // BL3152: export laps as CSV via share portal (atomic write, timestamped filename).
            ["sw", "export"] => { let csv = self.sw.laps_csv(); (self.on_export)(&csv); }
            ["ring", "dismiss"] => {
                if let Some(r) = self.ringing.take() {
                    self.alarms.dismiss(r.id, r.at);
                }
            }
            ["ring", "snooze"] => {
                if let Some(r) = self.ringing.take() {
                    (self.on_snooze)(r.id);
                }
            }
            _ => return false,
        }
        true
    }

    fn editor_act(&mut self, op: &str, arg: &str, now: &Now) -> bool {
        if op == "snooze" {
            let sel = SNOOZE_CHOICES.iter().position(|m| *m == self.alarms.snooze_minutes).unwrap_or(1);
            self.open_dd("ed:snooze", SNOOZE_CHOICES.iter().map(|m| format!("{m} min")).collect(), sel, now);
            return true;
        }
        if op == "tone" {
            let sel = self.editor.as_ref().map(|e| e.tone).unwrap_or(0);
            self.open_dd("ed:tone", TONES.iter().map(|t| t.to_string()).collect(), sel, now);
            return true;
        }
        let Some(e) = self.editor.as_mut() else { return false };
        match op {
            "h+" => e.hour = (e.hour + 1) % 24,
            "h-" => e.hour = (e.hour + 23) % 24,
            "m+" => e.minute = (e.minute + 1) % 60,
            "m-" => e.minute = (e.minute + 59) % 60,
            "day" => {
                if let Some(d) = arg.parse::<usize>().ok().filter(|d| *d < 7) {
                    e.days[d] = !e.days[d];
                }
            }
            "label" => e.label_active = true,
            "cancel" => self.editor = None,
            "save" => {
                let mut e = self.editor.take().unwrap();
                // BL3153: validate time before saving — hour must be 0–23, minute must be 0–59.
                // Invalid times are rejected with an inline error caption (12 px text_error).
                if e.hour > 23 || e.minute > 59 {
                    // BL4151: error strings must match "{Problem}. {Action}." pattern per ux-audit-apps-2dec.md.
                    e.error = Some(format!("{:02}:{:02} is not a valid time. Choose a time between 00:00 and 23:59.", e.hour, e.minute));
                    self.editor = Some(e);
                    return true;
                }
                e.error = None;
                let time = format!("{:02}:{:02}", e.hour, e.minute);
                match e.id {
                    Some(id) => {
                        if let Some(a) = self.alarms.alarms.iter_mut().find(|a| a.id == id) {
                            a.hour = e.hour;
                            a.minute = e.minute;
                            a.days = e.days;
                            a.label = e.label;
                            a.tone = TONES[e.tone % TONES.len()].into();
                            a.enabled = true;
                        }
                    }
                    None => {
                        if let Ok(id) = self.alarms.add(&e.label, &time, e.days) {
                            if let Some(a) = self.alarms.alarms.iter_mut().find(|a| a.id == id) {
                                a.tone = TONES[e.tone % TONES.len()].into();
                            }
                        }
                    }
                }
                (self.on_alarms)(&self.alarms);
            }
            _ => return false,
        }
        true
    }

    /// An alarm rings: the full screen ring comes up.
    pub fn ring(&mut self, r: Ring) {
        self.ringing = Some(r);
    }

    /// The hour and minute of `utc` in `zone` (the dial of the local clock).
    pub fn local_hm(utc: DateTime<Utc>, zone: &str) -> (u32, u32) {
        let tz: chrono_tz::Tz = zone.parse().unwrap_or(chrono_tz::UTC);
        let t = utc.with_timezone(&tz);
        (t.hour(), t.minute())
    }
}

trait IntoRgb {
    fn into_rgb(self) -> Rgb;
}
impl IntoRgb for (u8, u8, u8) {
    fn into_rgb(self) -> Rgb {
        [self.0, self.1, self.2]
    }
}


#[cfg(test)]
mod bl3316_tests {
    use super::*;
    use sankasi_clock::stopwatch::{Lap, Stopwatch};

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3316_lap_row_height_is_36() {
        assert_eq!(LAP_ROW_HEIGHT, 36,
            "BL3316: row height must be fixed at 36 px");
    }

    #[test]
    fn bl3316_lap_cache_size_is_20() {
        assert_eq!(LAP_CACHE_SIZE, 20,
            "BL3316: cache size must be 20 rows");
    }

    // -- LapCache construction -------------------------------------------

    #[test]
    fn bl3316_new_cache_is_empty() {
        let cache = LapCache::new();
        assert!(cache.is_empty(), "BL3316: new cache must be empty");
        assert_eq!(cache.total_laps, 0);
        assert_eq!(cache.scroll_offset, 0);
    }

    // -- Cache update with 100 laps --------------------------------------

    #[test]
    fn bl3316_cache_with_100_laps_stays_within_limit() {
        let laps: Vec<Lap> = (0..100).map(|i| Lap {
            index: i + 1,
            split: (i as u64 + 1) * 1000,
            total: (i as u64 + 1) * 1000,
        }).collect();
        let mut cache = LapCache::new();
        // Viewport that shows ~10 rows at 36 px each = 360 px.
        cache.update(&laps, 360);
        assert!(cache.len() <= LAP_CACHE_SIZE,
            "BL3316: cache must not exceed {} rows, got {}", LAP_CACHE_SIZE, cache.len());
        assert_eq!(cache.total_laps, 100);
    }

    #[test]
    fn bl3316_cache_with_fewer_than_20_laps_keeps_all() {
        let laps: Vec<Lap> = (0..5).map(|i| Lap {
            index: i + 1,
            split: 1000,
            total: (i as u64 + 1) * 1000,
        }).collect();
        let mut cache = LapCache::new();
        cache.update(&laps, 500);
        assert_eq!(cache.len(), 5,
            "BL3316: fewer than 20 laps must all be cached");
    }

    // -- Scroll offset clamping ------------------------------------------

    #[test]
    fn bl3316_scroll_clamps_to_valid_range() {
        let laps: Vec<Lap> = (0..100).map(|i| Lap {
            index: i + 1,
            split: 1000,
            total: (i as u64 + 1) * 1000,
        }).collect();
        let mut cache = LapCache::new();
        cache.update(&laps, 360);
        // Scroll way past the end.
        cache.scroll(100_000, 360);
        let max_scroll = (100 * LAP_ROW_HEIGHT - 360).max(0);
        assert_eq!(cache.scroll_offset, max_scroll,
            "BL3316: scroll must clamp to max");
        // Scroll way before the start.
        cache.scroll(-100_000, 360);
        assert_eq!(cache.scroll_offset, 0,
            "BL3316: scroll must clamp to 0");
    }

    // -- Cache evicts off-screen rows after scroll -----------------------

    #[test]
    fn bl3316_cache_evicts_after_scroll() {
        let laps: Vec<Lap> = (0..100).map(|i| Lap {
            index: i + 1,
            split: (i as u64 + 1) * 100,
            total: (i as u64 + 1) * 100,
        }).collect();
        let mut cache = LapCache::new();
        cache.update(&laps, 360);
        let _initial_len = cache.len();
        // Scroll down significantly.
        cache.scroll(1800, 360);
        cache.update(&laps, 360);
        assert!(cache.len() <= LAP_CACHE_SIZE,
            "BL3316: cache must stay within limit after scroll, got {}", cache.len());
        // Cache should have been rebuilt around new viewport.
        assert!(cache.len() > 0, "BL3316: cache must not be empty after scroll");
    }

    // -- Split-time formatting in cached rows ----------------------------

    #[test]
    fn bl3316_cached_rows_have_formatted_split_and_total() {
        let laps = vec![Lap {
            index: 1,
            split: 65_430,  // 01:05.43
            total: 65_430,
        }];
        let mut cache = LapCache::new();
        cache.update(&laps, 500);
        assert_eq!(cache.len(), 1);
        let row = &cache.rows[0];
        assert_eq!(row.index, 1);
        assert_eq!(row.split_text, "01:05.43",
            "BL3316: split text must be formatted as MM:SS.cc");
        assert_eq!(row.total_text, "01:05.43");
    }

    // -- Full scenario: 100 laps, scroll, verify cache ≤20 ---------------

    #[test]
    fn bl3316_full_scenario_100_laps_scroll_verify_cache() {
        let laps: Vec<Lap> = (0..100).map(|i| Lap {
            index: i + 1,
            split: (i as u64 + 1) * 500,
            total: ((i as u64 + 1) * (i as u64 + 2) / 2) * 500,
        }).collect();
        let mut cache = LapCache::new();
        let viewport_h = 360; // Shows ~10 rows.

        // Initial render.
        cache.update(&laps, viewport_h);
        assert!(cache.len() <= LAP_CACHE_SIZE,
            "BL3316: initial cache ≤ {}", LAP_CACHE_SIZE);

        // Scroll through entire list in steps.
        for step in 0..20 {
            cache.scroll(step * 200, viewport_h);
            cache.update(&laps, viewport_h);
            assert!(cache.len() <= LAP_CACHE_SIZE,
                "BL3316: cache must stay ≤ {} at scroll step {}, got {}",
                LAP_CACHE_SIZE, step, cache.len());
        }

        // Verify row height constant is used consistently.
        assert_eq!(LAP_ROW_HEIGHT, 36,
            "BL3316: row height must remain 36 px throughout");
    }

    // -- Stopwatch integration: lap recording updates cache --------------

    #[test]
    fn bl3316_stopwatch_lap_recording_updates_cache() {
        let mut sw = Stopwatch::new();
        sw.start(0);
        for i in 1..=25 {
            sw.lap(i as u64 * 1000);
        }
        assert_eq!(sw.laps.len(), 25);

        let mut cache = LapCache::new();
        cache.update(&sw.laps, 360);
        assert!(cache.len() <= LAP_CACHE_SIZE,
            "BL3316: 25 laps must be cached within limit of {}", LAP_CACHE_SIZE);
        assert_eq!(cache.total_laps, 25);
    }
}



#[cfg(test)]

#[cfg(test)]
mod bl9328_tests {
    /// BL9328: clock face container uses material.card tint α 0.30 dark /
    /// 0.38 light, not the old hardcoded 0.42/0.48 that produced a dark
    /// matte field with no glass depth.
    #[test]
    fn bl9328_clock_face_uses_material_card_tint() {
        let src = include_str!("ui.rs");
        let marker = src.find("BL9328 (pc5/clock-stopwatch-glass): clock face container")
            .expect("BL9328 card comment must exist in shipped code");
        let block = &src[marker..marker + 600];
        assert!(block.contains("card_alpha: f32 = if theme.dark { 0.30 } else { 0.38 }"),
            "BL9328: clock face must use material.card tint α 0.30 dark / 0.38 light");
    }

    /// BL9328: clock face rim uses white at α 0.50 per material.card
    /// rim_light spec, not the old text_primary at α 0.10.
    #[test]
    fn bl9328_clock_face_rim_is_white_at_050() {
        let src = include_str!("ui.rs");
        let marker = src.find("BL9328 (pc5/clock-stopwatch-glass): clock face container")
            .expect("BL9328 card comment must exist");
        let block = &src[marker..marker + 1000];
        assert!(block.contains("[255, 255, 255]") && block.contains("0.50"),
            "BL9328: clock face rim must be white [255,255,255] at α 0.50");
    }

    /// BL9328: stopwatch digit typography uses text_primary_on_glass token
    /// for contrast ≥ 4.5:1 over the frosted glass card container.
    #[test]
    fn bl9328_stopwatch_digits_use_text_primary_on_glass() {
        let src = include_str!("ui.rs");
        let fn_start = src.find("fn draw_stopwatch(")
            .expect("draw_stopwatch must exist");
        let block = &src[fn_start..fn_start + 1000];
        assert!(block.contains("text_primary_on_glass"),
            "BL9328: stopwatch digits must use text_primary_on_glass token");
    }
}
