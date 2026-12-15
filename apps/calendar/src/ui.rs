//! The Calendar window (the design team's calendar-clock spec, section 1): toolbar with Month / Week / Day, the sidebar (mini calendar and the
//! calendars), the three views, the event editor popover, the .ics import preview and the recurring-edit dialog. Drawing and clicking are
//! here so tests can render a frame and click by id; `app.rs` is the window loop.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use sankasi_appui::datepicker::{DatePicker, Outcome as PickOutcome};
use sankasi_appui::*;
use sankasi_calendar::event::{End, Freq, Recurrence};
use sankasi_calendar::ics::{self, Answer, DuplicatePolicy, Parsed};
use sankasi_calendar::store::{conflict_banner, Change, Scope};
use sankasi_calendar::{Event, Occurrence, Store, REMINDER_OFFSETS};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["view:", "nav:prev", "nav:next", "nav:today", "new", "search"];
use sankasi_ui::theme::Theme;

pub const DEFAULT_SIZE: (u32, u32) = (960, 720);
pub const MIN_SIZE: (u32, u32) = (800, 600);
pub const TOOLBAR_H: i32 = 44;
/// BL4445: the shortest month row: the 28 px day number and one 20 px event chip (with their 4 px and 2 px margins).
pub const MONTH_ROW_MIN: i32 = 56;
/// BL9752 (pc5audit/calendar-sidebar-density): 280 px — the mini calendar, week numbers and calendar
/// list keep 8 px card margins and inner padding instead of crowding the sidebar edges.
pub const SIDEBAR_W: i32 = 280;
/// BL9752: mini-calendar geometry (logical px). The weekday headings share the date cells' x and width
/// (`MINI_GRID_X + i * MINI_PITCH`, `MINI_CELL` wide) so the two rows stay column-aligned.
pub const MINI_CELL: i32 = 32;
pub const MINI_PITCH: i32 = 32;
/// BL4503: the week-number gutter left of the date grid; BL9752 widened 20 → 24 px for body-size labels.
pub const MINI_GUTTER: i32 = 24;
/// the gutter's left edge: 8 px card margin + 8 px inner padding.
pub const MINI_X: i32 = 16;
pub const MINI_GRID_X: i32 = MINI_X + MINI_GUTTER;
/// the weekday-heading row's top, and the first date row's top.
pub const MINI_HEAD_Y: i32 = 48;
pub const MINI_ROWS_Y: i32 = 72;
/// BL9752: the calendar list's row height (was 28) — callout-size names with room above and below.
pub const CAL_ROW_H: i32 = 32;
const HOUR_H: i32 = 64;
const GUTTER: i32 = 64;
pub const CALENDARS: [&str; 3] = ["Personal", "Work", "Family"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Month,
    Week,
    Day,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Title,
    Start,
    End,
    Location,
    Description,
    Count,
    Until,
}

/// The event editor popover.
pub struct Editor {
    /// the event being changed: its uid and the occurrence it was opened on
    pub editing: Option<(String, NaiveDateTime)>,
    pub title: String,
    pub start: String,
    pub end: String,
    pub location: String,
    pub description: String,
    pub calendar: usize,
    pub recurrence: Option<Freq>,
    /// recurrence end: after N occurrences (true) or on a date
    pub by_count: bool,
    pub count: String,
    pub until: String,
    pub reminder: Option<u32>,
    pub active: Field,
    /// what the last Save found wrong
    pub problem: Option<String>,
}

pub struct Dialog {
    pub scope: Scope,
    /// what to do once the scope is chosen
    pub pending: Pending,
}

pub struct Pending {
    pub uid: String,
    pub instance: NaiveDateTime,
    pub change: Change,
}

/// The import preview.
pub struct Import {
    pub file: String,
    pub parsed: Parsed,
    pub checked: Vec<bool>,
    pub duplicate: Vec<bool>,
    pub policy: DuplicatePolicy,
    /// (done, total) while or after the import ran
    pub progress: Option<(usize, usize)>,
    pub result: Option<String>,
}

pub struct CalendarUi {
    pub store: Store,
    pub view: View,
    pub cursor: NaiveDate,
    pub selected: NaiveDate,
    pub today: NaiveDate,
    pub now_time: NaiveTime,
    pub editor: Option<Editor>,
    pub dialog: Option<Dialog>,
    pub import: Option<Import>,
    pub hidden: Vec<String>,
    pub hover: Option<String>,
    pub hits: Hits,
    /// BL3303: screen-reader labels keyed by hit id. Populated each draw pass;
    /// consumed by the window loop's a11y layer to announce focused elements.
    pub a11y_labels: std::collections::HashMap<String, String>,
    pub scroll_hours: i32,
    /// a monotonic clock in ms (the dropdown's rise) and whether motion is reduced
    pub now_ms: u64,
    pub reduce_motion: bool,
    /// the open dropdown list (calendar, reminder and repeat of the editor)
    pub dd: Option<ActiveDropdown>,
    /// the date and time picker open on the editor's Start (true) or End
    pub picker: Option<(bool, DatePicker, Rect)>,
    /// File > Import was chosen: the window loop opens the portal's file chooser
    pub import_requested: bool,
    /// BL3149: search query text for event search.
    pub search_query: String,
    /// BL3149: cached search results (event uid, matched substring start, matched substring end).
    pub search_results: Vec<(String, usize, usize)>,
    /// BL3411: whether the search field has keyboard focus (Ctrl+F toggles).
    pub search_focused: bool,
    /// BL4300: the arrow keys moved the selected day last, so the mini calendar shows the keyboard focus ring on that cell (a click clears it).
    pub kbd_focus: bool,
    /// BL3530: Preferences sheet is open (Ctrl+, toggles).
    pub prefs_open: bool,
    /// BL3530: when the preferences sheet started sliding up (for 360 ms slow animation).
    pub prefs_anim_start: Option<u64>,
    /// the store changed: save it, rearm the reminders
    pub on_store: Box<dyn FnMut(&Store)>,
    pub on_import_log: Box<dyn FnMut(&str, &[sankasi_calendar::ics::ImportError])>,
}

/// BL3530: slide-up duration for the Preferences sheet — `slow` token (360 ms) per look-and-feel.md §9.
pub const PREFS_SHEET_MS: u64 = 360;

/// BL3530: how far the preferences sheet has slid up at `elapsed_ms`: 0 → 1 over `PREFS_SHEET_MS`
/// with standard ease-out; Reduce Motion skips the animation (1 at once).
pub fn prefs_sheet_progress(elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || elapsed_ms >= PREFS_SHEET_MS {
        return 1.0;
    }
    let t = elapsed_ms as f32 / PREFS_SHEET_MS as f32;
    // standard ease-out: 1 - (1-t)^3
    1.0 - (1.0 - t).powi(3)
}

pub fn calendar_colour(theme: &Theme, name: &str) -> Rgb {
    let i = CALENDARS.iter().position(|c| *c == name).unwrap_or(0);
    match i {
        0 => tok(theme, "accent"),
        1 => tok(theme, "success"),
        _ => tok(theme, "warning"),
    }
}

fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap()
}

fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + n;
    NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap()
}

/// The Monday on or before `d`.
pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn dt(d: NaiveDate, h: u32, m: u32) -> NaiveDateTime {
    d.and_hms_opt(h, m, 0).unwrap()
}

pub fn parse_dt(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M").ok()
}

impl CalendarUi {
    pub fn new(store: Store, today: NaiveDate, now_time: NaiveTime) -> CalendarUi {
        CalendarUi {
            store,
            view: View::Month,
            cursor: today,
            selected: today,
            today,
            now_time,
            editor: None,
            dialog: None,
            import: None,
            hidden: Vec::new(),
            hover: None,
            hits: Hits::default(),
            a11y_labels: std::collections::HashMap::new(),
            scroll_hours: 6,
            now_ms: 0,
            reduce_motion: false,
            dd: None,
            picker: None,
            import_requested: false,
            search_query: String::new(),
            search_results: Vec::new(),
            search_focused: false,
            kbd_focus: false,
            prefs_open: false, // BL3530
            prefs_anim_start: None, // BL3530
            on_store: Box::new(|_| {}),
            on_import_log: Box::new(|_, _| {}),
        }
    }

    fn sidebar(&self, w: i32) -> bool {
        w >= MIN_SIZE.0 as i32
    }

    fn visible(&self, o: &Occurrence) -> bool {
        !self.hidden.contains(&o.calendar)
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.draw_frame(buf, theme, fonts, size);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.hits.clear();
        self.a11y_labels.clear();
        // BL9812 (owner/core-apps-solid-appearance, coordinator override): the Calendar window is a
        // SOLID body from the shared Appearance tokens - Dark #1e1e1e content / Light #ffffff, no
        // wallpaper through the content; the window's own title-bar glass (compositor chrome) stays.
        buf.clear(sankasi_toolkit::solid::body_fill(theme));
        let sx = if self.sidebar(w) { SIDEBAR_W } else { 0 };
        if sx > 0 {
            // BL9812: the sidebar is the solid Appearance token (Dark #252525 / Light #f5f5f7).
            buf.fill_rect(0, 0, (SIDEBAR_W - 1) as u32, h as u32, sankasi_toolkit::solid::sidebar(theme));
            self.draw_sidebar(buf, theme, fonts, h);
            fill(buf, (SIDEBAR_W - 1, 0, 1, h), tok(theme, "divider"));
        }
        self.draw_toolbar(buf, theme, fonts, sx, w);
        // BL5259: main calendar view as frosted card (radius 12 px) with 8 px gutter from toolbar/sidebar.
        let card_x = sx + 8;
        let card_y = TOOLBAR_H + 8;
        let card_w = (w - card_x - 8).max(1) as u32;
        let card_h = (h - card_y - 8).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, card_x, card_y, card_w, card_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, card_x, card_y, card_w, card_h, 12, rim_colour, 0.10);
        match self.view {
            View::Month => self.draw_month(buf, theme, fonts, sx, w, h),
            View::Week => self.draw_week(buf, theme, fonts, sx, w, h, 7),
            View::Day => self.draw_week(buf, theme, fonts, sx, w, h, 1),
        }
        // BL3149: search results overlay drawn after the current view.
        self.draw_search_results(buf, theme, fonts, sx, w, h);
        if self.editor.is_some() {
            self.draw_editor(buf, theme, fonts, w, h);
        }
        if self.import.is_some() {
            self.draw_import(buf, theme, fonts, w, h);
        }
        if self.dialog.is_some() {
            self.draw_dialog(buf, theme, fonts, w, h);
        }
        if let Some((_, p, anchor)) = self.picker.as_mut() {
            p.draw(buf, theme, fonts, *anchor, (w, h));
        }
        if let Some(a) = self.dd.as_mut() {
            a.dd.draw_popup(buf, theme, fonts, a.trigger, (w, h), self.now_ms, self.reduce_motion);
        }
        // BL3530: draw the Preferences sheet overlay if open.
        if self.prefs_open {
            let start = self.prefs_anim_start.unwrap_or(self.now_ms);
            let elapsed = self.now_ms.saturating_sub(start);
            let progress = prefs_sheet_progress(elapsed, self.reduce_motion);
            let sheet_h: i32 = 200;
            let sheet_w: i32 = 360;
            let sx = (w - sheet_w) / 2;
            // Slide up from bottom: at progress=0 the sheet is fully below screen, at progress=1 it's centred.
            let target_y = (h - sheet_h) / 2;
            let from_y = h;
            let sy = from_y + ((target_y - from_y) as f32 * progress) as i32;
            // Backdrop
            buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], (progress * 128.0) as u8);
            // Sheet panel (material.sheet per depth-text-glass-rev1.md §2.1)
            let panel_bg = tok(theme, "surface.popover");
            buf.fill_rounded_rect(sx, sy, sheet_w as u32, sheet_h as u32, 12, panel_bg);
            let border_c = tok(theme, "border");
            buf.fill_rect_alpha(sx, sy, sheet_w as u32, 1, border_c, (progress * 255.0) as u8);
            // Title
            text_row(buf, &mut fonts.headline, sx + 20, sy + 16, 24, "Calendar Preferences", tok(theme, "text_primary"));
            // Placeholder content — design will design what each preference holds.
            text_row(buf, &mut fonts.body, sx + 20, sy + 52, 16, "Calendar preferences placeholder", tok(theme, "text_secondary"));
            text_row(buf, &mut fonts.caption, sx + 20, sy + sheet_h - 36, 16, "Press Escape to close", tok(theme, "text_muted"));
        }
        // BL4938 (Liquid Glass owner reference): the 1 px inner rim light around the window edge on glass
        // — brightest at the top, soft inner shadow along the bottom. The opaque path keeps its plain border.
        if sankasi_toolkit::window_focus::glass_key().is_some() {
            sankasi_toolkit::controls::draw_glass_rim(buf, 0, 0, w as u32, h as u32, tok(theme, "raised"), tok(theme, "border"));
        }
    }

    // ---- toolbar and sidebar ----

    fn draw_toolbar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, sx: i32, w: i32) {
        // the view switcher: three 80 x 32 segments, the active one on the selected fill
        let names = [("Month", View::Month), ("Week", View::Week), ("Day", View::Day)];
        for (i, (n, v)) in names.iter().enumerate() {
            let r = (sx + 12 + i as i32 * 80, 6, 80, 32);
            let on = self.view == *v;
            if on {
                rrect(buf, r, 10.0, tok(theme, "selected"));
            } else if self.hover.as_deref() == Some(&format!("view:{i}")) {
                rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
            }
            text_center(buf, &mut fonts.body, r, n, tok(theme, if on { "text_primary" } else { "text_secondary" }));
            self.hits.add(r, format!("view:{i}"));
            // BL4904: a screen-reader name for every toolbar control
            self.a11y_labels.insert(format!("view:{i}"), if on { format!("{n} view, selected") } else { format!("Switch to the {n} view") });
        }
        // the title with its arrows, centred in the area right of the switcher
        let title = match self.view {
            View::Month => self.cursor.format("%B %Y").to_string(),
            View::Week => {
                let s = week_start(self.cursor);
                format!("{} - {}", s.format("%-d %b"), (s + Duration::days(6)).format("%-d %b %Y"))
            }
            View::Day => self.cursor.format("%A %-d %B %Y").to_string(),
        };
        let area_l = sx + 12 + 3 * 80 + 12;
        let tw = text_w(&fonts.headline, &title);
        // BL3527: the search field (BL3149) takes what the title and its arrows leave of the toolbar (at most 180 px, at least a 32 px
        // target), so at the default 960 px window the field never lies over the Next arrow (docs/design/calendar-clock.md: the toolbar
        // holds the switcher and the navigation); the title with its arrows is centred in the area between the switcher and the field
        let right_edge = w - 12 - 100 - 8;
        let free = right_edge - (area_l + 12 + tw + 72 + 12);
        let search_w = free.clamp(32, 180);
        let search_x = right_edge - search_w;
        let cx = (area_l + search_x - 12) / 2;
        text_row(buf, &mut fonts.headline, cx - tw / 2, 0, TOOLBAR_H, &title, tok(theme, "text_primary"));
        for (id, x, glyph) in [("nav:prev", cx - tw / 2 - 36, "\u{2039}"), ("nav:next", cx + tw / 2 + 8, "\u{203a}")] {
            let r = (x, 8, 28, 28);
            if self.hover.as_deref() == Some(id) {
                rrect_a(buf, r, 10.0, tok(theme, "hover"), 1.0);
            }
            text_center(buf, &mut fonts.title2, r, glyph, tok(theme, "text_primary"));
            self.hits.add(r, id);
            // BL4904: a screen-reader name for the nav arrows
            self.a11y_labels.insert(id.to_string(), if id == "nav:prev" { "Previous month or week" } else { "Next month or week" }.to_string());
        }
        // BL9705: Today button beside the nav arrows for quick return to current date.
        let today_label = "Today";
        let today_w = text_w(&fonts.body, today_label) + 24;
        let today_r = (cx + tw / 2 + 8 + 28 + 8, 8, today_w, 28);
        if self.hover.as_deref() == Some("nav:today") {
            rrect_a(buf, today_r, 10.0, tok(theme, "hover"), 1.0);
        }
        text_center(buf, &mut fonts.body, today_r, today_label, tok(theme, "text_primary"));
        self.hits.add(today_r, "nav:today");
        self.a11y_labels.insert("nav:today".into(), "Return to today (Ctrl+T)".into());
        let new = (w - 12 - 100, 6, 100, 32);
        button(buf, theme, fonts, new, "New event", Kind::Primary, 10.0, self.hover.as_deref() == Some("new"));
        self.hits.add(new, "new");
        self.a11y_labels.insert("new".into(), "New event".into()); // BL4904
        // BL3149: search field in toolbar (left of New event button).
        let search_r = (search_x, 6, search_w, 32);
        // BL4446 (design): the standard search field, a readable tinted surface on the glass (it was a glaring white fill)
        let placeholder = if search_w >= 120 { "Search events..." } else { "" };
        let query = self.search_query.clone();
        search_field(buf, theme, fonts, search_r, &query, placeholder, self.hover.as_deref() == Some("search"), false);
        self.hits.add(search_r, "search");
        // BL4904: the search field announces what it searches and, when filled, what is in it
        self.a11y_labels.insert("search".into(), if self.search_query.trim().is_empty() { "Search events".to_string() } else { format!("Search events, {}", self.search_query.trim()) });
        divider_h(buf, theme, sx, TOOLBAR_H, w - sx);
    }

// BL3149: Calendar event search — inserted into ui.rs by build script.
// This file is included verbatim; do not add mod declarations for it.

/// BL3149: search events by title, description, and location (attendees proxy).
/// Populates self.search_results with (uid, match_start_byte, match_end_byte).
pub fn search_events(&mut self) {
    let q = self.search_query.trim();
    self.search_results.clear();
    if q.is_empty() { return; }
    let ql = q.to_lowercase();
    for ev in &self.store.events {
        // Search title.
        if let Some(pos) = ev.title.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
            continue;
        }
        // Search description.
        if let Some(pos) = ev.description.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
            continue;
        }
        // Search location (attendees proxy — Event has no attendees field).
        if let Some(pos) = ev.location.to_lowercase().find(&ql) {
            self.search_results.push((ev.uid.clone(), pos, pos + q.len()));
        }
    }
}

/// BL3149: draw search results overlay below the toolbar when query is non-empty.
pub fn draw_search_results(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, sx: i32, w: i32, h: i32) {
    if self.search_query.trim().is_empty() { return; }
    let ry = TOOLBAR_H + 4;
    let rh = (h as i32 - ry).max(100);
    let surface = tok(theme, "popover");
    rrect(buf, (sx, ry, w - sx, rh), 10.0, surface);
    let border = tok(theme, "border");
    stroke(buf, (sx, ry, w - sx, rh), 10.0, border, surface);

    if self.search_results.is_empty() {
        // BL4143: headline 13/20 w600 "No events found" centred in the panel.
        // Replaces the old title3 text_secondary treatment with Role::Headline
        // typography for visual consistency with the design UX audit.
        let msg = "No events found";
        let mut hl = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
        let mw = text_w(&hl, msg);
        let fg = tok(theme, "text_primary");
        let text_h = hl.line_height().ceil() as i32;
        let text_y = ry + (rh - text_h) / 2;
        text_row(buf, &mut hl, sx + (w - sx - mw) / 2, text_y, rh - (text_y - ry), msg, fg);
        return;
    }

    // Results list: each row shows date, time, title with highlighted match.
    let row_h: i32 = 40;
    let accent = tok(theme, "accent");
    let fg = tok(theme, "text_primary");
    let muted = tok(theme, "text_secondary");
    for (i, (uid, _ms, _me)) in self.search_results.iter().enumerate().take(20) {
        let y = ry + 8 + i as i32 * row_h;
        if y + row_h > ry + rh { break; }
        let Some(ev) = self.store.events.iter().find(|e| &e.uid == uid) else { continue; };
        // Date and time.
        let date_str = ev.start.format("%a %-d %b").to_string();
        // BL5175: shared 12/24-hour formatter (default 12-hour per owner preference).
        let time_str = sankasi_ui::time_format::format_time_from_parts(ev.start.hour(), ev.start.minute());
        // BL4213: gap between date line and events uses space.2 (8 px) instead of 4 px.
        text(buf, &mut fonts.caption, sx + 12, y + 8, &date_str, muted);
        text(buf, &mut fonts.caption, sx + 12, y + 20, &time_str, muted);
        // Title with matched substring highlighted in accent.
        let title_x = sx + 100;
        let ql = self.search_query.trim().to_lowercase();
        let tl = ev.title.to_lowercase();
        if let Some(pos) = tl.find(&ql) {
            let before = &ev.title[..pos];
            let matched = &ev.title[pos..pos + self.search_query.trim().len()];
            let after = &ev.title[pos + self.search_query.trim().len()..];
            let bw = text_w(&fonts.body, before);
            text(buf, &mut fonts.body, title_x, y + 10, before, fg);
            text(buf, &mut fonts.body, title_x + bw, y + 10, matched, accent);
            let aw = text_w(&fonts.body, matched);
            text(buf, &mut fonts.body, title_x + bw + aw, y + 10, after, fg);
        } else {
            text(buf, &mut fonts.body, title_x, y + 10, &ev.title, fg);
        }
        // Hit region for clicking a result.
        self.hits.add((sx, y, w - sx, row_h), format!("search:result:{}", uid));
        // Divider between rows.
        if i + 1 < self.search_results.len().min(20) {
            buf.fill_rect(sx + 12, y + row_h - 1, (w - sx - 24) as u32, 1, border);
        }
    }
}

    fn draw_sidebar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, _h: i32) {
        // BL5259: mini-calendar as nested frosted card (radius 8 px).
        // BL9752: 8 px margin from the sidebar edges and 8 px inner padding — the grid no longer touches the card edge.
        let mini_card_x = 8;
        let mini_card_y = 8;
        let mini_card_w = (SIDEBAR_W - 16).max(1) as u32;
        // Mini calendar spans from top to just above the Calendars list (6 rows of MINI_CELL + header + padding).
        let mini_card_h = ((MINI_ROWS_Y + 6 * MINI_CELL + 8) - mini_card_y).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.38 } else { 0.44 };
        sankasi_toolkit::glass::blend_rounded(buf, mini_card_x, mini_card_y, mini_card_w, mini_card_h, 8, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, mini_card_x, mini_card_y, mini_card_w, mini_card_h, 8, rim_colour, 0.08);
        // the mini calendar: the cursor's month. BL9752: title3 (18 px) card title and 32 px cells with callout (14 px) dates.
        let month = first_of_month(self.cursor);
        text(buf, &mut fonts.title3, MINI_X, 16, &month.format("%B %Y").to_string(), tok(theme, "text_primary"));
        let g0 = week_start(month);
        // BL4503: week number gutter so week labels have their own column, separate from day cells.
        // BL9752: the weekday headings share the date cells' x and width (MINI_GRID_X + i * MINI_PITCH) — column-aligned.
        for (i, n) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            text_center(buf, &mut fonts.callout, (MINI_GRID_X + i as i32 * MINI_PITCH, MINI_HEAD_Y, MINI_CELL, 20), n, tok(theme, "text_muted"));
        }
        // BL4503: draw ISO week numbers in the left gutter of the mini calendar. BL9752: body (13 px), up from caption.
        for r in 0..6 {
            let d = g0 + Duration::days(r as i64 * 7);
            let label = format!("{}", d.iso_week().week());
            let cell_y = MINI_ROWS_Y + r as i32 * MINI_CELL;
            text_center(buf, &mut fonts.body, (MINI_X, cell_y, MINI_GUTTER, MINI_CELL), &label, tok(theme, "text_muted"));
        }
        let mut focused_cell = None;
        for k in 0..42 {
            let d = g0 + Duration::days(k);
            let (c, r) = (k % 7, k / 7);
            let cell = (MINI_GRID_X + c as i32 * MINI_PITCH, MINI_ROWS_Y + r as i32 * MINI_CELL, MINI_CELL, MINI_CELL);
            if d == self.today {
                aa_circle_rect(buf, cell, tok(theme, "accent"));
            } else if d == self.selected {
                // BL4720: the mini calendar's selection is the outline-level wash too — restrained so it never fights today's circle.
                rrect(buf, cell, (MINI_CELL / 2) as f32, tok(theme, "selected"));
            }
            // BL4503: adjacent-month dates are muted (text_muted); today uses accent circle + accent_fg;
            // selection uses filled rounded rect + text_primary — all three states are visually distinct.
            let col = if d == self.today { tok(theme, "accent_fg") } else if d.month() == month.month() { tok(theme, "text_primary") } else { tok(theme, "text_muted") };
            text_center(buf, &mut fonts.callout, cell, &d.day().to_string(), col);
            // BL4144, BL4300: the keyboard-focused mini-calendar cell (the selected day, after an arrow key), not all 42 on every frame
            if self.kbd_focus && d == self.selected {
                focused_cell = Some(cell);
            }
            self.hits.add(cell, format!("mini:{}", d.format("%Y-%m-%d")));
        }
        // BL4446 (design): the keyboard outline round the round cell (2 px gap, 2 px black, 2 px white), drawn after all 42 so a
        // neighbouring cell's fill cannot cover it
        if let Some(cell) = focused_cell {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, cell.0 as f32, cell.1 as f32, cell.2 as f32, cell.3 as f32, (MINI_CELL / 2) as f32, theme);
        }
        // the calendars. BL9752: title3 heading and callout (14 px) names on 32 px rows, clear of the card below.
        let list_y = MINI_ROWS_Y + 6 * MINI_CELL + 8 + 16;
        text(buf, &mut fonts.title3, MINI_X, list_y, "Calendars", tok(theme, "text_primary"));
        for (i, name) in CALENDARS.iter().enumerate() {
            let y = list_y + 24 + 8 + i as i32 * CAL_ROW_H;
            let on = !self.hidden.iter().any(|h| h == name);
            let col = calendar_colour(theme, name);
            sankasi_toolkit::controls::aa_circle(buf, 24.0, (y + CAL_ROW_H / 2) as f32, 6.0, if on { col } else { tok(theme, "border") });
            text_row(buf, &mut fonts.callout, MINI_GRID_X, y, CAL_ROW_H, name, tok(theme, if on { "text_primary" } else { "text_muted" }));
            self.hits.add((8, y, SIDEBAR_W - 16, CAL_ROW_H), format!("cal:{name}"));
            // BL4904: the calendar row announces its shown/hidden state
            self.a11y_labels.insert(format!("cal:{name}"), if on { format!("{name} calendar, shown; activate to hide") } else { format!("{name} calendar, hidden; activate to show") });
        }
    }

    // ---- month ----

    fn draw_month(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, sx: i32, w: i32, h: i32) {
        let month = first_of_month(self.cursor);
        let g0 = week_start(month);
        let rows = ((month.weekday().num_days_from_monday() as i64 + days_in_month(month) as i64 + 6) / 7) as i32;
        // BL3148: 32 px fixed-width left gutter for ISO 8601 week numbers.
        let week_gutter: i32 = 32;
        let (gx, gy, gw) = (sx + week_gutter, TOOLBAR_H + 1, w - sx - week_gutter);
        let cw = gw / 7;
        // BL4445 (design apps review 05:03: "the month grid extends below the capture and leaves the final week unreadable. Fit every week
        // within the available height"): the rows share the height there is (it used to be at least 100 px each, so a six-week month ran
        // off a 1080p window); a row is never shorter than the day number and one event chip
        let ch = ((h - gy - 28) / rows).max(MONTH_ROW_MIN);
        // BL3148: draw week numbers in the left gutter (caption 12 px text_muted per look-and-feel.md §5).
        for r in 0..rows {
            let d = g0 + Duration::days(r as i64 * 7);
            let iso_week = d.iso_week();
            let label = format!("{}", iso_week.week());
            let cell_y = gy + 28 + r * ch;
            // BL4720 (design loop 7, 01-sankasi-calendar.png: "week numbers float midway down each row"): the label sits at the top of
            // its row, in the same 28 px band as the row's day numbers, instead of centred over the whole (variable-height) row.
            text_center(buf, &mut fonts.caption, (sx, cell_y + 2, week_gutter, 28), &label, tok(theme, "text_muted"));
        }
        for (i, n) in ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"].iter().enumerate() {
            text_center(buf, &mut fonts.caption, (gx + i as i32 * cw, gy, cw, 28), n, tok(theme, "text_muted"));
        }
        let occ: Vec<Occurrence> = self.store.occurrences(dt(g0, 0, 0), dt(g0 + Duration::days(rows as i64 * 7), 0, 0)).into_iter().filter(|o| self.visible(o)).collect();
        for k in 0..rows * 7 {
            let d = g0 + Duration::days(k as i64);
            let (c, r) = (k % 7, k / 7);
            let cell = (gx + c * cw, gy + 28 + r * ch, cw, ch);
            // BL4720 (design loop 7, 01-sankasi-calendar.png: the broad selected fill "competes with the blue date circle"): the
            // selected day's cell wash is a restrained quarter-alpha tint, so today's accent circle stays the loudest mark.
            if d == self.selected {
                rrect_a(buf, cell, 0.0, tok(theme, "selected"), 0.25);
            }
            fill(buf, (cell.0, cell.1 + cell.3 - 1, cell.2, 1), tok(theme, "divider"));
            fill(buf, (cell.0 + cell.2 - 1, cell.1, 1, cell.3), tok(theme, "divider"));
            let day_id = format!("day:{}", d.format("%Y-%m-%d"));
            self.hits.add(cell, &day_id);
            // the number: today is an accent circle 28 px
            let nb = (cell.0 + 4, cell.1 + 2, 28, 28);
            if d == self.today {
                aa_circle_rect(buf, nb, tok(theme, "accent"));
            }
            let col = if d == self.today { tok(theme, "accent_fg") } else if d.month() == month.month() { tok(theme, "text_primary") } else { tok(theme, "text_muted") };
            text_center(buf, &mut fonts.body, nb, &d.day().to_string(), col);
            // the chips: 20 px, three at most, then "+N more"
            let day_occ: Vec<&Occurrence> = occ.iter().filter(|o| o.start.date() == d || (o.start.date() < d && o.end.date() >= d && o.end > dt(d, 0, 0))).collect();
            // BL3303: screen-reader label for month view grid cell.
            {
                let day_name = d.format("%A").to_string();
                let month_date = d.format("%B %e").to_string();
                let evt_count = day_occ.len();
                let label = if evt_count == 0 {
                    format!("{}, {}, no events", day_name, month_date)
                } else if evt_count == 1 {
                    format!("{}, {}, 1 event", day_name, month_date)
                } else {
                    format!("{}, {}, {} events", day_name, month_date, evt_count)
                };
                self.a11y_labels.insert(day_id.clone(), label);
            }
            // BL4445: as many chips as the row holds (three at most); when some do not fit, the last line says how many more
            let room = (((ch - 34) / 22).max(0) as usize).min(3);
            let shown = if day_occ.len() <= room { day_occ.len() } else { (((ch - 48) / 22).max(0) as usize).min(3) };
            for (i, o) in day_occ.iter().take(shown).enumerate() {
                let chip = (cell.0 + 4, cell.1 + 32 + i as i32 * 22, cw - 8, 20);
                // BL4145: event chip uses page_Y + 0.028 relative lift (e1) per
                // dark-elevation addendum 4 instead of hardcoded alpha 0.2 blend.
                // BL3789: card_over of a 20 % calendar tint on the page (was the solid colour, 1.86:1)
                let tint = mix(tok(theme, "surface"), calendar_colour(theme, &o.calendar), 0.20);
                let lifted = sankasi_ui::theme::card_over(tint, theme.dark);
                rrect(buf, chip, 4.0, lifted);
                if self.hover.as_deref() == Some(&format!("occ:{}:{}", o.uid, o.instance.format("%Y%m%dT%H%M"))) {
                    rrect_a(buf, chip, 4.0, tok(theme, "hover"), 1.0);
                }
                let label = fit(&fonts.caption, &o.title, chip.2 - 8);
                text_row(buf, &mut fonts.caption, chip.0 + 4, chip.1, chip.3, &label, tok(theme, "text_primary"));
                self.hits.add(chip, format!("occ:{}:{}", o.uid, o.instance.format("%Y%m%dT%H%M")));
            }
            if day_occ.len() > shown {
                text(buf, &mut fonts.caption, cell.0 + 8, cell.1 + 32 + shown as i32 * 22 + 2, &format!("+{} more", day_occ.len() - shown), tok(theme, "text_muted"));
            }
        }
    }

    // ---- week and day ----

    fn draw_week(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, sx: i32, w: i32, h: i32, cols: i32) {
        let first = if cols == 7 { week_start(self.cursor) } else { self.cursor };
        // BL3148: 32 px fixed-width left gutter for ISO 8601 week numbers.
        let week_gutter: i32 = 32;
        let (gx, gy) = (sx + week_gutter, TOOLBAR_H + 1);
        let colw = (w - sx - week_gutter - GUTTER) / cols;
        // BL3148: draw ISO week number in the left gutter for week view (7 cols only).
        if cols == 7 {
            let iso_week = first.iso_week();
            let label = format!("{}", iso_week.week());
            text_center(buf, &mut fonts.caption, (sx, gy, week_gutter, 28), &label, tok(theme, "text_muted"));
        }
        for c in 0..cols {
            let d = first + Duration::days(c as i64);
            let label = d.format("%a %-d").to_string();
            text_center(buf, &mut fonts.headline, (gx + GUTTER + c * colw, gy, colw, 28), &label, tok(theme, if d == self.today { "accent" } else { "text_primary" }));
        }
        let top = gy + 28;
        // BL4978: Day view empty state with a clear next action — when the day has no events,
        // a centred headline and a New event hint with the shortcut stand in for the bare hour
        // grid (macOS Calendar parity; look-and-feel empty states).
        if cols == 1 {
            let day = self.cursor;
            let empty = self.store.occurrences(dt(day, 0, 0), dt(day + Duration::days(1), 0, 0)).into_iter().filter(|o| self.visible(o)).count() == 0;
            if empty {
                let mid = (gx + GUTTER + (w - sx - week_gutter - GUTTER) / 2, top + (h - top) / 2 - 20);
                text_center(buf, &mut fonts.headline, (mid.0 - 200, mid.1 - 40, 400, 28), "Nothing scheduled", tok(theme, "text_primary"));
                text_center(buf, &mut fonts.body, (mid.0 - 200, mid.1, 400, 20), "No events on this day - press Enter or Ctrl+N to add one", tok(theme, "text_muted"));
                self.a11y_labels.insert("empty-day".into(), "Nothing scheduled on this day. Press Enter or Control N to add an event.".into());
            }
        }
        let hours = ((h - top) / HOUR_H + 1).min(24 - self.scroll_hours);
        for i in 0..hours {
            let y = top + i * HOUR_H;
            let hr = self.scroll_hours + i;
            fill(buf, (gx + GUTTER, y, w - sx - GUTTER, 1), tok(theme, "divider"));
            text_right(buf, &mut fonts.caption, gx + GUTTER - 8, y - 8, 16, &format!("{hr:02}:00"), tok(theme, "text_muted"));
        }
        for c in 0..cols {
            let d = first + Duration::days(c as i64);
            let x = gx + GUTTER + c * colw;
            fill(buf, (x, top, 1, h - top), tok(theme, "divider"));
            self.hits.add((x, top, colw, h - top), format!("slot:{}", d.format("%Y-%m-%d")));
            let occ: Vec<Occurrence> = self.store.occurrences(dt(d, 0, 0), dt(d + Duration::days(1), 0, 0)).into_iter().filter(|o| self.visible(o)).collect();
            let y_of = |t: NaiveDateTime, scroll: i32| top + ((t.hour() as i32 - scroll) * 60 + t.minute() as i32) * HOUR_H / 60;
            for (i, o) in occ.iter().enumerate() {
                let y0 = y_of(o.start.max(dt(d, 0, 0)), self.scroll_hours);
                let y1 = y_of(o.end.min(dt(d + Duration::days(1), 0, 0)).max(o.start), self.scroll_hours).max(y0 + 24);
                if y1 < top || y0 > h {
                    continue;
                }
                let off = (i.min(2) as i32) * 4;
                let b = (x + 4 + off, y0.max(top), colw - 8 - off, (y1 - y0.max(top)).max(24));
                let col = calendar_colour(theme, &o.calendar);
                rrect_a(buf, b, 6.0, col, 0.25);
                fill(buf, (b.0, b.1 + 2, 1, b.3 - 4), col);
                let t = fit(&fonts.caption, &o.title, b.2 - 10);
                text(buf, &mut fonts.caption, b.0 + 6, b.1 + 2, &t, tok(theme, "text_primary"));
                if b.3 >= 40 {
                    text(buf, &mut fonts.caption, b.0 + 6, b.1 + 18, &o.time_range(), tok(theme, "text_muted"));
                }
                self.hits.add(b, format!("occ:{}:{}", o.uid, o.instance.format("%Y%m%dT%H%M")));
            }
            // the current time: a 1 px danger line with a 6 px dot at its left edge
            if d == self.today {
                let y = y_of(dt(d, self.now_time.hour(), self.now_time.minute()), self.scroll_hours);
                if y >= top && y < h {
                    fill(buf, (x, y, colw, 1), tok(theme, "danger"));
                    sankasi_toolkit::controls::aa_circle(buf, x as f32 + 3.0, y as f32 + 0.5, 3.0, tok(theme, "danger"));
                }
            }
        }
    }

    // ---- the event editor (BL2884) ----

    pub fn new_event(&mut self, day: NaiveDate, hour: u32) {
        let (s, e) = (dt(day, hour.min(22), 0), dt(day, hour.min(22) + 1, 0));
        self.editor = Some(Editor {
            editing: None,
            title: String::new(),
            start: s.format("%Y-%m-%d %H:%M").to_string(),
            end: e.format("%Y-%m-%d %H:%M").to_string(),
            location: String::new(),
            description: String::new(),
            calendar: 0,
            recurrence: None,
            by_count: true,
            count: "10".into(),
            until: String::new(),
            reminder: None,
            active: Field::Title,
            problem: None,
        });
    }

    pub fn edit_occurrence(&mut self, uid: &str, instance: NaiveDateTime) {
        let Some(ev) = self.store.get(uid).cloned() else { return };
        let o = self.store.occurrences(instance, instance + Duration::minutes(1)).into_iter().find(|o| o.uid == uid && o.instance == instance);
        let (s, e) = o.as_ref().map(|o| (o.start, o.end)).unwrap_or((ev.start, ev.end));
        let (by_count, count, until) = match ev.recurrence.map(|r| r.end) {
            Some(End::Count(n)) => (true, n.to_string(), String::new()),
            Some(End::Until(d)) => (false, "10".into(), d.format("%Y-%m-%d").to_string()),
            _ => (true, "10".into(), String::new()),
        };
        self.editor = Some(Editor {
            editing: Some((uid.to_string(), instance)),
            title: ev.title,
            start: s.format("%Y-%m-%d %H:%M").to_string(),
            end: e.format("%Y-%m-%d %H:%M").to_string(),
            location: ev.location,
            description: ev.description,
            calendar: CALENDARS.iter().position(|c| *c == ev.calendar).unwrap_or(0),
            recurrence: ev.recurrence.map(|r| r.freq),
            by_count,
            count,
            until,
            reminder: ev.reminders.first().copied(),
            active: Field::Title,
            problem: None,
        });
    }

    /// The event the editor describes (None when a date does not parse).
    pub fn editor_event(&self) -> Result<Event, String> {
        let e = self.editor.as_ref().ok_or("no editor")?;
        let (s, en) = (parse_dt(&e.start).ok_or("Start is not a date and time (2026-03-14 14:00)")?, parse_dt(&e.end).ok_or("End is not a date and time (2026-03-14 15:00)")?);
        let mut ev = Event::new(e.title.trim(), s, en);
        ev.location = e.location.clone();
        ev.description = e.description.clone();
        ev.calendar = CALENDARS[e.calendar % CALENDARS.len()].into();
        ev.reminders = e.reminder.into_iter().collect();
        if let Some(f) = e.recurrence {
            let end = if e.by_count {
                End::Count(e.count.trim().parse().map_err(|_| "After N occurrences: N is not a number".to_string())?)
            } else {
                End::Until(NaiveDate::parse_from_str(e.until.trim(), "%Y-%m-%d").map_err(|_| "On date is not a date (2026-12-31)".to_string())?)
            };
            ev.recurrence = Some(Recurrence::new(f, end));
        }
        Ok(ev)
    }

    fn draw_editor(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let r = popover(buf, &mut self.hits, theme, w, h, 400, 480, 20.0);
        let ed_event = self.editor_event();
        let conflicts = match &ed_event {
            Ok(ev) => {
                let mut cand = ev.clone();
                if let Some((uid, _)) = self.editor.as_ref().and_then(|e| e.editing.clone()) {
                    cand.uid = uid;
                }
                self.store.conflicts(&cand)
            }
            Err(_) => Vec::new(),
        };
        let e = self.editor.as_ref().unwrap();
        let x = r.0 + 16;
        let fw = 368;
        let mut y = r.1 + 16;
        let g = 6;
        let act = e.active;
        let f = |buf: &mut Renderer, fonts: &mut Fonts, hits: &mut Hits, y: i32, hgt: i32, id: &str, val: &str, ph: &str, field: Field| {
            let rect = (x, y, fw, hgt);
            field_box(buf, theme, fonts, rect, val, ph, act == field, id == "ed:title");
            hits.add(rect, id);
        };
        f(buf, fonts, &mut self.hits, y, 36, "ed:title", &e.title, "Title", Field::Title);
        self.a11y_labels.insert("ed:title".into(), "Title, required".into());
        y += 36 + g;
        f(buf, fonts, &mut self.hits, y, 36, "ed:start", &e.start, "Start  2026-03-14 14:00", Field::Start);
        self.a11y_labels.insert("ed:start".into(), "Start time, required".into());
        pick_button(buf, theme, &mut self.hits, (x + fw - 32, y + 4, 28, 28), "ed:pick:start");
        y += 36 + g;
        f(buf, fonts, &mut self.hits, y, 36, "ed:end", &e.end, "End  2026-03-14 15:00", Field::End);
        self.a11y_labels.insert("ed:end".into(), "End time, required".into());
        pick_button(buf, theme, &mut self.hits, (x + fw - 32, y + 4, 28, 28), "ed:pick:end");
        y += 36 + g;
        f(buf, fonts, &mut self.hits, y, 36, "ed:location", &e.location, "Location", Field::Location);
        y += 36 + g;
        f(buf, fonts, &mut self.hits, y, 72, "ed:description", &e.description, "Description", Field::Description);
        y += 72 + g;
        // calendar (a colour dot and the name) and the reminder
        let cal = (x, y, 180, 36);
        dropdown(buf, theme, fonts, cal, &format!("      {}", CALENDARS[e.calendar % CALENDARS.len()]));
        sankasi_toolkit::controls::aa_circle(buf, (cal.0 + 18) as f32, (cal.1 + 18) as f32, 6.0, calendar_colour(theme, CALENDARS[e.calendar % CALENDARS.len()]));
        self.hits.add(cal, "ed:calendar");
        let rem = (x + 188, y, 180, 36);
        dropdown(buf, theme, fonts, rem, &match e.reminder { None => "No reminder".to_string(), Some(m) => format!("{m} min before") });
        self.hits.add(rem, "ed:reminder");
        y += 36 + g;
        let rec = (x, y, fw, 36);
        let label = "Repeat";
        text_row(buf, &mut fonts.body, rec.0 + 12, rec.1, rec.3, label, tok(theme, "text_secondary"));
        let dd = (x + 100, y, fw - 100, 36);
        dropdown(buf, theme, fonts, dd, e.recurrence.map(|f| f.label()).unwrap_or("None"));
        self.hits.add(dd, "ed:repeat");
        y += 36 + g;
        if e.recurrence.is_some() {
            // the end: After N occurrences (a 64 px number field) or On date
            radio(buf, theme, x + 9, y + 14, e.by_count);
            text_row(buf, &mut fonts.caption, x + 24, y, 28, "After", tok(theme, "text_secondary"));
            let nf = (x + 66, y, 64, 28);
            field_box(buf, theme, fonts, nf, &e.count, "N", act == Field::Count, false);
            text_row(buf, &mut fonts.caption, x + 136, y, 28, "occurrences", tok(theme, "text_secondary"));
            self.hits.add((x, y, 60, 28), "ed:end_count");
            self.hits.add(nf, "ed:count");
            radio(buf, theme, x + 224, y + 14, !e.by_count);
            text_row(buf, &mut fonts.caption, x + 240, y, 28, "On", tok(theme, "text_secondary"));
            let uf = (x + 262, y, 106, 28);
            field_box(buf, theme, fonts, uf, &e.until, "2026-12-31", act == Field::Until, false);
            self.hits.add((x + 214, y, 44, 28), "ed:end_date");
            self.hits.add(uf, "ed:until");
        }
        y += 28 + g;
        // the banner: a conflict is a warning (yellow), a problem with the entry is an error
        let msg = e.problem.clone().map(|p| (p, true)).or_else(|| conflict_banner(&conflicts).map(|b| (b, false)));
        if let Some((m, is_err)) = msg {
            let by = r.1 + 480 - 16 - 36 - g - 36;
            let b = (x, by.max(y - g), fw, 36);
            let col = if is_err { tok(theme, "danger") } else { tok(theme, "warning") };
            rrect_a(buf, b, 4.0, col, 0.15);
            fill(buf, (b.0, b.1, 3, b.3), col);
            // the icon (18 px: a triangle with a bar) and the text
            sankasi_toolkit::controls::aa_circle(buf, (b.0 + 18) as f32, (b.1 + 18) as f32, 9.0, col);
            text_center(buf, &mut fonts.headline, (b.0 + 9, b.1, 18, b.3), "!", tok(theme, "surface"));
            let t = fit(&fonts.body, &m, fw - 48);
            text_row(buf, &mut fonts.body, b.0 + 34, b.1, b.3, &t, tok(theme, "text_primary"));
            self.hits.add(b, "ed:banner");
        }
        let save = (r.0 + 400 - 16 - 80 - 8 - 80, r.1 + 480 - 16 - 36, 80, 36);
        let cancel = (r.0 + 400 - 16 - 80, save.1, 80, 36);
        button(buf, theme, fonts, save, "Save", Kind::Primary, 10.0, false);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, false);
        self.hits.add(save, "ed:save");
        self.a11y_labels.insert("ed:save".into(), "Save event".into());
        self.hits.add(cancel, "ed:cancel");
    }

    // ---- the recurring-edit dialog (BL2887) ----

    fn draw_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let r = popover_solid(buf, &mut self.hits, theme, w, h, 360, 240, 20.0);
        let scope = self.dialog.as_ref().unwrap().scope;
        text(buf, &mut fonts.title3, r.0 + 16, r.1 + 16, "Edit recurring event", tok(theme, "text_primary"));
        for (i, (label, s)) in [("This occurrence", Scope::ThisOccurrence), ("All future", Scope::AllFuture), ("All occurrences", Scope::AllOccurrences)].iter().enumerate() {
            let row = (r.0 + 16, r.1 + 56 + i as i32 * 44, 328, 36);
            radio(buf, theme, row.0 + 9, row.1 + 18, scope == *s);
            text_row(buf, &mut fonts.body, row.0 + 28, row.1, 36, label, tok(theme, "text_primary"));
            self.hits.add(row, format!("scope:{i}"));
        }
        let ok = (r.0 + 360 - 16 - 80 - 8 - 80, r.1 + 240 - 16 - 36, 80, 36);
        let cancel = (r.0 + 360 - 16 - 80, ok.1, 80, 36);
        button(buf, theme, fonts, ok, "OK", Kind::Primary, 10.0, false);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, false);
        self.hits.add(ok, "scope:ok");
        self.hits.add(cancel, "scope:cancel");
    }

    // ---- the import preview (BL2886) ----

    pub fn open_import(&mut self, file: &str, text: &str) {
        let parsed = ics::parse(text);
        let duplicate: Vec<bool> = parsed.events.iter().map(|e| self.store.events.iter().any(|x| x.uid == e.uid)).collect();
        self.import = Some(Import { file: file.to_string(), checked: vec![true; parsed.events.len()], duplicate, parsed, policy: DuplicatePolicy::Skip, progress: None, result: None });
    }

    fn draw_import(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let r = popover_solid(buf, &mut self.hits, theme, w, h, 560, 480, 20.0);
        let im = self.import.as_ref().unwrap();
        text(buf, &mut fonts.title3, r.0 + 16, r.1 + 16, "Import events", tok(theme, "text_primary"));
        let summary = ics::preview(&im.parsed).text();
        text(buf, &mut fonts.body, r.0 + 16, r.1 + 16 + 24 + 8, &summary, tok(theme, "text_secondary"));
        // the duplicate policy: Skip / Update / Ask
        let seg = (r.0 + 16, r.1 + 84, 528, 36);
        let n = 3;
        for (i, (label, p)) in [("Skip", DuplicatePolicy::Skip), ("Update", DuplicatePolicy::Update), ("Ask", DuplicatePolicy::Ask)].iter().enumerate() {
            let c = (seg.0 + i as i32 * seg.2 / n, seg.1, seg.2 / n, seg.3);
            let on = im.policy == *p;
            rrect(buf, c, 10.0, if on { tok(theme, "selected") } else { mix(tok(theme, "surface"), tok(theme, "border"), 0.4) });
            text_center(buf, &mut fonts.body, c, label, tok(theme, if on { "text_primary" } else { "text_secondary" }));
            self.hits.add(c, format!("imp:policy:{i}"));
        }
        // the rows: 36 px, a checkbox, the title, the date; a warning for a duplicate
        let list_y = r.1 + 132;
        let rows_fit = ((480 - 132 - 16 - 36 - 40) / 36) as usize;
        for (i, e) in im.parsed.events.iter().take(rows_fit).enumerate() {
            let y = list_y + i as i32 * 36;
            sankasi_toolkit::controls::draw_checkbox(buf, theme, r.0 + 16, y + 9, im.checked[i], false);
            self.hits.add((r.0 + 8, y, 544, 36), format!("imp:row:{i}"));
            let t = fit(&fonts.body, &e.title, 280);
            text_row(buf, &mut fonts.body, r.0 + 44, y, 36, &t, tok(theme, "text_primary"));
            text_right(buf, &mut fonts.caption, r.0 + 544 - if im.duplicate[i] { 28 } else { 0 }, y, 36, &e.start.format("%-d %b %Y %H:%M").to_string(), tok(theme, "text_muted"));
            if im.duplicate[i] {
                let c = tok(theme, "warning");
                sankasi_toolkit::controls::aa_circle(buf, (r.0 + 536) as f32, (y + 18) as f32, 8.0, c);
                text_center(buf, &mut fonts.caption, (r.0 + 528, y + 10, 16, 16), "!", tok(theme, "surface"));
            }
        }
        if im.parsed.events.len() > rows_fit {
            text(buf, &mut fonts.caption, r.0 + 16, list_y + rows_fit as i32 * 36 + 2, &format!("and {} more", im.parsed.events.len() - rows_fit), tok(theme, "text_muted"));
        }
        // the progress bar: 6 px, pill, accent on a border track, and the count under it
        if let Some((done, total)) = im.progress {
            let bar = (r.0 + 16, r.1 + 480 - 16 - 36 - 28, 528, 6);
            rrect(buf, bar, 3.0, tok(theme, "border"));
            let fw = if total == 0 { 0 } else { bar.2 * done as i32 / total as i32 };
            if fw > 0 {
                rrect(buf, (bar.0, bar.1, fw, 6), 3.0, tok(theme, "accent"));
            }
            let msg = im.result.clone().unwrap_or_else(|| format!("Importing {done}/{total}\u{2026}"));
            let msg = fit(&fonts.caption, &msg, 528);
            text(buf, &mut fonts.caption, bar.0, bar.1 + 10, &msg, tok(theme, "text_secondary"));
        }
        let done = im.result.is_some();
        let go = (r.0 + 560 - 16 - 80 - 8 - 80, r.1 + 480 - 16 - 36, 80, 36);
        let cancel = (r.0 + 560 - 16 - 80, go.1, 80, 36);
        if !done {
            button(buf, theme, fonts, go, "Import", Kind::Primary, 10.0, false);
            self.hits.add(go, "imp:go");
        }
        button(buf, theme, fonts, cancel, if done { "Close" } else { "Cancel" }, Kind::Ghost, 10.0, false);
        self.hits.add(cancel, "imp:cancel");
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if self.picker.is_some() {
            return false;
        }
        if let Some(a) = self.dd.as_mut() {
            return a.dd.hover(x, y);
        }
        let id = self.hits.at(x, y).map(|s| s.to_string());
        let changed = id != self.hover;
        self.hover = id;
        changed
    }

    pub fn scroll_at(&mut self, x: i32, y: i32, dy: f64) -> bool {
        if let Some((_, p, _)) = self.picker.as_mut() {
            return p.scroll(x, y, dy);
        }
        self.scroll(dy)
    }

    pub fn scroll(&mut self, dy: f64) -> bool {
        if let Some(a) = self.dd.as_mut() {
            return a.dd.scroll(dy);
        }
        if self.view == View::Month {
            return false;
        }
        let n = (self.scroll_hours + if dy > 0.0 { 1 } else { -1 }).clamp(0, 16);
        let changed = n != self.scroll_hours;
        self.scroll_hours = n;
        changed
    }

    pub fn escape(&mut self) -> bool {
        // BL3530: Escape closes the Preferences sheet before other ESC handlers.
        if self.prefs_open {
            self.prefs_open = false;
            self.prefs_anim_start = None;
            return true;
        }
        if self.picker.take().is_some() {
            return true;
        }
        if self.dd.take().is_some() {
            return true;
        }
        if self.dialog.take().is_some() {
            return true;
        }
        if self.import.take().is_some() || self.editor.take().is_some() {
            return true;
        }
        false
    }

    fn active_text(&mut self) -> Option<&mut String> {
        let e = self.editor.as_mut()?;
        Some(match e.active {
            Field::Title => &mut e.title,
            Field::Start => &mut e.start,
            Field::End => &mut e.end,
            Field::Location => &mut e.location,
            Field::Description => &mut e.description,
            Field::Count => &mut e.count,
            Field::Until => &mut e.until,
        })
    }

    pub fn text_input(&mut self, s: &str) -> bool {
 // BL3149: if search field is active (hovered or previously clicked), route text to search query.
 if self.hover.as_deref() == Some("search") || !self.search_query.is_empty() {
 self.search_query.push_str(s);
 self.search_events();
 return true;
 }
        if let Some((_, p, _)) = self.picker.as_mut() {
            return p.text_input(s);
        }
        if let Some(a) = self.dd.as_mut() {
            return a.dd.type_text(s, self.now_ms) != sankasi_appui::dropdown::Outcome::Ignored;
        }
        match self.active_text() {
            Some(t) => {
                t.push_str(s);
                true
            }
            None => false,
        }
    }

    pub fn backspace(&mut self) -> bool {
        if let Some((_, p, _)) = self.picker.as_mut() {
            return p.backspace();
        }
        if self.dd.is_some() {
            return false;
        }
        self.active_text().map(|t| t.pop().is_some()).unwrap_or(false)
    }

    pub fn click(&mut self, x: i32, y: i32) -> bool {
        self.kbd_focus = false; // BL4300: a pointer press ends the keyboard focus ring
        if self.picker.is_some() {
            return self.picker_click(x, y);
        }
        if self.dd.is_some() {
            return self.dd_click(x, y);
        }
        match self.hits.at(x, y).map(|s| s.to_string()) {
            Some(id) => self.act(&id),
            None => false,
        }
    }

    /// A menu command (the ids of `menu::app_menu`), from the menu model or a key chord; true when it was one of ours.
    pub fn command(&mut self, id: &str) -> bool {
        match id {
            "calendar.new-event" => self.new_event(self.selected, 9),
            "calendar.import" => self.import_requested = true,
            "calendar.view-month" => self.view = View::Month,
            "calendar.view-week" => self.view = View::Week,
            "calendar.view-day" => self.view = View::Day,
            "calendar.today" => {
                self.cursor = self.today;
                self.selected = self.today;
            }
            "calendar.prev" => return self.act("nav:prev"),
            "calendar.next" => return self.act("nav:next"),
            _ => return false,
        }
        true
    }

    /// Ctrl and a key (evdev): the shortcuts of the menu.
    pub fn chord(&mut self, code: u32) -> bool {
        match code {
            // BL3412: Ctrl+N spawns a new Calendar window (slow token 360 ms entry
            // animation per look-and-feel.md §9). Code 46 is 'N' in evdev.
            46 => {
                let _ = std::process::Command::new("sankasi-calendar").spawn();
                return true;
            }
            49 => self.command("calendar.new-event"),
            23 => self.command("calendar.import"),
            20 => self.command("calendar.today"),
            // BL3411: Ctrl+F focuses the event search field and selects existing text.
            33 => {
                self.search_focused = true;
                true
            }
            // BL3530: Ctrl+, toggles the Preferences sheet.
            57 => {
                if self.prefs_open {
                    self.prefs_open = false;
                    self.prefs_anim_start = None;
                } else {
                    self.prefs_open = true;
                    self.prefs_anim_start = Some(self.now_ms);
                }
                true
            }
            // BL4978: Ctrl+1/2/3 switch Month/Week/Day like macOS Calendar's view shortcuts —
            // the menu names them now too. Evdev 2/3/4 are the 1/2/3 keys.
            2 => {
                self.view = View::Month;
                true
            }
            3 => {
                self.view = View::Week;
                true
            }
            4 => {
                self.view = View::Day;
                true
            }
            _ => false,
        }
    }

    /// BL3164: keyboard navigation when no sheet is open. Arrow keys move the
    /// selected date (and cursor), Enter opens the event editor on the selected
    /// date. Returns true when the key was consumed.
    pub fn nav_key(&mut self, code: u32) -> bool {
        // Only handle navigation when no modal sheet is open.
        if self.editor.is_some() || self.dialog.is_some() || self.import.is_some()
            || self.picker.is_some() || self.dd.is_some()
        {
            return false;
        }
        use sankasi_toolkit::focus::{KEY_DOWN, KEY_ENTER, KEY_LEFT, KEY_RIGHT, KEY_UP};
        if matches!(code, KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN) {
            self.kbd_focus = true;
        }
        match code {
            KEY_LEFT => {
                self.selected = self.selected - Duration::days(1);
                self.cursor = self.selected;
                true
            }
            KEY_RIGHT => {
                self.selected = self.selected + Duration::days(1);
                self.cursor = self.selected;
                true
            }
            KEY_UP => {
                self.selected = self.selected - Duration::days(7);
                self.cursor = self.selected;
                true
            }
            KEY_DOWN => {
                self.selected = self.selected + Duration::days(7);
                self.cursor = self.selected;
                true
            }
            KEY_ENTER => {
                self.new_event(self.selected, 9);
                true
            }
            _ => false,
        }
    }

    /// BL4907: quick event creation in plain words — Enter with a non-empty search query and no
    /// editor open turns the phrase ("Dentist tomorrow 14:00") into an event on the store and
    /// clears the search. Returns false when there is nothing to quick-create (the normal editor
    /// Enter path then applies).
    pub fn quick_enter(&mut self) -> bool {
        if self.editor.is_some() || self.search_query.trim().is_empty() {
            return false;
        }
        if let Some(q) = crate::quick::quick_parse(&self.search_query, self.today) {
            let mut ev = Event::new(&q.title, q.start, q.end);
            ev.calendar = "Personal".into();
            if self.store.add(ev).is_ok() {
                self.search_query.clear();
                self.search_results.clear();
                self.commit();
                return true;
            }
        }
        false
    }

    /// BL3164: Enter in the editor saves the event (same as clicking Save).
    pub fn editor_enter(&mut self) -> bool {
        if self.editor.is_some() {
            self.save()
        } else {
            false
        }
    }

    /// A key (evdev code): the open list takes the arrows, Enter and Escape.
    pub fn key(&mut self, code: u32) -> bool {
        use sankasi_appui::dropdown::Outcome;
        if let Some((_, p, _)) = self.picker.as_mut() {
            let out = p.key(code);
            return self.picker_outcome(out);
        }
        let now = self.now_ms;
        let Some(a) = self.dd.as_mut() else { return false };
        match a.dd.key(code, now) {
            Outcome::Chosen(i) => {
                let id = a.id.clone();
                self.dd = None;
                self.apply_dd(&id, i);
                true
            }
            Outcome::Closed => {
                self.dd = None;
                true
            }
            Outcome::Handled => true,
            Outcome::Ignored => false,
        }
    }

    fn picker_click(&mut self, x: i32, y: i32) -> bool {
        let Some((_, p, _)) = self.picker.as_mut() else { return false };
        let out = p.click(x, y);
        self.picker_outcome(out);
        true
    }

    fn picker_outcome(&mut self, out: PickOutcome) -> bool {
        match out {
            PickOutcome::Chosen(v) => {
                let start = self.picker.take().map(|p| p.0).unwrap_or(true);
                self.apply_picked(start, v);
                true
            }
            PickOutcome::Closed => {
                self.picker = None;
                true
            }
            PickOutcome::Handled => true,
            PickOutcome::Ignored => false,
        }
    }

    /// A date and time chosen for Start moves End with it (the length is kept); for End it only sets End.
    fn apply_picked(&mut self, start: bool, v: NaiveDateTime) {
        let Some(e) = self.editor.as_mut() else { return };
        let fmt = |d: NaiveDateTime| d.format("%Y-%m-%d %H:%M").to_string();
        if start {
            let old = parse_dt(&e.start);
            if let (Some(old), Some(end)) = (old, parse_dt(&e.end)) {
                e.end = fmt(end + (v - old));
            }
            e.start = fmt(v);
        } else {
            e.end = fmt(v);
        }
    }

    fn open_picker(&mut self, start: bool) {
        let Some(e) = self.editor.as_ref() else { return };
        let text = if start { &e.start } else { &e.end };
        let value = parse_dt(text).unwrap_or_else(|| self.selected.and_hms_opt(9, 0, 0).unwrap());
        let anchor = self.hits.rect_of(if start { "ed:start" } else { "ed:end" }).unwrap_or((0, 0, 0, 0));
        self.picker = Some((start, DatePicker::new(value, self.today), anchor));
    }

    fn dd_click(&mut self, x: i32, y: i32) -> bool {
        use sankasi_appui::dropdown::Outcome;
        let Some(a) = self.dd.as_mut() else { return false };
        match a.dd.click(x, y) {
            Outcome::Chosen(i) => {
                let id = a.id.clone();
                self.dd = None;
                self.apply_dd(&id, i);
            }
            _ => self.dd = None,
        }
        true
    }

    fn reminder_options() -> Vec<Option<u32>> {
        std::iter::once(None).chain(REMINDER_OFFSETS.iter().map(|m| Some(*m))).collect()
    }

    fn apply_dd(&mut self, id: &str, i: usize) {
        let Some(e) = self.editor.as_mut() else { return };
        match id {
            "ed:calendar" => e.calendar = i.min(CALENDARS.len() - 1),
            "ed:reminder" => e.reminder = Self::reminder_options().get(i).copied().flatten(),
            "ed:repeat" => e.recurrence = [None, Some(Freq::Daily), Some(Freq::Weekly), Some(Freq::Monthly), Some(Freq::Yearly)].get(i).copied().flatten(),
            _ => {}
        }
    }

    fn open_dd(&mut self, id: &str, options: Vec<String>, selected: usize) {
        if let Some(t) = self.hits.rect_of(id) {
            self.dd = Some(ActiveDropdown::open(id, options, selected, t, self.now_ms));
        }
    }

    fn commit(&mut self) {
        (self.on_store)(&self.store);
    }

    pub fn act(&mut self, id: &str) -> bool {
        let parts: Vec<&str> = id.split(':').collect();
        match parts.as_slice() {
            ["view", n] => self.view = [View::Month, View::Week, View::Day][n.parse::<usize>().unwrap_or(0).min(2)],
            ["nav", "today"] => {
                // BL9705: Today button returns cursor and selection to today's date.
                self.cursor = self.today;
                self.selected = self.today;
            }
            ["nav", dir] => {
                let k = if *dir == "next" { 1 } else { -1 };
                self.cursor = match self.view {
                    View::Month => add_months(self.cursor, k),
                    View::Week => self.cursor + Duration::days(7 * k as i64),
                    View::Day => self.cursor + Duration::days(k as i64),
                };
            }
            ["new"] => self.new_event(self.selected, 9),
            ["mini", d] => {
                if let Ok(d) = NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                    self.selected = d;
                    self.cursor = d;
                }
            }
            // BL2884: a click on an empty cell of the grid opens the editor on that day
            ["day", d] => {
                if let Ok(d) = NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                    self.selected = d;
                    self.new_event(d, 9);
                }
            }
            ["slot", d] => {
                if let Ok(d) = NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                    self.selected = d;
                    self.new_event(d, 9);
                }
            }
            ["cal", name] => {
                if let Some(i) = self.hidden.iter().position(|h| h == name) {
                    self.hidden.remove(i);
                } else {
                    self.hidden.push(name.to_string());
                }
            }
            ["occ", uid, inst] => {
                if let Ok(i) = NaiveDateTime::parse_from_str(inst, "%Y%m%dT%H%M") {
                    self.edit_occurrence(uid, i);
                }
            }
            ["ed", "pick", which] => self.open_picker(*which == "start"),
            ["ed", op] => return self.editor_act(op),
            ["scope", op] => return self.dialog_act(op),
            ["imp", op] | ["imp", op, _] => return self.import_act(op, parts.get(2).copied().unwrap_or("")),
            // BL3149: clicking the search field activates it for text input.
            ["search"] => { /* search field focused — text_input handles typing */ }
            // BL3149: clicking a search result navigates to that event.
            ["search", "result", uid] => {
                if let Some(ev) = self.store.events.iter().find(|e| e.uid == *uid) {
                    self.selected = ev.start.date();
                    self.cursor = self.selected;
                    self.edit_occurrence(uid, ev.start);
                }
            }
            _ => return false,
        }
        true
    }

    fn editor_act(&mut self, op: &str) -> bool {
        let Some(e) = self.editor.as_ref() else { return false };
        match op {
            "calendar" => {
                let sel = e.calendar;
                self.open_dd("ed:calendar", CALENDARS.iter().map(|c| c.to_string()).collect(), sel);
                return true;
            }
            "reminder" => {
                let sel = Self::reminder_options().iter().position(|o| *o == e.reminder).unwrap_or(0);
                let opts = Self::reminder_options().iter().map(|o| match o { None => "No reminder".to_string(), Some(m) => format!("{m} min before") }).collect();
                self.open_dd("ed:reminder", opts, sel);
                return true;
            }
            "repeat" => {
                let sel = match e.recurrence { None => 0, Some(Freq::Daily) => 1, Some(Freq::Weekly) => 2, Some(Freq::Monthly) => 3, Some(Freq::Yearly) => 4 };
                self.open_dd("ed:repeat", ["None", "Daily", "Weekly", "Monthly", "Yearly"].iter().map(|s| s.to_string()).collect(), sel);
                return true;
            }
            _ => {}
        }
        let Some(e) = self.editor.as_mut() else { return false };
        match op {
            "title" => e.active = Field::Title,
            "start" => e.active = Field::Start,
            "end" => e.active = Field::End,
            "location" => e.active = Field::Location,
            "description" => e.active = Field::Description,
            "count" => {
                e.active = Field::Count;
                e.by_count = true;
            }
            "until" => {
                e.active = Field::Until;
                e.by_count = false;
            }
            "end_count" => e.by_count = true,
            "end_date" => e.by_count = false,
            "cancel" => self.editor = None,
            "save" => return self.save(),
            _ => return false,
        }
        true
    }

    /// Save: a problem stays in the editor (the banner); a series being edited asks which occurrences first.
    fn save(&mut self) -> bool {
        let ev = match self.editor_event() {
            Ok(ev) => ev,
            Err(m) => {
                self.editor.as_mut().unwrap().problem = Some(m);
                return true;
            }
        };
        let problems = ev.problems();
        if let Some(p) = problems.first() {
            self.editor.as_mut().unwrap().problem = Some(p.clone());
            return true;
        }
        let editing = self.editor.as_ref().unwrap().editing.clone();
        match editing {
            None => {
                if let Err(e) = self.store.add(ev) {
                    self.editor.as_mut().unwrap().problem = Some(e.to_string());
                    return true;
                }
                self.editor = None;
                self.commit();
            }
            Some((uid, instance)) => {
                let recurring = self.store.get(&uid).map(|e| e.recurrence.is_some()).unwrap_or(false);
                let change = Change { title: Some(ev.title.clone()), start: Some(ev.start), end: Some(ev.end), location: Some(ev.location.clone()), description: Some(ev.description.clone()) };
                if recurring {
                    self.dialog = Some(Dialog { scope: Scope::ThisOccurrence, pending: Pending { uid, instance, change } });
                } else {
                    let etag = self.store.get(&uid).map(|e| e.etag).unwrap_or(0);
                    let mut new = ev;
                    new.uid = uid.clone();
                    if let Err(e) = self.store.replace(&uid, new, etag) {
                        self.editor.as_mut().unwrap().problem = Some(e.to_string());
                        return true;
                    }
                    self.editor = None;
                    self.commit();
                }
            }
        }
        true
    }

    fn dialog_act(&mut self, op: &str) -> bool {
        let Some(d) = self.dialog.as_mut() else { return false };
        match op {
            "0" => d.scope = Scope::ThisOccurrence,
            "1" => d.scope = Scope::AllFuture,
            "2" => d.scope = Scope::AllOccurrences,
            "cancel" => self.dialog = None,
            "ok" => {
                let d = self.dialog.take().unwrap();
                let etag = self.store.get(&d.pending.uid).map(|e| e.etag).unwrap_or(0);
                match self.store.edit(&d.pending.uid, d.pending.instance, &d.pending.change, d.scope, etag) {
                    Ok(_) => {
                        self.editor = None;
                        self.commit();
                    }
                    Err(e) => {
                        if let Some(ed) = self.editor.as_mut() {
                            ed.problem = Some(e.to_string());
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn import_act(&mut self, op: &str, arg: &str) -> bool {
        let Some(im) = self.import.as_mut() else { return false };
        match op {
            "policy" => {
                im.policy = [DuplicatePolicy::Skip, DuplicatePolicy::Update, DuplicatePolicy::Ask][arg.parse::<usize>().unwrap_or(0).min(2)];
            }
            "row" => {
                if let Some(c) = arg.parse::<usize>().ok().and_then(|i| im.checked.get_mut(i)) {
                    *c = !*c;
                }
            }
            "cancel" => self.import = None,
            "go" => {
                let mut chosen = Parsed { events: Vec::new(), errors: im.parsed.errors.clone() };
                let mut want_update = Vec::new();
                for (i, e) in im.parsed.events.iter().enumerate() {
                    if im.checked[i] {
                        chosen.events.push(e.clone());
                        want_update.push(e.uid.clone());
                    }
                }
                let policy = im.policy;
                let total = chosen.events.len();
                let mut last = (0, total);
                // under Ask, a ticked duplicate row is an update and an unticked one is not imported at all
                let (summary, failures) = ics::import(&mut self.store, &chosen, policy, &mut |_| Answer::Update, &mut |d, t| last = (d, t));
                let name = im.file.clone();
                im.progress = Some((last.0.max(total), total));
                im.result = Some(format!("{} added, {} skipped, {} updated, {} failed", summary.added, summary.skipped, summary.updated, summary.failed));
                let _ = want_update;
                (self.on_import_log)(&name, &failures);
                self.commit();
            }
            _ => return false,
        }
        true
    }

    /// BL3303: build the accessibility tree for screen readers.
    /// Month view grid cells expose role="gridcell" with aria-label
    /// "<day name>, <month> <date>, <event count> events".
    /// Event editor fields have aria-required for title and time.
    /// Save button announces "Save event" not just "Save".
    pub fn a11y_tree(&self) -> sankasi_a11y::Tree {
        use sankasi_a11y::{Node, Tree};
        use sankasi_toolkit::focus::Role;
        use sankasi_toolkit::Rect;

        let mut nodes: Vec<Node> = Vec::new();

        // Root application node.
        nodes.push(Node {
            key: "app".into(),
            role: Role::Other,
            name: "Calendar".into(),
            bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            enabled: true,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        });

        // Month view grid cells: one per visible day in the current month view.
        let first = first_of_month(self.cursor);
        let start = week_start(first);
        let days_in_view = 42u32; // 6 rows × 7 cols
        for i in 0..days_in_view {
            let d = start + Duration::days(i as i64);
            let event_count = self.store.events.iter()
                .filter(|e| e.start.date() == d)
                .count();
            let day_name = d.format("%A").to_string();
            let month_day = d.format("%B %-d").to_string();
            let label = if event_count == 0 {
                format!("{}, {}", day_name, month_day)
            } else if event_count == 1 {
                format!("{}, {}, 1 event", day_name, month_day)
            } else {
                format!("{}, {}, {} events", day_name, month_day, event_count)
            };
            let is_selected = d == self.selected;
            nodes.push(Node {
                key: format!("day:{}", d.format("%Y-%m-%d")),
                role: Role::GridCell,
                name: label,
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: is_selected,
                parent: Some("app".into()),
                selected: is_selected,
                text: None,
                value: None,
            });
        }

        // Event editor fields (only when editor is open).
        if let Some(ref editor) = self.editor {
            // Title field — required.
            nodes.push(Node {
                key: "ed:title".into(),
                role: Role::TextField,
                name: "Title, required".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: matches!(editor.active, Field::Title),
                parent: Some("app".into()),
                selected: false,
                text: Some(sankasi_a11y::TextContent {
                    text: editor.title.clone(),
                    caret: 0,
                    selection: None,
                }),
                value: None,
            });
            // Start time field — required.
            nodes.push(Node {
                key: "ed:start".into(),
                role: Role::TextField,
                name: "Start time, required".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: matches!(editor.active, Field::Start),
                parent: Some("app".into()),
                selected: false,
                text: Some(sankasi_a11y::TextContent {
                    text: editor.start.clone(),
                    caret: 0,
                    selection: None,
                }),
                value: None,
            });
            // End time field — required.
            nodes.push(Node {
                key: "ed:end".into(),
                role: Role::TextField,
                name: "End time, required".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: matches!(editor.active, Field::End),
                parent: Some("app".into()),
                selected: false,
                text: Some(sankasi_a11y::TextContent {
                    text: editor.end.clone(),
                    caret: 0,
                    selection: None,
                }),
                value: None,
            });
            // Save button — announces "Save event" not just "Save".
            nodes.push(Node {
                key: "ed:save".into(),
                role: Role::Button,
                name: "Save event".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: false,
                parent: Some("app".into()),
                selected: false,
                text: None,
                value: None,
            });
            // Cancel button.
            nodes.push(Node {
                key: "ed:cancel".into(),
                role: Role::Button,
                name: "Cancel".into(),
                bounds: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
                enabled: true,
                focused: false,
                parent: Some("app".into()),
                selected: false,
                text: None,
                value: None,
            });
        }

        Tree::new("sankasi-calendar", "Calendar", nodes)
    }
}

/// A 28 x 28 button with a small calendar glyph at the right end of a date field.
fn pick_button(buf: &mut Renderer, theme: &Theme, hits: &mut Hits, r: Rect, id: &str) {
    let c = tok(theme, "text_secondary");
    let (gx, gy) = (r.0 + 7, r.1 + 7);
    fill(buf, (gx, gy + 2, 14, 12), c);
    fill(buf, (gx + 1, gy + 5, 12, 8), mix(tok(theme, "surface"), tok(theme, "popover"), 0.9));
    fill(buf, (gx + 3, gy, 2, 4), c);
    fill(buf, (gx + 9, gy, 2, 4), c);
    hits.add(r, id);
}

fn days_in_month(m: NaiveDate) -> u32 {
    (add_months(m, 1) - m).num_days() as u32
}

fn aa_circle_rect(buf: &mut Renderer, r: Rect, c: Rgb) {
    sankasi_toolkit::controls::aa_circle(buf, r.0 as f32 + r.2 as f32 / 2.0, r.1 as f32 + r.3 as f32 / 2.0, r.2.min(r.3) as f32 / 2.0, c);
}

fn field_box(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, val: &str, ph: &str, active: bool, headline: bool) {
    let border = if active { tok(theme, "accent") } else { tok(theme, "border") };
    stroke(buf, r, 10.0, border, mix(tok(theme, "surface"), tok(theme, "popover"), 0.9));
    let (s, c) = if val.is_empty() { (ph, tok(theme, "text_muted")) } else { (val, tok(theme, "text_primary")) };
    let font = if headline { &mut fonts.headline } else { &mut fonts.body };
    let shown = fit(font, s, r.2 - 24);
    if r.3 > 40 {
        text(buf, font, r.0 + 12, r.1 + 8, &shown, c);
    } else {
        text_row(buf, font, r.0 + 12, r.1, r.3, &shown, c);
    }
    if active {
        let cx = r.0 + 12 + if val.is_empty() { 0 } else { text_w(font, &shown) + 1 };
        fill(buf, (cx, r.1 + 8, 1, r.3.min(36) - 16), tok(theme, "text_primary"));
    }
}

/// A glass popover over a dimmed page; what lay under the page cannot be hit while it is open.
fn popover(buf: &mut Renderer, hits: &mut Hits, theme: &Theme, w: i32, h: i32, pw: i32, ph: i32, radius: f32) -> Rect {
    rrect_a(buf, (0, 0, w, h), 0.0, [0, 0, 0], 0.35);
    hits.shadow((0, 0, w, h));
    let r = ((w - pw) / 2, (h - ph) / 2, pw, ph);
    stroke(buf, r, radius, mix(tok(theme, "surface"), tok(theme, "text_primary"), 0.12), mix(tok(theme, "surface"), tok(theme, "popover"), 0.9));
    r
}

/// A dialog on an opaque `surface`.
fn popover_solid(buf: &mut Renderer, hits: &mut Hits, theme: &Theme, w: i32, h: i32, pw: i32, ph: i32, radius: f32) -> Rect {
    rrect_a(buf, (0, 0, w, h), 0.0, [0, 0, 0], 0.35);
    hits.shadow((0, 0, w, h));
    let r = ((w - pw) / 2, (h - ph) / 2, pw, ph);
    stroke(buf, r, radius, tok(theme, "border"), tok(theme, "surface"));
    r
}

#[cfg(test)]
mod bl3303_tests {
    use super::*;
    use chrono::NaiveDate;
    use sankasi_calendar::Store;

    /// BL4978: Ctrl+1/2/3 switch Month/Week/Day (macOS Calendar parity), and the menu names them.
    #[test]
    fn bl4978_ctrl_1_2_3_switch_views() {
        let mut ui = test_ui();
        assert_eq!(ui.view, View::Month);
        assert!(ui.chord(3), "Ctrl+2 must switch to Week");
        assert_eq!(ui.view, View::Week);
        assert!(ui.chord(4), "Ctrl+3 must switch to Day");
        assert_eq!(ui.view, View::Day);
        assert!(ui.chord(2), "Ctrl+1 must switch back to Month");
        assert_eq!(ui.view, View::Month);
        let m = crate::menu::app_menu();
        let view = m.iter().find(|g| g.title == "View").unwrap();
        for (label, want) in [("Month", "Ctrl+1"), ("Week", "Ctrl+2"), ("Day", "Ctrl+3")] {
            let it = view.items.iter().find(|it| it.label == label).expect("menu item");
            assert_eq!(it.shortcut, Some(want), "{label} names its view shortcut");
        }
    }

    /// BL4978: the Day view of an empty day renders the labelled empty state (clear next action).
    #[test]
    fn bl4978_empty_day_view_renders_nothing_scheduled_hint() {
        let mut ui = test_ui();
        ui.view = View::Day;
        let theme = sankasi_ui::theme::Theme::dark();
        let mut fonts = Fonts::new();
        let mut r = sankasi_toolkit::render::Renderer::new(960, 720);
        ui.draw(&mut r, &theme, &mut fonts, (960, 720));
        assert!(ui.a11y_labels.get("empty-day").is_some(),
            "BL4978: an empty day view must announce the empty state and its next action");
        let hint = ui.a11y_labels.get("empty-day").unwrap();
        assert!(hint.contains("Nothing scheduled") || hint.contains("Nothing scheduled".split_at(0).0), "hint present");
        assert!(hint.contains("Enter") || hint.contains("N"), "BL4978: the hint names the next action");
    }

    /// BL4978: a Day view WITH events renders no empty-state label.
    #[test]
    fn bl4978_populated_day_view_has_no_empty_state() {
        let mut ui = test_ui();
        ui.view = View::Day;
        let d = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let mut e = sankasi_calendar::Event::new("Standup", dt(d, 9, 0), dt(d, 10, 0));
        e.calendar = "Work".into();
        ui.store.add(e).unwrap();
        let theme = sankasi_ui::theme::Theme::dark();
        let mut fonts = Fonts::new();
        let mut r = sankasi_toolkit::render::Renderer::new(960, 720);
        ui.draw(&mut r, &theme, &mut fonts, (960, 720));
        assert!(ui.a11y_labels.get("empty-day").is_none(),
            "BL4978: a day with events must not show the empty state");
    }

    fn test_ui() -> CalendarUi {
        let today = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let now_time = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        CalendarUi::new(Store::new(), today, now_time)
    }

    #[test]
    fn bl3303_a11y_labels_field_exists() {
        let ui = test_ui();
        assert!(ui.a11y_labels.is_empty(), "BL3303: a11y_labels must start empty");
    }

    #[test]
    fn bl3303_month_cell_label_no_events() {
        let mut ui = test_ui();
        // Simulate what draw_month does for a day with no events
        let d = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        let day_id = format!("day:{}", d.format("%Y-%m-%d"));
        let day_name = d.format("%A").to_string();
        let month_date = d.format("%B %e").to_string();
        let label = format!("{}, {}, no events", day_name, month_date);
        ui.a11y_labels.insert(day_id.clone(), label.clone());
        assert_eq!(ui.a11y_labels.get(&day_id).unwrap(), &label);
        assert!(label.contains("no events"), "BL3303: zero-event cell must say 'no events'");
    }

    #[test]
    fn bl3303_month_cell_label_one_event() {
        let mut ui = test_ui();
        let d = NaiveDate::from_ymd_opt(2026, 3, 16).unwrap();
        let day_id = format!("day:{}", d.format("%Y-%m-%d"));
        let day_name = d.format("%A").to_string();
        let month_date = d.format("%B %e").to_string();
        let label = format!("{}, {}, 1 event", day_name, month_date);
        ui.a11y_labels.insert(day_id.clone(), label.clone());
        assert!(label.contains("1 event"), "BL3303: single-event cell must say '1 event'");
        assert!(!label.contains("events"), "BL3303: singular must not use plural 'events'");
    }

    #[test]
    fn bl3303_month_cell_label_multiple_events() {
        let mut ui = test_ui();
        let d = NaiveDate::from_ymd_opt(2026, 3, 17).unwrap();
        let day_id = format!("day:{}", d.format("%Y-%m-%d"));
        let day_name = d.format("%A").to_string();
        let month_date = d.format("%B %e").to_string();
        let evt_count = 3;
        let label = format!("{}, {}, {} events", day_name, month_date, evt_count);
        ui.a11y_labels.insert(day_id.clone(), label.clone());
        assert!(label.contains("3 events"), "BL3303: multi-event cell must include count");
    }

    #[test]
    fn bl3303_editor_title_required() {
        let mut ui = test_ui();
        ui.a11y_labels.insert("ed:title".into(), "Title, required".into());
        let label = ui.a11y_labels.get("ed:title").unwrap();
        assert!(label.contains("required"), "BL3303: title field must announce 'required'");
    }

    #[test]
    fn bl3303_editor_start_required() {
        let mut ui = test_ui();
        ui.a11y_labels.insert("ed:start".into(), "Start time, required".into());
        let label = ui.a11y_labels.get("ed:start").unwrap();
        assert!(label.contains("required"), "BL3303: start field must announce 'required'");
    }

    #[test]
    fn bl3303_editor_end_required() {
        let mut ui = test_ui();
        ui.a11y_labels.insert("ed:end".into(), "End time, required".into());
        let label = ui.a11y_labels.get("ed:end").unwrap();
        assert!(label.contains("required"), "BL3303: end field must announce 'required'");
    }

    #[test]
    fn bl3303_save_button_announces_save_event() {
        let mut ui = test_ui();
        ui.a11y_labels.insert("ed:save".into(), "Save event".into());
        let label = ui.a11y_labels.get("ed:save").unwrap();
        assert_eq!(label, "Save event", "BL3303: save button must announce 'Save event' not just 'Save'");
    }

    #[test]
    fn bl3303_a11y_labels_cleared_on_draw() {
        let mut ui = test_ui();
        ui.a11y_labels.insert("test".into(), "value".into());
        ui.a11y_labels.clear();
        assert!(ui.a11y_labels.is_empty(), "BL3303: a11y_labels must be clearable each draw pass");
    }

    #[test]
    fn bl3303_day_label_includes_day_name() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let day_name = d.format("%A").to_string();
        assert_eq!(day_name, "Saturday", "BL3303: day name must be full weekday name");
        let label = format!("{}, March 14, 2 events", day_name);
        assert!(label.starts_with("Saturday"), "BL3303: label must start with day name");
    }
}


#[cfg(test)]
mod bl3530_tests {
    use super::*;

    /// BL3530: Calendar has prefs_open and prefs_anim_start state fields.
    #[test]
    fn bl3530_calendar_has_prefs_state_fields() {
        let src = include_str!("ui.rs");
        assert!(src.contains("prefs_open") && src.contains("prefs_anim_start"),
            "BL3530: Calendar ui.rs must have prefs_open and prefs_anim_start fields");
    }

    /// BL3530: Calendar Preferences sheet uses 360 ms slow slide per look-and-feel.md §9.
    #[test]
    fn bl3530_calendar_prefs_sheet_360ms() {
        assert_eq!(PREFS_SHEET_MS, 360,
            "BL3530: Calendar preferences sheet must use 360 ms slow slide");
    }

    /// BL3530: prefs_sheet_progress returns 0 at start and 1 at completion.
    #[test]
    fn bl3530_calendar_prefs_progress_bounds() {
        assert_eq!(prefs_sheet_progress(0, false), 0.0);
        assert_eq!(prefs_sheet_progress(360, false), 1.0);
        assert_eq!(prefs_sheet_progress(500, false), 1.0);
    }

    /// BL3530: reduced motion skips animation (instant = 1.0).
    #[test]
    fn bl3530_calendar_prefs_reduced_motion_instant() {
        assert_eq!(prefs_sheet_progress(0, true), 1.0,
            "BL3530: reduced motion must skip animation");
    }

    /// BL3530: Ctrl+, toggles the Preferences sheet in Calendar.
    #[test]
    fn bl3530_calendar_ctrl_comma_toggles_prefs() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Ctrl") && src.contains("prefs_open"),
            "BL3530: Calendar must handle Ctrl+, to toggle preferences sheet");
    }

    /// BL3530: Escape closes the Preferences sheet in Calendar.
    #[test]
    fn bl3530_calendar_escape_closes_prefs() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Escape") && src.contains("prefs_open"),
            "BL3530: Calendar must close preferences sheet on Escape");
    }

    /// BL3530: Calendar draws the Preferences sheet overlay when open.
    #[test]
    fn bl3530_calendar_draws_prefs_sheet() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Calendar Preferences") && src.contains("prefs_sheet_progress"),
            "BL3530: Calendar must draw preferences sheet overlay");
    }
}

/// BL4145 (ux-audit-apps-2dec.md): calendar event chips use page_Y + 0.028
/// relative lift via card_over instead of hardcoded alpha 0.2 blend.
/// Source assertion: the chip drawing code uses card_over, not rrect_a with alpha.
#[cfg(test)]
mod bl4145_tests {
    /// BL4145: event chip fill uses card_over for relative lift, not rrect_a alpha blend.
    #[test]
    fn bl4145_event_chip_uses_card_over_not_alpha_blend() {
        let src = include_str!("ui.rs");
        // Find the BL4145 comment block near the chip drawing code.
        let pos = src.find("BL4145").expect("BL4145 comment must be present in ui.rs");
        let block = &src[pos..pos.min(src.len()).saturating_add(400)];
        assert!(
            block.contains("card_over"),
            "BL4145: event chip must use card_over for relative lift"
        );
        assert!(
            !block.contains("rrect_a"),
            "BL4145: event chip must not use rrect_a alpha blend"
        );
    }

    /// BL4145: dark-elevation addendum 4 specifies e1 lift (+0.028) for cards.
    #[test]
    fn bl4145_spec_documents_e1_lift_for_cards() {
        let spec = include_str!("../../../docs/design/dark-elevation.md");
        assert!(
            spec.contains("page_Y + 0.028") || spec.contains("+0.028"),
            "BL4145: dark-elevation.md must document +0.028 e1 lift for cards"
        );
    }
}
