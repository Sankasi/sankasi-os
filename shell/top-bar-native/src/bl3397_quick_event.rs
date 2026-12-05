//! BL3397: Quick calendar event creation from top bar date popover.
//!
//! Create calendar event from top bar date menu without opening full
//! Calendar app: click date in top bar, popover shows mini-calendar
//! (fast 140 ms open per look-and-feel.md §9); click "+" creates inline
//! event form; save commits within 80 ms (instant); event appears in
//! Calendar app next open.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Popover open animation: fast 140 ms per look-and-feel.md §9.
pub const POPOVER_OPEN_MS: u64 = 140;

/// Event save commit: instant 80 ms per look-and-feel.md §9.
pub const SAVE_COMMIT_MS: u64 = 80;

/// Form appear animation: instant 80 ms per look-and-feel.md §9.
pub const FORM_APPEAR_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Event title font role: body 14/20 per look-and-feel.md §5.
pub const TITLE_FONT_SIZE: f32 = 14.0;

/// Event title line-height.
pub const TITLE_LINE_HEIGHT: f32 = 20.0;

/// Time slot font role: caption 12/16 per look-and-feel.md §5.
pub const TIME_SLOT_FONT_SIZE: f32 = 12.0;

/// Time slot line-height.
pub const TIME_SLOT_LINE_HEIGHT: f32 = 16.0;

/// Save button label colour token.
pub const SAVE_BUTTON_COLOUR_TOKEN: &str = "accent";

/// Form background colour token.
pub const FORM_BG_COLOUR_TOKEN: &str = "surface.elevated";

// ---------------------------------------------------------------------------
// Inline event form model
// ---------------------------------------------------------------------------

/// State of the inline event creation form.
#[derive(Clone, Debug, PartialEq)]
pub enum FormState {
    /// No form visible; showing mini-calendar.
    Hidden,
    /// Form is visible and editable.
    Editing {
        /// Event title being typed.
        title: String,
        /// Selected date (YYYY-MM-DD).
        date: String,
        /// Start time (HH:MM).
        start_time: String,
        /// End time (HH:MM).
        end_time: String,
    },
    /// Save was committed; form dismissed.
    Saved,
}

/// A quick event created from the date popover.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickEvent {
    /// Event title.
    pub title: String,
    /// Date in YYYY-MM-DD format.
    pub date: String,
    /// Start time in HH:MM format.
    pub start_time: String,
    /// End time in HH:MM format.
    pub end_time: String,
    /// When the event was saved.
    pub saved_at: Instant,
}

impl QuickEvent {
    /// Create a new quick event.
    pub fn new(
        title: impl Into<String>,
        date: impl Into<String>,
        start_time: impl Into<String>,
        end_time: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            date: date.into(),
            start_time: start_time.into(),
            end_time: end_time.into(),
            saved_at: Instant::now(),
        }
    }

    /// Create with explicit save timestamp (for testing).
    pub fn with_save_time(
        title: impl Into<String>,
        date: impl Into<String>,
        start_time: impl Into<String>,
        end_time: impl Into<String>,
        saved_at: Instant,
    ) -> Self {
        Self {
            title: title.into(),
            date: date.into(),
            start_time: start_time.into(),
            end_time: end_time.into(),
            saved_at,
        }
    }

    /// Validate that all required fields are non-empty.
    pub fn is_valid(&self) -> bool {
        !self.title.trim().is_empty()
            && !self.date.is_empty()
            && !self.start_time.is_empty()
            && !self.end_time.is_empty()
    }

    /// Format as ICS-compatible datetime string (YYYYMMDDTHHMMSS).
    pub fn start_datetime_ics(&self) -> Option<String> {
        let date = self.date.replace('-', "");
        let time = self.start_time.replace(':', "");
        if date.len() == 8 && time.len() == 4 {
            Some(format!("{}T{}00", date, time))
        } else {
            None
        }
    }

    /// Format as ICS-compatible datetime string for end time.
    pub fn end_datetime_ics(&self) -> Option<String> {
        let date = self.date.replace('-', "");
        let time = self.end_time.replace(':', "");
        if date.len() == 8 && time.len() == 4 {
            Some(format!("{}T{}00", date, time))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Quick event form controller
// ---------------------------------------------------------------------------

/// Manages the inline event form lifecycle.
#[derive(Clone, Debug)]
pub struct QuickEventForm {
    /// Current form state.
    pub state: FormState,
    /// Events saved during this session.
    pub saved_events: Vec<QuickEvent>,
    /// When the form was opened (for animation timing).
    pub form_opened_at: Option<Instant>,
    /// When the last save completed (for animation timing).
    pub last_save_at: Option<Instant>,
}

impl QuickEventForm {
    /// Create a new form controller.
    pub fn new() -> Self {
        Self {
            state: FormState::Hidden,
            saved_events: Vec::new(),
            form_opened_at: None,
            last_save_at: None,
        }
    }

    /// Open the inline event form for a given date.
    pub fn open_form(&mut self, date: impl Into<String>, now: Instant) {
        self.state = FormState::Editing {
            title: String::new(),
            date: date.into(),
            start_time: "09:00".into(),
            end_time: "10:00".into(),
        };
        self.form_opened_at = Some(now);
    }

    /// Update the event title.
    pub fn set_title(&mut self, title: impl Into<String>) -> bool {
        if let FormState::Editing { title: ref mut t, .. } = self.state {
            *t = title.into();
            true
        } else {
            false
        }
    }

    /// Update the start time.
    pub fn set_start_time(&mut self, time: impl Into<String>) -> bool {
        if let FormState::Editing { start_time: ref mut s, .. } = self.state {
            *s = time.into();
            true
        } else {
            false
        }
    }

    /// Update the end time.
    pub fn set_end_time(&mut self, time: impl Into<String>) -> bool {
        if let FormState::Editing { end_time: ref mut e, .. } = self.state {
            *e = time.into();
            true
        } else {
            false
        }
    }

    /// Save the event. Returns the saved event if valid, None otherwise.
    pub fn save(&mut self, now: Instant) -> Option<&QuickEvent> {
        let (title, date, start_time, end_time) = match &self.state {
            FormState::Editing { title, date, start_time, end_time } => {
                (title.clone(), date.clone(), start_time.clone(), end_time.clone())
            }
            _ => return None,
        };

        let event = QuickEvent::with_save_time(title, date, start_time, end_time, now);
        if !event.is_valid() {
            return None;
        }

        self.saved_events.push(event);
        self.state = FormState::Saved;
        self.last_save_at = Some(now);
        self.saved_events.last()
    }

    /// Cancel editing and hide the form.
    pub fn cancel(&mut self) {
        self.state = FormState::Hidden;
        self.form_opened_at = None;
    }

    /// Whether the form is currently visible.
    pub fn is_visible(&self) -> bool {
        matches!(self.state, FormState::Editing { .. })
    }

    /// The current title being edited, if any.
    pub fn current_title(&self) -> Option<&str> {
        match &self.state {
            FormState::Editing { title, .. } => Some(title.as_str()),
            _ => None,
        }
    }

    /// Number of events saved in this session.
    pub fn saved_count(&self) -> usize {
        self.saved_events.len()
    }

    /// Whether the form open animation is still active.
    pub fn form_animation_active(&self, now: Instant) -> bool {
        self.form_opened_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= FORM_APPEAR_MS)
            .unwrap_or(false)
    }

    /// Whether the save flash is still active.
    pub fn save_flash_active(&self, now: Instant) -> bool {
        self.last_save_at
            .map(|t| now.duration_since(t).as_millis() as u64 <= SAVE_COMMIT_MS)
            .unwrap_or(false)
    }
}

impl Default for QuickEventForm {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3397_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3397_popover_open_is_fast_140ms() {
        assert_eq!(
            POPOVER_OPEN_MS, 140,
            "BL3397: popover must open at fast (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3397_save_commit_is_instant_80ms() {
        assert_eq!(
            SAVE_COMMIT_MS, 80,
            "BL3397: save must commit within instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3397_form_appear_is_instant_80ms() {
        assert_eq!(FORM_APPEAR_MS, 80);
    }

    #[test]
    fn bl3397_title_font_is_body_14_20() {
        assert_eq!(TITLE_FONT_SIZE, 14.0);
        assert_eq!(TITLE_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3397_time_slot_font_is_caption_12_16() {
        assert_eq!(TIME_SLOT_FONT_SIZE, 12.0);
        assert_eq!(TIME_SLOT_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3397_save_button_colour_is_accent() {
        assert_eq!(SAVE_BUTTON_COLOUR_TOKEN, "accent");
    }

    #[test]
    fn bl3397_form_bg_is_surface_elevated() {
        assert_eq!(FORM_BG_COLOUR_TOKEN, "surface.elevated");
    }

    // -- QuickEvent -------------------------------------------------------

    #[test]
    fn bl3397_event_creation() {
        let ev = QuickEvent::new("Test", "2026-12-01", "09:00", "10:00");
        assert_eq!(ev.title, "Test");
        assert_eq!(ev.date, "2026-12-01");
        assert_eq!(ev.start_time, "09:00");
        assert_eq!(ev.end_time, "10:00");
    }

    #[test]
    fn bl3397_event_is_valid() {
        let ev = QuickEvent::new("Meeting", "2026-12-01", "14:00", "15:00");
        assert!(ev.is_valid());
    }

    #[test]
    fn bl3397_event_invalid_empty_title() {
        let ev = QuickEvent::new("", "2026-12-01", "14:00", "15:00");
        assert!(!ev.is_valid());
    }

    #[test]
    fn bl3397_event_invalid_whitespace_title() {
        let ev = QuickEvent::new("   ", "2026-12-01", "14:00", "15:00");
        assert!(!ev.is_valid());
    }

    #[test]
    fn bl3397_event_ics_datetime() {
        let ev = QuickEvent::new("Test", "2026-12-01", "09:00", "10:00");
        assert_eq!(ev.start_datetime_ics(), Some("20261201T090000".into()));
        assert_eq!(ev.end_datetime_ics(), Some("20261201T100000".into()));
    }

    #[test]
    fn bl3397_event_ics_invalid_format() {
        let ev = QuickEvent::new("Test", "bad-date", "9am", "10am");
        assert!(ev.start_datetime_ics().is_none());
    }

    // -- QuickEventForm lifecycle -----------------------------------------

    #[test]
    fn bl3397_form_initially_hidden() {
        let form = QuickEventForm::new();
        assert_eq!(form.state, FormState::Hidden);
        assert!(!form.is_visible());
    }

    #[test]
    fn bl3397_form_open() {
        let mut form = QuickEventForm::new();
        let now = Instant::now();
        form.open_form("2026-12-01", now);
        assert!(form.is_visible());
        assert_eq!(form.current_title(), Some(""));
        assert_eq!(form.form_opened_at, Some(now));
    }

    #[test]
    fn bl3397_form_set_title() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        assert!(form.set_title("Team Standup"));
        assert_eq!(form.current_title(), Some("Team Standup"));
    }

    #[test]
    fn bl3397_form_set_title_when_hidden_fails() {
        let mut form = QuickEventForm::new();
        assert!(!form.set_title("Test"));
    }

    #[test]
    fn bl3397_form_set_times() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        assert!(form.set_start_time("14:00"));
        assert!(form.set_end_time("15:30"));
    }

    #[test]
    fn bl3397_form_save_valid_event() {
        let mut form = QuickEventForm::new();
        let now = Instant::now();
        form.open_form("2026-12-01", now);
        form.set_title("Test Event");
        let saved = form.save(now + Duration::from_millis(50));
        assert!(saved.is_some());
        assert_eq!(saved.unwrap().title, "Test Event");
        assert_eq!(form.state, FormState::Saved);
        assert_eq!(form.saved_count(), 1);
    }

    #[test]
    fn bl3397_form_save_invalid_returns_none() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        // Title is empty → invalid.
        let saved = form.save(Instant::now());
        assert!(saved.is_none());
        assert_eq!(form.saved_count(), 0);
    }

    #[test]
    fn bl3397_form_cancel() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        form.set_title("Draft");
        form.cancel();
        assert_eq!(form.state, FormState::Hidden);
        assert!(!form.is_visible());
    }

    #[test]
    fn bl3397_form_default_times() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        if let FormState::Editing { start_time, end_time, .. } = &form.state {
            assert_eq!(start_time, "09:00");
            assert_eq!(end_time, "10:00");
        } else {
            panic!("expected Editing state");
        }
    }

    // -- Animation timing -------------------------------------------------

    #[test]
    fn bl3397_form_animation_active_within_duration() {
        let mut form = QuickEventForm::new();
        let t0 = Instant::now();
        form.open_form("2026-12-01", t0);
        assert!(form.form_animation_active(t0));
        assert!(form.form_animation_active(t0 + Duration::from_millis(79)));
        assert!(!form.form_animation_active(t0 + Duration::from_millis(81)));
    }

    #[test]
    fn bl3397_save_flash_active_within_duration() {
        let mut form = QuickEventForm::new();
        let t0 = Instant::now();
        form.open_form("2026-12-01", t0);
        form.set_title("Test");
        form.save(t0 + Duration::from_millis(100));
        let save_t = t0 + Duration::from_millis(100);
        assert!(form.save_flash_active(save_t));
        assert!(form.save_flash_active(save_t + Duration::from_millis(79)));
        assert!(!form.save_flash_active(save_t + Duration::from_millis(81)));
    }

    // -- Multiple saves ---------------------------------------------------

    #[test]
    fn bl3397_multiple_saves_accumulate() {
        let mut form = QuickEventForm::new();
        let t0 = Instant::now();

        form.open_form("2026-12-01", t0);
        form.set_title("Event 1");
        form.save(t0 + Duration::from_millis(50));

        form.open_form("2026-12-02", t0 + Duration::from_millis(200));
        form.set_title("Event 2");
        form.save(t0 + Duration::from_millis(250));

        assert_eq!(form.saved_count(), 2);
        assert_eq!(form.saved_events[0].title, "Event 1");
        assert_eq!(form.saved_events[1].title, "Event 2");
    }

    // -- Full workflow: open popover, create event, verify ----------------

    #[test]
    fn bl3397_full_workflow_create_event_from_popover() {
        let mut form = QuickEventForm::new();
        let t0 = Instant::now();

        // Step 1: Open date popover (simulated by opening form).
        form.open_form("2026-12-01", t0);
        assert!(form.is_visible(), "BL3397: form must be visible after opening");

        // Step 2: Type event title.
        form.set_title("Test");
        assert_eq!(form.current_title(), Some("Test"));

        // Step 3: Save the event.
        let save_time = t0 + Duration::from_millis(50);
        let saved = form.save(save_time);
        assert!(saved.is_some(), "BL3397: save must succeed for valid event");
        assert_eq!(saved.unwrap().title, "Test");
        assert_eq!(saved.unwrap().date, "2026-12-01");

        // Step 4: Verify save flash is active.
        assert!(
            form.save_flash_active(save_time),
            "BL3397: save flash must be visible immediately after save"
        );

        // Step 5: Verify event is stored for Calendar app to pick up.
        assert_eq!(form.saved_count(), 1);
        let ev = &form.saved_events[0];
        assert!(ev.is_valid());
        assert_eq!(ev.start_datetime_ics(), Some("20261201T090000".into()));
    }

    // -- Full workflow: cancel editing ------------------------------------

    #[test]
    fn bl3397_full_workflow_cancel_does_not_save() {
        let mut form = QuickEventForm::new();
        form.open_form("2026-12-01", Instant::now());
        form.set_title("Cancelled Event");
        form.cancel();
        assert_eq!(form.saved_count(), 0);
        assert!(!form.is_visible());
    }

    // -- Full workflow: event appears in correct time slot ----------------

    #[test]
    fn bl3397_full_workflow_event_time_slot_correct() {
        let mut form = QuickEventForm::new();
        let t0 = Instant::now();
        form.open_form("2026-12-15", t0);
        form.set_title("Afternoon Meeting");
        form.set_start_time("14:00");
        form.set_end_time("15:30");
        let saved = form.save(t0 + Duration::from_millis(30)).unwrap();

        assert_eq!(saved.date, "2026-12-15");
        assert_eq!(saved.start_time, "14:00");
        assert_eq!(saved.end_time, "15:30");
        assert_eq!(saved.start_datetime_ics(), Some("20261215T140000".into()));
        assert_eq!(saved.end_datetime_ics(), Some("20261215T153000".into()));
    }
}