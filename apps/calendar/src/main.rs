//! Sankasi OS calendar: the command line entry points of the app (the window comes with the design team's design).
//!
//!   sankasi-calendar --check-reminders            fire the reminders that are due, once (the timer and the login run this)
//!   sankasi-calendar --reminders-daemon           the same every 15 s, and Snooze 15 min on a notification works
//!   sankasi-calendar --import FILE.ics [--policy skip|update]
//!
//! The events are in `~/.local/share/sankasi/calendar/events.json`, what the reminders fired in `~/.local/state/sankasi/calendar/`.

mod app;
mod menu;
mod notifier;
mod portal;
mod print_view;
mod ui;
mod quick;
mod permission_banner;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod bl3149_tests;
#[cfg(test)]
mod bl3164_tests;
#[cfg(test)]
mod bl3303_tests;
#[cfg(test)]
mod bl4144_tests;
#[cfg(test)]
mod bl9752_tests;
#[cfg(test)]
mod bl4213_tests;
#[cfg(test)]
#[path = "bl4720_tests.rs"]
mod bl4720_tests;
#[cfg(test)]
#[path = "bl4143_tests.rs"]
mod bl4143_tests;

// ---------------------------------------------------------------------------
// BL3411 tests: Ctrl+F focuses event search field
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3411_tests.rs"]
mod bl3411_tests;

use sankasi_calendar::ics::{self, Answer, DuplicatePolicy};
use sankasi_calendar::reminders::{self, Engine};
use sankasi_calendar::Store;
use std::path::Path;

/// `--import`: read the file, say what is in it, add it to the store, log what failed. The text printed is what the status line shows.
pub fn import_file(file: &Path, store_path: &Path, policy: DuplicatePolicy, log: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let parsed = ics::parse(&text);
    let preview = ics::preview(&parsed);
    let mut store = Store::load(store_path);
    let (summary, failures) = ics::import(&mut store, &parsed, policy, &mut |_| Answer::Skip, &mut |_, _| {});
    store.save(store_path).map_err(|e| e.to_string())?;
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    ics::write_log(log, &name, &failures).map_err(|e| e.to_string())?;
    let mut out = format!("{}: {} added, {} skipped, {} updated, {} failed", preview.text(), summary.added, summary.skipped, summary.updated, summary.failed);
    if summary.failed > 0 {
        out.push_str(&format!(" (see {})", log.display()));
    }
    Ok(out)
}

fn policy_of(s: &str) -> Option<DuplicatePolicy> {
    match s {
        "skip" => Some(DuplicatePolicy::Skip),
        "update" => Some(DuplicatePolicy::Update),
        _ => None,
    }
}

// ── BL2883: month/week/day view layout constants and types ───────────────────

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use sankasi_ui::theme::Theme;

/// Minimum day cell size in month view (logical px).
pub const MONTH_CELL_MIN: u32 = 80;
/// Event pill height in month view.
pub const EVENT_PILL_H: u32 = 20;
/// Maximum visible event pills per day cell before "+N more".
pub const MAX_VISIBLE_PILLS: usize = 3;
/// Hour row height in week view.
pub const WEEK_HOUR_H: u32 = 60;
/// Number of hour rows in week/day view.
pub const HOURS_PER_DAY: u32 = 24;
/// Day view slot granularity in minutes.
pub const DAY_SLOT_MINUTES: u32 = 30;
/// Accent circle diameter for current day highlight.
pub const TODAY_CIRCLE_D: u32 = 32;
/// Header height containing view switcher and navigation.
pub const HEADER_H: u32 = 48;
/// Number of columns in month/week grid.
pub const GRID_COLS: u32 = 7;
/// Number of rows in month grid.
pub const MONTH_ROWS: u32 = 6;

/// Calendar view mode selected by the segmented control in the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Month,
    Week,
    Day,
}

/// A calendar event with start/end times and a source identifier for colour derivation.
#[derive(Debug, Clone)]
pub struct CalendarEvent {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// Source identifier (e.g. calendar name); colour is derived from its hash.
    pub source: String,
}

impl CalendarEvent {
    /// Derive an RGB colour from the source string hash per theme-generation.md §5.
    pub fn source_colour(&self) -> [u8; 3] {
        source_hash_colour(&self.source)
    }

    /// Check if this event overlaps a given date (for month view).
    pub fn overlaps_date(&self, date: NaiveDate) -> bool {
        let day_start = date.and_hms_opt(0, 0, 0).unwrap();
        let day_end = date.and_hms_opt(23, 59, 59).unwrap();
        self.start <= day_end && self.end >= day_start
    }
}

/// Derive a deterministic RGB colour from a source string hash.
/// Uses a simple FNV-1a-like hash mapped to HSL hue for distinct pastel colours.
pub fn source_hash_colour(source: &str) -> [u8; 3] {
    let mut hash: u32 = 0x811c9dc5;
    for b in source.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    // Map to hue 0..360, fixed saturation 65%, lightness 55% for readable pastels.
    let hue = (hash % 360) as f32;
    hsl_to_rgb(hue, 0.65, 0.55)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

/// Application state for the calendar views.
pub struct CalendarApp {
    pub view: ViewMode,
    /// The currently focused date (determines which month/week/day is shown).
    pub focus: NaiveDate,
    pub events: Vec<CalendarEvent>,
}

impl CalendarApp {
    pub fn new() -> Self {
        CalendarApp {
            view: ViewMode::Month,
            focus: chrono::Local::now().date_naive(),
            events: Vec::new(),
        }
    }

    /// Navigate to today.
    pub fn go_today(&mut self) {
        self.focus = chrono::Local::now().date_naive();
    }

    /// Navigate forward by one unit (month/week/day depending on view).
    pub fn navigate_forward(&mut self) {
        self.focus = match self.view {
            ViewMode::Month => self.focus + Duration::days(28),
            ViewMode::Week => self.focus + Duration::weeks(1),
            ViewMode::Day => self.focus + Duration::days(1),
        };
    }

    /// Navigate backward by one unit.
    pub fn navigate_back(&mut self) {
        self.focus = match self.view {
            ViewMode::Month => self.focus - Duration::days(28),
            ViewMode::Week => self.focus - Duration::weeks(1),
            ViewMode::Day => self.focus - Duration::days(1),
        };
    }

    /// Get events for a specific date.
    pub fn events_on(&self, date: NaiveDate) -> Vec<&CalendarEvent> {
        self.events.iter().filter(|e| e.overlaps_date(date)).collect()
    }

    /// Render the month view and return layout metadata for testing.
    pub fn render_month(&self, w: u32, h: u32, _theme: &Theme) -> MonthLayout {
        let cell_w = (w / GRID_COLS).max(MONTH_CELL_MIN);
        let cell_h = ((h - HEADER_H) / MONTH_ROWS).max(MONTH_CELL_MIN);
        let today = chrono::Local::now().date_naive();

        // First day of the month grid (may be in previous month).
        let first_of_month = NaiveDate::from_ymd_opt(self.focus.year(), self.focus.month(), 1).unwrap();
        let start_weekday = first_of_month.weekday().num_days_from_monday(); // 0=Mon
        let grid_start = first_of_month - Duration::days(start_weekday as i64);

        let mut cells = Vec::with_capacity((GRID_COLS * MONTH_ROWS) as usize);
        for row in 0..MONTH_ROWS {
            for col in 0..GRID_COLS {
                let idx = (row * GRID_COLS + col) as usize;
                let date = grid_start + Duration::days(idx as i64);
                let x = col * cell_w;
                let y = HEADER_H + row * cell_h;
                let is_today = date == today;
                let is_current_month = date.month() == self.focus.month();
                let events = self.events_on(date);
                let visible_pills = events.len().min(MAX_VISIBLE_PILLS);
                let overflow = if events.len() > MAX_VISIBLE_PILLS {
                    Some(events.len() - MAX_VISIBLE_PILLS)
                } else {
                    None
                };

                cells.push(MonthCell {
                    date,
                    x,
                    y,
                    w: cell_w,
                    h: cell_h,
                    is_today,
                    is_current_month,
                    visible_pills,
                    overflow,
                    event_colours: events.iter().map(|e| e.source_colour()).collect(),
                });
            }
        }

        MonthLayout {
            cell_w,
            cell_h,
            cells,
            grid_start,
        }
    }
}

/// Layout metadata returned from month view rendering for test assertions.
#[derive(Debug)]
pub struct MonthLayout {
    pub cell_w: u32,
    pub cell_h: u32,
    pub cells: Vec<MonthCell>,
    pub grid_start: NaiveDate,
}

/// A single day cell in the month grid.
#[derive(Debug)]
pub struct MonthCell {
    pub date: NaiveDate,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub is_today: bool,
    pub is_current_month: bool,
    pub visible_pills: usize,
    pub overflow: Option<usize>,
    pub event_colours: Vec<[u8; 3]>,
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--check-reminders") => {
            let store = Store::load(&Store::default_path());
            let state = Engine::default_path();
            let mut engine = Engine::load(&state);
            let mut n = notifier::Dbus::new();
            let sent = reminders::run(&mut engine, &store, chrono::Local::now().naive_local(), &mut n, &state);
            println!("{} reminder(s) fired", sent.len());
        }
        Some("--reminders-daemon") => notifier::daemon(),
        Some("--import") => {
            let Some(file) = args.get(1) else {
                eprintln!("usage: sankasi-calendar --import FILE.ics [--policy skip|update]");
                std::process::exit(2);
            };
            let policy = args.iter().position(|a| a == "--policy").and_then(|i| args.get(i + 1)).and_then(|p| policy_of(p)).unwrap_or(DuplicatePolicy::Skip);
            match import_file(Path::new(file), &Store::default_path(), policy, &ics::log_path()) {
                Ok(line) => println!("{line}"),
                Err(e) => {
                    eprintln!("sankasi-calendar: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("--version") => println!("sankasi-calendar {}", env!("CARGO_PKG_VERSION")),
        // no argument opens the window; a .ics file opens it on the import preview
        _ => app::run(args.iter().find(|a| a.ends_with(".ics")).cloned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_adds_logs_what_failed_and_a_second_run_skips() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("work.ics");
        let mut text = String::from("BEGIN:VCALENDAR\nVERSION:2.0\n");
        for i in 0..3 {
            text.push_str(&format!("BEGIN:VEVENT\nUID:u{i}\nSUMMARY:E{i}\nDTSTART:2026120{}T090000\nDTEND:2026120{}T100000\nEND:VEVENT\n", i + 1, i + 1));
        }
        text.push_str("BEGIN:VEVENT\nUID:bad\nSUMMARY:Bad\nDTSTART:soon\nEND:VEVENT\nEND:VCALENDAR\n");
        std::fs::write(&file, text).unwrap();
        let (store, log) = (d.path().join("events.json"), d.path().join("Documents/import.log"));
        let line = import_file(&file, &store, DuplicatePolicy::Skip, &log).unwrap();
        assert!(line.contains("3 events") && line.contains("3 added") && line.contains("1 failed"), "{line}");
        assert!(std::fs::read_to_string(&log).unwrap().contains("line 24:"), "{}", std::fs::read_to_string(&log).unwrap());
        let again = import_file(&file, &store, DuplicatePolicy::Skip, &log).unwrap();
        assert!(again.contains("0 added") && again.contains("3 skipped"), "{again}");
        assert_eq!(Store::load(&store).events.len(), 3);
        assert!(import_file(&d.path().join("missing.ics"), &store, DuplicatePolicy::Skip, &log).is_err());
        assert_eq!(policy_of("update"), Some(DuplicatePolicy::Update));
        assert_eq!(policy_of("ask"), None);
    }
}

// ── BL2883 tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl2883_tests {
    use super::*;
    use chrono::NaiveDate;

    fn make_test_events(base_date: NaiveDate) -> Vec<CalendarEvent> {
        (0..5)
            .map(|i| CalendarEvent {
                title: format!("Event {}", i),
                start: base_date.and_hms_opt(9 + i as u32, 0, 0).unwrap(),
                end: base_date.and_hms_opt(10 + i as u32, 0, 0).unwrap(),
                source: format!("calendar-{}", i),
            })
            .collect()
    }

    #[test]
    fn bl2883_month_view_five_events_shows_three_pills_plus_two_more() {
        let base = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
        let mut app = CalendarApp::new();
        app.focus = base;
        app.events = make_test_events(base);

        let layout = app.render_month(800, 600, &Theme::dark());

        // Find the cell for our target date.
        let cell = layout.cells.iter().find(|c| c.date == base).expect("target date must be in grid");

        assert_eq!(
            cell.visible_pills, MAX_VISIBLE_PILLS,
            "BL2883: month view must show exactly {} pills when {} events exist",
            MAX_VISIBLE_PILLS, 5
        );
        assert_eq!(
            cell.overflow,
            Some(2),
            "BL2883: month view must show '+2 more' for 5 events with max {} visible",
            MAX_VISIBLE_PILLS
        );
    }

    #[test]
    fn bl2883_month_cell_minimum_size_is_80x80() {
        let app = CalendarApp::new();
        // Render at a small size to verify minimum clamping.
        let layout = app.render_month(400, 300, &Theme::dark());
        assert!(
            layout.cell_w >= MONTH_CELL_MIN,
            "BL2883: cell width must be at least {} px, got {}",
            MONTH_CELL_MIN,
            layout.cell_w
        );
        assert!(
            layout.cell_h >= MONTH_CELL_MIN,
            "BL2883: cell height must be at least {} px, got {}",
            MONTH_CELL_MIN,
            layout.cell_h
        );
    }

    #[test]
    fn bl2883_event_pill_height_is_20px() {
        assert_eq!(
            EVENT_PILL_H, 20,
            "BL2883: event pill height must be 20 px"
        );
    }

    #[test]
    fn bl2883_week_hour_height_is_60px() {
        assert_eq!(
            WEEK_HOUR_H, 60,
            "BL2883: week view hour height must be 60 px"
        );
    }

    #[test]
    fn bl2883_today_circle_diameter_is_32px() {
        assert_eq!(
            TODAY_CIRCLE_D, 32,
            "BL2883: today accent circle must be 32 px diameter"
        );
    }

    #[test]
    fn bl2883_source_hash_produces_deterministic_distinct_colours() {
        let c1 = source_hash_colour("personal");
        let c2 = source_hash_colour("work");
        let c3 = source_hash_colour("personal");
        assert_eq!(c1, c3, "BL2883: same source must produce same colour");
        assert_ne!(c1, c2, "BL2883: different sources must produce different colours");
    }

    #[test]
    fn bl2883_navigate_today_sets_focus_to_current_date() {
        let mut app = CalendarApp::new();
        app.focus = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        app.go_today();
        let today = chrono::Local::now().date_naive();
        assert_eq!(
            app.focus, today,
            "BL2883: go_today must set focus to current date"
        );
    }

    #[test]
    fn bl2883_month_grid_has_42_cells() {
        let app = CalendarApp::new();
        let layout = app.render_month(800, 600, &Theme::dark());
        assert_eq!(
            layout.cells.len(),
            (GRID_COLS * MONTH_ROWS) as usize,
            "BL2883: month grid must have 7×6 = 42 cells"
        );
    }

    #[test]
    fn bl2883_week_view_constants_are_correct() {
        assert_eq!(HOURS_PER_DAY, 24, "BL2883: week view must have 24 hour rows");
        assert_eq!(GRID_COLS, 7, "BL2883: week view must have 7 columns");
    }

    #[test]
    fn bl2883_day_view_slot_granularity_is_30_minutes() {
        assert_eq!(
            DAY_SLOT_MINUTES, 30,
            "BL2883: day view must use 30-minute granularity"
        );
    }

    #[test]
    fn bl2883_events_on_returns_only_matching_date() {
        let d1 = NaiveDate::from_ymd_opt(2026, 11, 15).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let mut app = CalendarApp::new();
        app.events = vec![
            CalendarEvent {
                title: "A".into(),
                start: d1.and_hms_opt(9, 0, 0).unwrap(),
                end: d1.and_hms_opt(10, 0, 0).unwrap(),
                source: "s1".into(),
            },
            CalendarEvent {
                title: "B".into(),
                start: d2.and_hms_opt(9, 0, 0).unwrap(),
                end: d2.and_hms_opt(10, 0, 0).unwrap(),
                source: "s2".into(),
            },
        ];
        assert_eq!(app.events_on(d1).len(), 1, "BL2883: only events on d1");
        assert_eq!(app.events_on(d2).len(), 1, "BL2883: only events on d2");
    }
}