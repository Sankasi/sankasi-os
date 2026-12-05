//! BL3164: Calendar full keyboard operation model.
//!
//! Arrow keys navigate dates in the month grid; Enter opens the event editor
//! for the focused date; Ctrl+N creates a new event; Escape closes open sheets.
//! All focus transitions use instant 80 ms (look-and-feel.md §9) with a
//! 2-colour focus ring per focus-ring-and-rulings.md §2.

use chrono::{Datelike, NaiveDate, Weekday};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Focus transition duration: `instant` token = 80 ms per look-and-feel.md §9.
pub const FOCUS_TRANSITION_MS: u64 = 80;

/// Focus ring stroke width in logical pixels (2-colour inset ring per focus-ring-and-rulings.md §2).
pub const FOCUS_RING_WIDTH: f32 = 2.0;

/// Outer ring colour token (first colour of the 2-colour inset ring).
pub const RING_OUTER_TOKEN: &str = "focus_ring_outer";

/// Inner ring colour token (second colour of the 2-colour inset ring).
pub const RING_INNER_TOKEN: &str = "focus_ring_inner";

/// Days per week in the calendar grid.
pub const DAYS_PER_WEEK: usize = 7;

/// Evdev keycode constants for arrow keys, Enter, Escape.
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
pub const KEY_UP: u32 = 103;
pub const KEY_DOWN: u32 = 108;
pub const KEY_ENTER: u32 = 28;
pub const KEY_ESCAPE: u32 = 1;
/// Ctrl+N evdev keycode (N = 49).
pub const KEY_N: u32 = 49;

// ---------------------------------------------------------------------------
// Navigation direction
// ---------------------------------------------------------------------------

/// Arrow key direction for date grid navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDir {
    Left,
    Right,
    Up,
    Down,
}

// ---------------------------------------------------------------------------
// Keyboard outcome
// ---------------------------------------------------------------------------

/// Result of a keyboard interaction in the calendar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyOutcome {
    /// Focus moved to a different date.
    Navigated(NaiveDate),
    /// Enter pressed on a date: open event editor.
    OpenEditor(NaiveDate),
    /// Ctrl+N pressed: create new event.
    CreateEvent,
    /// Escape pressed: close current sheet/editor.
    Closed,
    /// Key was not handled.
    Ignored,
}

// ---------------------------------------------------------------------------
// Date grid navigation
// ---------------------------------------------------------------------------

/// Navigate from `current` in `dir` within a month grid view.
///
/// Left/Right move by one day. Up/Down move by one week (7 days).
/// Navigation wraps at month boundaries when `wrap` is true, otherwise
/// it clamps to the first or last day of the visible range.
pub fn navigate_date(current: NaiveDate, dir: NavDir, wrap: bool) -> NaiveDate {
    match dir {
        NavDir::Left => {
            if wrap || current.day() > 1 {
                current.pred_opt().unwrap_or(current)
            } else {
                current
            }
        }
        NavDir::Right => {
            let next = current.succ_opt().unwrap_or(current);
            if wrap || next.month() == current.month() {
                next
            } else {
                current
            }
        }
        NavDir::Up => {
            let target = current - chrono::Duration::days(7);
            if wrap || target.month() == current.month() {
                target
            } else {
                current
            }
        }
        NavDir::Down => {
            let target = current + chrono::Duration::days(7);
            if wrap || target.month() == current.month() {
                target
            } else {
                current
            }
        }
    }
}

/// Navigate across weeks: move forward or backward by `weeks` weeks.
pub fn navigate_weeks(current: NaiveDate, weeks: i64) -> NaiveDate {
    current + chrono::Duration::weeks(weeks)
}

/// The column (0=Mon..6=Sun for ISO weeks) of a date in the grid.
pub fn grid_column(date: NaiveDate) -> usize {
    match date.weekday() {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

/// The row (0-based) of a date within its month's grid display.
/// Accounts for the offset of the first day of the month.
pub fn grid_row(date: NaiveDate) -> usize {
    let first = NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap();
    let offset = grid_column(first);
    (offset + date.day0() as usize) / DAYS_PER_WEEK
}

// ---------------------------------------------------------------------------
// Keyboard state
// ---------------------------------------------------------------------------

/// Headless keyboard navigation state for testing.
#[derive(Clone, Debug)]
pub struct CalendarKeyboard {
    /// Currently focused date.
    pub focused: NaiveDate,
    /// Whether an editor/sheet is open.
    pub sheet_open: bool,
    /// The last outcome (for test assertions).
    pub last_outcome: KeyOutcome,
}

impl CalendarKeyboard {
    /// Create a new keyboard state focused on `date`.
    pub fn new(date: NaiveDate) -> Self {
        Self {
            focused: date,
            sheet_open: false,
            last_outcome: KeyOutcome::Ignored,
        }
    }

    /// Handle an arrow key press. Returns the navigation outcome.
    pub fn arrow(&mut self, dir: NavDir) -> KeyOutcome {
        let new_date = navigate_date(self.focused, dir, true);
        if new_date != self.focused {
            self.focused = new_date;
            self.last_outcome = KeyOutcome::Navigated(new_date);
        } else {
            self.last_outcome = KeyOutcome::Ignored;
        }
        self.last_outcome.clone()
    }

    /// Handle Enter key: open editor for focused date.
    pub fn enter(&mut self) -> KeyOutcome {
        self.sheet_open = true;
        self.last_outcome = KeyOutcome::OpenEditor(self.focused);
        self.last_outcome.clone()
    }

    /// Handle Ctrl+N: create new event.
    pub fn ctrl_n(&mut self) -> KeyOutcome {
        self.sheet_open = true;
        self.last_outcome = KeyOutcome::CreateEvent;
        self.last_outcome.clone()
    }

    /// Handle Escape: close open sheet/editor.
    pub fn escape(&mut self) -> KeyOutcome {
        if self.sheet_open {
            self.sheet_open = false;
            self.last_outcome = KeyOutcome::Closed;
        } else {
            self.last_outcome = KeyOutcome::Ignored;
        }
        self.last_outcome.clone()
    }

    /// Process a raw evdev keycode with optional Ctrl modifier.
    pub fn handle_key(&mut self, keycode: u32, ctrl: bool) -> KeyOutcome {
        if ctrl && keycode == KEY_N {
            return self.ctrl_n();
        }
        match keycode {
            KEY_LEFT => self.arrow(NavDir::Left),
            KEY_RIGHT => self.arrow(NavDir::Right),
            KEY_UP => self.arrow(NavDir::Up),
            KEY_DOWN => self.arrow(NavDir::Down),
            KEY_ENTER => self.enter(),
            KEY_ESCAPE => self.escape(),
            _ => {
                self.last_outcome = KeyOutcome::Ignored;
                KeyOutcome::Ignored
            }
        }
    }

    /// Row and column of the focused date in the grid.
    pub fn grid_position(&self) -> (usize, usize) {
        (grid_row(self.focused), grid_column(self.focused))
    }
}

// ---------------------------------------------------------------------------
// BL3164 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3164_tests {
    use super::*;

    fn jan15() -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 1, 15).unwrap()
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3164_focus_transition_is_instant_80ms() {
        assert_eq!(
            FOCUS_TRANSITION_MS, 80,
            "BL3164: focus transitions must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3164_focus_ring_width_is_2() {
        assert_eq!(
            FOCUS_RING_WIDTH, 2.0,
            "BL3164: focus ring must be 2 px per focus-ring-and-rulings.md §2"
        );
    }

    #[test]
    fn bl3164_ring_tokens_are_two_colour() {
        assert_ne!(
            RING_OUTER_TOKEN, RING_INNER_TOKEN,
            "BL3164: focus ring must use two distinct colour tokens"
        );
    }

    // -- Arrow key navigation ---------------------------------------------

    #[test]
    fn bl3164_right_arrow_moves_one_day() {
        let result = navigate_date(jan15(), NavDir::Right, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 1, 16).unwrap());
    }

    #[test]
    fn bl3164_left_arrow_moves_one_day_back() {
        let result = navigate_date(jan15(), NavDir::Left, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 1, 14).unwrap());
    }

    #[test]
    fn bl3164_down_arrow_moves_one_week() {
        let result = navigate_date(jan15(), NavDir::Down, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 1, 22).unwrap());
    }

    #[test]
    fn bl3164_up_arrow_moves_one_week_back() {
        let result = navigate_date(jan15(), NavDir::Up, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 1, 8).unwrap());
    }

    #[test]
    fn bl3164_right_wraps_at_month_end() {
        let jan31 = NaiveDate::from_ymd_opt(2025, 1, 31).unwrap();
        let result = navigate_date(jan31, NavDir::Right, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 2, 1).unwrap());
    }

    #[test]
    fn bl3164_left_wraps_at_month_start() {
        let jan1 = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let result = navigate_date(jan1, NavDir::Left, true);
        assert_eq!(result, NaiveDate::from_ymd_opt(2024, 12, 31).unwrap());
    }

    #[test]
    fn bl3164_no_wrap_clamps_at_month_end() {
        let jan31 = NaiveDate::from_ymd_opt(2025, 1, 31).unwrap();
        let result = navigate_date(jan31, NavDir::Right, false);
        assert_eq!(result, jan31, "BL3164: without wrap, right at month end must clamp");
    }

    // -- Navigate to next week --------------------------------------------

    #[test]
    fn bl3164_navigate_to_next_week() {
        let start = jan15();
        let next_week = navigate_weeks(start, 1);
        assert_eq!(next_week, NaiveDate::from_ymd_opt(2025, 1, 22).unwrap());
    }

    #[test]
    fn bl3164_navigate_two_weeks_forward() {
        let start = jan15();
        let result = navigate_weeks(start, 2);
        assert_eq!(result, NaiveDate::from_ymd_opt(2025, 1, 29).unwrap());
    }

    // -- Grid position ----------------------------------------------------

    #[test]
    fn bl3164_grid_column_wednesday() {
        // 2025-01-15 is a Wednesday
        assert_eq!(grid_column(jan15()), 2);
    }

    #[test]
    fn bl3164_grid_column_monday() {
        let mon = NaiveDate::from_ymd_opt(2025, 1, 13).unwrap();
        assert_eq!(grid_column(mon), 0);
    }

    #[test]
    fn bl3164_grid_column_sunday() {
        let sun = NaiveDate::from_ymd_opt(2025, 1, 19).unwrap();
        assert_eq!(grid_column(sun), 6);
    }

    // -- Keyboard state machine -------------------------------------------

    #[test]
    fn bl3164_arrow_updates_focused_date() {
        let mut kb = CalendarKeyboard::new(jan15());
        kb.arrow(NavDir::Right);
        assert_eq!(kb.focused, NaiveDate::from_ymd_opt(2025, 1, 16).unwrap());
        assert!(matches!(kb.last_outcome, KeyOutcome::Navigated(_)));
    }

    #[test]
    fn bl3164_enter_opens_editor() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.enter();
        assert_eq!(outcome, KeyOutcome::OpenEditor(jan15()));
        assert!(kb.sheet_open);
    }

    #[test]
    fn bl3164_ctrl_n_creates_event() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.ctrl_n();
        assert_eq!(outcome, KeyOutcome::CreateEvent);
        assert!(kb.sheet_open);
    }

    #[test]
    fn bl3164_escape_closes_sheet() {
        let mut kb = CalendarKeyboard::new(jan15());
        kb.enter(); // open sheet
        assert!(kb.sheet_open);
        let outcome = kb.escape();
        assert_eq!(outcome, KeyOutcome::Closed);
        assert!(!kb.sheet_open);
    }

    #[test]
    fn bl3164_escape_without_sheet_is_ignored() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.escape();
        assert_eq!(outcome, KeyOutcome::Ignored);
    }

    // -- Raw keycode handling ---------------------------------------------

    #[test]
    fn bl3164_handle_key_right_arrow() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.handle_key(KEY_RIGHT, false);
        assert!(matches!(outcome, KeyOutcome::Navigated(_)));
    }

    #[test]
    fn bl3164_handle_key_ctrl_n() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.handle_key(KEY_N, true);
        assert_eq!(outcome, KeyOutcome::CreateEvent);
    }

    #[test]
    fn bl3164_handle_key_n_without_ctrl_is_ignored() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.handle_key(KEY_N, false);
        assert_eq!(outcome, KeyOutcome::Ignored);
    }

    #[test]
    fn bl3164_handle_key_enter() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.handle_key(KEY_ENTER, false);
        assert_eq!(outcome, KeyOutcome::OpenEditor(jan15()));
    }

    #[test]
    fn bl3164_handle_key_escape() {
        let mut kb = CalendarKeyboard::new(jan15());
        kb.handle_key(KEY_ENTER, false); // open sheet
        let outcome = kb.handle_key(KEY_ESCAPE, false);
        assert_eq!(outcome, KeyOutcome::Closed);
    }

    #[test]
    fn bl3164_handle_unknown_key_is_ignored() {
        let mut kb = CalendarKeyboard::new(jan15());
        let outcome = kb.handle_key(999, false);
        assert_eq!(outcome, KeyOutcome::Ignored);
    }

    // -- Full workflow: navigate → create → save --------------------------

    #[test]
    fn bl3164_full_keyboard_workflow() {
        let mut kb = CalendarKeyboard::new(jan15());

        // Navigate to next week using arrows
        for _ in 0..7 {
            kb.arrow(NavDir::Right);
        }
        let target = NaiveDate::from_ymd_opt(2025, 1, 22).unwrap();
        assert_eq!(kb.focused, target, "BL3164: must navigate to next week via arrows");

        // Create event via Ctrl+N
        let outcome = kb.handle_key(KEY_N, true);
        assert_eq!(outcome, KeyOutcome::CreateEvent);
        assert!(kb.sheet_open, "BL3164: sheet must be open after Ctrl+N");

        // Close via Escape (simulating save completion)
        let outcome = kb.handle_key(KEY_ESCAPE, false);
        assert_eq!(outcome, KeyOutcome::Closed);
        assert!(!kb.sheet_open);
    }

    // -- Grid position tracking -------------------------------------------

    #[test]
    fn bl3164_grid_position_tracks_focus() {
        let mut kb = CalendarKeyboard::new(jan15());
        let (r1, c1) = kb.grid_position();

        kb.arrow(NavDir::Right);
        let (r2, c2) = kb.grid_position();
        assert_eq!(c2, c1 + 1, "BL3164: right arrow must increment column");
        assert_eq!(r2, r1);

        kb.arrow(NavDir::Down);
        let (r3, _) = kb.grid_position();
        assert_eq!(r3, r2 + 1, "BL3164: down arrow must increment row");
    }
}