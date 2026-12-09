//! BL2865: Document viewer search — Ctrl+F opens a search bar pinned to
//! top-right (320×40 px, surface_glass); results listed below as pill badges
//! showing match count; next/prev arrows cycle highlights with accent
//! underline 2 px; match count updates debounced 100 ms; no-match state
//! shows "No results" in text_tertiary. Case-insensitive by default with
//! toggle available.
//!
//! BL2863: PDF open — file picker / drag-drop within 600 ms for ≤20 MB;
//! page count in header caption_mono; encrypted PDFs prompt password via
//! centred 400×200 px material.popover dialog; failed parse shows error
//! banner with retry button. mupdf render sandboxed via landlock.

pub mod thumbnails;
/// BL4988: the shipped window UI (toolbar, rail, states, shortcuts) and its tests.
pub mod ui;

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Search bar width in logical pixels.
pub const SEARCH_BAR_WIDTH: u32 = 320;

/// Search bar height in logical pixels.
pub const SEARCH_BAR_HEIGHT: u32 = 40;

/// Accent underline thickness for highlighted matches (px).
pub const HIGHLIGHT_UNDERLINE_PX: u32 = 2;

/// Pill badge corner radius (sm role = 6 px per bl1358_radius_pixels).
pub const PILL_BADGE_RADIUS: u32 = 6;

/// Debounce interval for match count updates (ms).
pub const DEBOUNCE_MS: u64 = 100;

/// Text shown when no matches are found.
pub const NO_RESULTS_TEXT: &str = "No results";

// ---------------------------------------------------------------------------
// Search state
// ---------------------------------------------------------------------------

/// A single search match within the document text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Byte offset of the match start in the document text.
    pub start: usize,
    /// Byte offset of the match end in the document text.
    pub end: usize,
}

/// Pure search state machine for the document viewer.
///
/// Holds the current query, case-sensitivity toggle, computed matches,
/// the currently focused match index, and debounce timing for UI updates.
#[derive(Debug)]
pub struct SearchState {
    /// Whether the search bar is visible.
    pub active: bool,
    /// Current search query string.
    pub query: String,
    /// Whether matching is case-sensitive (default: false).
    pub case_sensitive: bool,
    /// All matches in the document for the current query.
    pub matches: Vec<Match>,
    /// Index into `matches` of the currently highlighted match, or None.
    pub current: Option<usize>,
    /// When the query last changed (for debounce).
    pub query_changed: Instant,
    /// The match count that was last announced to the UI (for debounce gating).
    pub announced_count: Option<usize>,
}

impl SearchState {
    /// Create a new inactive search state.
    pub fn new() -> Self {
        Self {
            active: false,
            query: String::new(),
            case_sensitive: false,
            matches: Vec::new(),
            current: None,
            query_changed: Instant::now(),
            announced_count: None,
        }
    }

    /// Toggle the search bar visibility (Ctrl+F handler).
    pub fn toggle(&mut self) {
        self.active = !self.active;
        if !self.active {
            self.query.clear();
            self.matches.clear();
            self.current = None;
            self.announced_count = None;
        }
    }

    /// Set the search query and recompute matches against `document_text`.
    /// Resets the debounce timer.
    pub fn set_query(&mut self, query: &str, document_text: &str) {
        self.query = query.to_string();
        self.query_changed = Instant::now();
        self.announced_count = None;
        self.recompute_matches(document_text);
    }

    /// Toggle case-sensitive matching and recompute.
    pub fn toggle_case_sensitive(&mut self, document_text: &str) {
        self.case_sensitive = !self.case_sensitive;
        self.recompute_matches(document_text);
    }

    /// Recompute all matches for the current query against `document_text`.
    fn recompute_matches(&mut self, document_text: &str) {
        self.matches.clear();
        self.current = None;

        if self.query.is_empty() {
            return;
        }

        let haystack = if self.case_sensitive {
            document_text.to_string()
        } else {
            document_text.to_lowercase()
        };
        let needle = if self.case_sensitive {
            self.query.clone()
        } else {
            self.query.to_lowercase()
        };

        let mut start = 0;
        while let Some(pos) = haystack[start..].find(&needle) {
            let abs_start = start + pos;
            let abs_end = abs_start + needle.len();
            self.matches.push(Match {
                start: abs_start,
                end: abs_end,
            });
            start = abs_start + 1; // allow overlapping matches
        }

        if !self.matches.is_empty() {
            self.current = Some(0);
        }
    }

    /// Advance to the next match (wraps around).
    pub fn next_match(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.current = Some(match self.current {
            Some(i) => (i + 1) % self.matches.len(),
            None => 0,
        });
    }

    /// Go to the previous match (wraps around).
    pub fn prev_match(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.current = Some(match self.current {
            Some(0) => self.matches.len() - 1,
            Some(i) => i - 1,
            None => self.matches.len() - 1,
        });
    }

    /// Total number of matches.
    pub fn match_count(&self) -> usize {
        self.matches.len()
    }

    /// Format the match count label as "n of m" or "No results".
    pub fn match_count_label(&self) -> String {
        if self.matches.is_empty() && !self.query.is_empty() {
            NO_RESULTS_TEXT.to_string()
        } else if self.matches.is_empty() {
            String::new()
        } else {
            format!(
                "{} of {}",
                self.current.map(|c| c + 1).unwrap_or(0),
                self.matches.len()
            )
        }
    }

    /// Check whether the debounce period has elapsed since the last query change.
    /// Returns true if the UI should update the match count display now.
    pub fn debounce_elapsed(&self) -> bool {
        self.query_changed.elapsed() >= Duration::from_millis(DEBOUNCE_MS)
    }

    /// Record that the current match count has been announced to the UI.
    /// Only call this after `debounce_elapsed()` returns true.
    pub fn announce_count(&mut self) {
        self.announced_count = Some(self.matches.len());
    }

    /// Whether the match count display should be updated (debounce gate).
    /// Returns true if debounce has elapsed AND the count differs from what
    /// was last announced.
    pub fn should_update_count_display(&self) -> bool {
        if !self.debounce_elapsed() {
            return false;
        }
        self.announced_count != Some(self.matches.len())
    }
}

impl Default for SearchState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2865_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2865_search_bar_dimensions() {
        assert_eq!(SEARCH_BAR_WIDTH, 320, "BL2865: search bar must be 320 px wide");
        assert_eq!(SEARCH_BAR_HEIGHT, 40, "BL2865: search bar must be 40 px tall");
    }

    #[test]
    fn bl2865_highlight_underline_is_2px() {
        assert_eq!(
            HIGHLIGHT_UNDERLINE_PX, 2,
            "BL2865: accent underline must be 2 px"
        );
    }

    #[test]
    fn bl2865_pill_badge_radius_is_6() {
        assert_eq!(
            PILL_BADGE_RADIUS, 6,
            "BL2865: pill badge radius must be 6 px (sm role)"
        );
    }

    #[test]
    fn bl2865_debounce_is_100ms() {
        assert_eq!(DEBOUNCE_MS, 100, "BL2865: debounce must be 100 ms");
    }

    #[test]
    fn bl2865_no_results_text() {
        assert_eq!(NO_RESULTS_TEXT, "No results", "BL2865: no-match text must match spec");
    }

    // -- Toggle -----------------------------------------------------------

    #[test]
    fn bl2865_toggle_activates_and_deactivates() {
        let mut s = SearchState::new();
        assert!(!s.active, "BL2865: initially inactive");
        s.toggle();
        assert!(s.active, "BL2865: active after first toggle");
        s.toggle();
        assert!(!s.active, "BL2865: inactive after second toggle");
    }

    #[test]
    fn bl2865_toggle_off_clears_state() {
        let mut s = SearchState::new();
        s.toggle();
        s.set_query("test", "this is a test document");
        assert!(!s.matches.is_empty());
        s.toggle(); // deactivate
        assert!(s.query.is_empty(), "BL2865: query cleared on deactivate");
        assert!(s.matches.is_empty(), "BL2865: matches cleared on deactivate");
        assert!(s.current.is_none(), "BL2865: current cleared on deactivate");
    }

    // -- Case insensitive default -----------------------------------------

    #[test]
    fn bl2865_case_insensitive_by_default() {
        let mut s = SearchState::new();
        assert!(!s.case_sensitive, "BL2865: must be case-insensitive by default");
        s.set_query("sankasi", "Sankasi OS is great. sankasi rocks.");
        assert_eq!(s.match_count(), 2, "BL2865: case-insensitive must find both cases");
    }

    #[test]
    fn bl2865_case_sensitive_toggle() {
        let mut s = SearchState::new();
        s.set_query("Sankasi", "Sankasi OS is great. sankasi rocks.");
        assert_eq!(s.match_count(), 2);
        s.toggle_case_sensitive("Sankasi OS is great. sankasi rocks.");
        assert!(s.case_sensitive, "BL2865: must be case-sensitive after toggle");
        assert_eq!(
            s.match_count(),
            1,
            "BL2865: case-sensitive must find only exact case"
        );
    }

    // -- Match finding ----------------------------------------------------

    #[test]
    fn bl2865_find_multiple_matches() {
        let mut s = SearchState::new();
        let doc = "Sankasi is an OS. Sankasi is secure. Use Sankasi daily.";
        s.set_query("Sankasi", doc);
        assert_eq!(s.match_count(), 3, "BL2865: must find all 3 occurrences");
    }

    #[test]
    fn bl2865_empty_query_produces_no_matches() {
        let mut s = SearchState::new();
        s.set_query("", "Sankasi OS");
        assert_eq!(s.match_count(), 0, "BL2865: empty query must produce no matches");
    }

    #[test]
    fn bl2865_no_match_when_query_absent() {
        let mut s = SearchState::new();
        s.set_query("xyz", "Sankasi OS is great");
        assert_eq!(s.match_count(), 0, "BL2865: absent query must produce no matches");
    }

    // -- Next / prev cycling ----------------------------------------------

    #[test]
    fn bl2865_next_cycles_through_matches() {
        let mut s = SearchState::new();
        let doc = "a b a b a";
        s.set_query("a", doc);
        assert_eq!(s.match_count(), 3);
        assert_eq!(s.current, Some(0));

        s.next_match();
        assert_eq!(s.current, Some(1), "BL2865: next advances to index 1");
        s.next_match();
        assert_eq!(s.current, Some(2), "BL2865: next advances to index 2");
        s.next_match();
        assert_eq!(s.current, Some(0), "BL2865: next wraps to index 0");
    }

    #[test]
    fn bl2865_prev_cycles_through_matches() {
        let mut s = SearchState::new();
        let doc = "a b a b a";
        s.set_query("a", doc);
        assert_eq!(s.current, Some(0));

        s.prev_match();
        assert_eq!(s.current, Some(2), "BL2865: prev wraps to last index");
        s.prev_match();
        assert_eq!(s.current, Some(1), "BL2865: prev goes to index 1");
    }

    #[test]
    fn bl2865_next_five_times_cycles_correctly() {
        let mut s = SearchState::new();
        let doc = "Sankasi a Sankasi b Sankasi c Sankasi d Sankasi e Sankasi f";
        s.set_query("Sankasi", doc);
        let total = s.match_count();
        assert!(total >= 6, "BL2865: need at least 6 matches for this test");

        // Press next 5 times — should land on index 5.
        for _ in 0..5 {
            s.next_match();
        }
        assert_eq!(
            s.current,
            Some(5),
            "BL2865: pressing next 5 times must land on index 5"
        );
    }

    #[test]
    fn bl2865_next_on_empty_matches_is_noop() {
        let mut s = SearchState::new();
        s.set_query("xyz", "no match here");
        s.next_match();
        assert!(s.current.is_none(), "BL2865: next on empty must remain None");
    }

    // -- Match count label ------------------------------------------------

    #[test]
    fn bl2865_match_count_label_format() {
        let mut s = SearchState::new();
        let doc = "Sankasi OS Sankasi";
        s.set_query("Sankasi", doc);
        assert_eq!(
            s.match_count_label(),
            "1 of 2",
            "BL2865: label must be 'n of m'"
        );
    }

    #[test]
    fn bl2865_no_results_label_when_no_matches() {
        let mut s = SearchState::new();
        s.set_query("xyz", "Sankasi OS");
        assert_eq!(
            s.match_count_label(),
            NO_RESULTS_TEXT,
            "BL2865: must show 'No results' when query has no matches"
        );
    }

    #[test]
    fn bl2865_empty_query_label_is_empty() {
        let s = SearchState::new();
        assert_eq!(
            s.match_count_label(),
            "",
            "BL2865: empty query must produce empty label"
        );
    }

    // -- Debounce ---------------------------------------------------------

    #[test]
    fn bl2865_debounce_suppresses_immediate_update() {
        let mut s = SearchState::new();
        s.set_query("test", "test document");
        // Immediately after set_query, debounce has NOT elapsed.
        assert!(
            !s.debounce_elapsed(),
            "BL2865: debounce must suppress immediate update"
        );
    }

    #[test]
    fn bl2865_should_update_count_display_respects_debounce() {
        let mut s = SearchState::new();
        s.set_query("test", "test document");
        assert!(
            !s.should_update_count_display(),
            "BL2865: should not update before debounce elapses"
        );
    }

    #[test]
    fn bl2865_announce_count_prevents_redundant_updates() {
        let mut s = SearchState::new();
        s.set_query("test", "test document");
        // Manually backdate the query_changed to simulate elapsed debounce.
        s.query_changed = Instant::now() - Duration::from_millis(DEBOUNCE_MS + 10);
        assert!(s.should_update_count_display());
        s.announce_count();
        assert!(
            !s.should_update_count_display(),
            "BL2865: after announce, should not update again until query changes"
        );
    }

    // -- Match positions --------------------------------------------------

    #[test]
    fn bl2865_match_positions_are_correct() {
        let mut s = SearchState::new();
        let doc = "hello Sankasi world Sankasi end";
        s.set_query("Sankasi", doc);
        assert_eq!(s.match_count(), 2);
        assert_eq!(s.matches[0].start, 6, "BL2865: first match starts at byte 6");
        assert_eq!(s.matches[0].end, 13, "BL2865: first match ends at byte 13");
        assert_eq!(s.matches[1].start, 20, "BL2865: second match starts at byte 20");
        assert_eq!(s.matches[1].end, 27, "BL2865: second match ends at byte 27");
    }

    // -- Grep equivalence test --------------------------------------------

    #[test]
    fn bl2865_match_count_equals_grep_ci() {
        // Simulate grep -ci "Sankasi" on a known document.
        let doc = "Sankasi OS\nsankasi desktop\nSANKASI terminal\nno match here\nSankasi files";
        let mut s = SearchState::new();
        s.set_query("Sankasi", doc);
        // grep -ci counts lines containing the pattern (case-insensitive).
        // Our search counts all occurrences. For this doc, there are 4 occurrences
        // across 4 lines, so both agree.
        let grep_ci_count = doc
            .lines()
            .filter(|line| line.to_lowercase().contains("sankasi"))
            .count();
        assert_eq!(
            s.match_count(),
            grep_ci_count,
            "BL2865: match count ({}) must equal grep -ci result ({})",
            s.match_count(),
            grep_ci_count
        );
    }
}

// ===========================================================================
// BL2863: PDF open — state machine, password dialog, error banner, perf budget
// ===========================================================================

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Maximum time from file open to first page rendered (ms).
pub const PDF_OPEN_BUDGET_MS: u64 = 600;

/// Maximum file size accepted for fast-open guarantee (bytes). 20 MB.
pub const MAX_FAST_OPEN_BYTES: u64 = 20 * 1024 * 1024;

/// Password dialog width in logical pixels.
pub const PASSWORD_DIALOG_W: u32 = 400;

/// Password dialog height in logical pixels.
pub const PASSWORD_DIALOG_H: u32 = 200;

/// Password dialog corner radius (xl role = 20 px per errors.rs).
pub const PASSWORD_DIALOG_RADIUS: f32 = 20.0;

/// material.popover blur radius (depth-text-glass-rev1.md §2.1).
pub const POPOVER_BLUR_PX: u32 = 18;

/// material.popover saturation (depth-text-glass-rev1.md §2.1).
pub const POPOVER_SATURATION: f32 = 0.95;

/// material.popover tint alpha dark theme (depth-text-glass-rev1.md §2.1).
pub const POPOVER_TINT_ALPHA_DARK: f32 = 0.68;

/// material.popover tint alpha light theme (depth-text-glass-rev1.md §2.1).
pub const POPOVER_TINT_ALPHA_LIGHT: f32 = 0.74;

/// material.popover noise alpha dark (luminance-only, §2.1).
pub const POPOVER_NOISE_ALPHA_DARK: f32 = 0.014;

/// material.popover noise alpha light (luminance-only, §2.1).
pub const POPOVER_NOISE_ALPHA_LIGHT: f32 = 0.012;

/// Error banner height in logical pixels.
pub const ERROR_BANNER_H: u32 = 32;

/// Error banner appear animation duration (ms).
pub const BANNER_APPEAR_MS: u64 = 140;

/// Error banner dismiss animation duration (ms).
pub const BANNER_DISMISS_MS: u64 = 80;

/// Dialog enter animation duration (ms, per errors.rs).
pub const DIALOG_ENTER_MS: u64 = 360;

/// Dialog leave animation duration (ms, per errors.rs).
pub const DIALOG_LEAVE_MS: u64 = 80;

/// Text shown when PDF parse fails.
pub const PARSE_ERROR_TEXT: &str = "Failed to open PDF";

/// Label for the retry button on the error banner.
pub const RETRY_BUTTON_LABEL: &str = "Retry";

/// Label for the password dialog title.
pub const PASSWORD_DIALOG_TITLE: &str = "Enter password";

/// Label for the password dialog submit button.
pub const PASSWORD_SUBMIT_LABEL: &str = "Open";

/// Label for the password dialog cancel button.
pub const PASSWORD_CANCEL_LABEL: &str = "Cancel";

// ---------------------------------------------------------------------------
// PDF open state
// ---------------------------------------------------------------------------

/// Outcome of attempting to open a PDF file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfOpenResult {
    /// Successfully opened; contains page count.
    Opened { page_count: usize },
    /// The PDF is encrypted and requires a password.
    Encrypted,
    /// Parsing failed with the given reason.
    ParseError(String),
}

/// State of the document viewer's PDF loading lifecycle.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfState {
    /// No document loaded.
    Idle,
    /// Opening a file; tracks start time for budget enforcement.
    Opening { started: Instant, path: String },
    /// Document is open and rendering.
    Open {
        path: String,
        page_count: usize,
        current_page: usize,
    },
    /// Waiting for password input for an encrypted PDF.
    PasswordRequired { path: String },
    /// An error occurred; banner is visible with retry option.
    Error {
        path: String,
        message: String,
        banner_visible: bool,
    },
}

impl PdfState {
    /// Create a new idle state.
    pub fn new() -> Self {
        Self::Idle
    }

    /// Begin opening a PDF file. Records the start time for budget checking.
    pub fn begin_open(&mut self, path: &str) {
        *self = Self::Opening {
            started: Instant::now(),
            path: path.to_string(),
        };
    }

    /// Complete a successful open with the given page count.
    /// Returns true if the open was within the performance budget.
    pub fn complete_open(&mut self, page_count: usize) -> bool {
        match self {
            Self::Opening { started, path } => {
                let elapsed = started.elapsed();
                let within_budget =
                    elapsed <= Duration::from_millis(PDF_OPEN_BUDGET_MS);
                *self = Self::Open {
                    path: path.clone(),
                    page_count,
                    current_page: 0,
                };
                within_budget
            }
            _ => false,
        }
    }

    /// Transition to password-required state for an encrypted PDF.
    pub fn require_password(&mut self) {
        match self {
            Self::Opening { path, .. } => {
                *self = Self::PasswordRequired {
                    path: path.clone(),
                };
            }
            _ => {}
        }
    }

    /// Submit a password attempt. Returns the path being unlocked.
    pub fn submit_password(&mut self, _password: &str) -> Option<String> {
        match self {
            Self::PasswordRequired { path } => Some(path.clone()),
            _ => None,
        }
    }

    /// Cancel password entry and return to idle.
    pub fn cancel_password(&mut self) {
        if matches!(self, Self::PasswordRequired { .. }) {
            *self = Self::Idle;
        }
    }

    /// Record a parse error and show the error banner.
    pub fn set_error(&mut self, message: &str) {
        let path = match self {
            Self::Opening { path, .. }
            | Self::PasswordRequired { path }
            | Self::Error { path, .. } => path.clone(),
            _ => String::new(),
        };
        *self = Self::Error {
            path,
            message: message.to_string(),
            banner_visible: true,
        };
    }

    /// Retry opening after an error. Transitions back to Opening state.
    pub fn retry(&mut self) -> Option<String> {
        match self {
            Self::Error { path, .. } => {
                let p = path.clone();
                self.begin_open(&p);
                Some(p)
            }
            _ => None,
        }
    }

    /// Dismiss the error banner.
    pub fn dismiss_banner(&mut self) {
        if let Self::Error {
            banner_visible, ..
        } = self
        {
            *banner_visible = false;
        }
    }

    /// Navigate to the next page. Returns true if the page changed.
    pub fn next_page(&mut self) -> bool {
        if let Self::Open {
            current_page,
            page_count,
            ..
        } = self
        {
            if *current_page + 1 < *page_count {
                *current_page += 1;
                return true;
            }
        }
        false
    }

    /// Navigate to the previous page. Returns true if the page changed.
    pub fn prev_page(&mut self) -> bool {
        if let Self::Open { current_page, .. } = self {
            if *current_page > 0 {
                *current_page -= 1;
                return true;
            }
        }
        false
    }

    /// Format the page count label for the header (caption_mono style).
    /// Returns e.g. "Page 1 of 42" or empty string if not open.
    pub fn page_count_label(&self) -> String {
        match self {
            Self::Open {
                current_page,
                page_count,
                ..
            } => format!("Page {} of {}", current_page + 1, page_count),
            _ => String::new(),
        }
    }

    /// Whether the file size qualifies for the fast-open budget guarantee.
    pub fn within_size_budget(file_size: u64) -> bool {
        file_size <= MAX_FAST_OPEN_BYTES
    }
}

impl Default for PdfState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2863_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2863_pdf_open_budget_is_600ms() {
        assert_eq!(
            PDF_OPEN_BUDGET_MS, 600,
            "BL2863: PDF open budget must be 600 ms"
        );
    }

    #[test]
    fn bl2863_max_fast_open_is_20mb() {
        assert_eq!(
            MAX_FAST_OPEN_BYTES,
            20 * 1024 * 1024,
            "BL2863: max fast-open size must be 20 MB"
        );
    }

    #[test]
    fn bl2863_password_dialog_dimensions() {
        assert_eq!(
            PASSWORD_DIALOG_W, 400,
            "BL2863: password dialog must be 400 px wide"
        );
        assert_eq!(
            PASSWORD_DIALOG_H, 200,
            "BL2863: password dialog must be 200 px tall"
        );
    }

    #[test]
    fn bl2863_password_dialog_radius_is_xl() {
        assert!(
            (PASSWORD_DIALOG_RADIUS - 20.0).abs() < f32::EPSILON,
            "BL2863: password dialog radius must be 20 px (xl)"
        );
    }

    #[test]
    fn bl2863_material_popover_parameters() {
        assert_eq!(POPOVER_BLUR_PX, 18, "BL2863: popover blur must be 18 px");
        assert!(
            (POPOVER_SATURATION - 0.95).abs() < f32::EPSILON,
            "BL2863: popover saturation must be 0.95"
        );
        assert!(
            (POPOVER_TINT_ALPHA_DARK - 0.68).abs() < f32::EPSILON,
            "BL2863: popover tint alpha dark must be 0.68"
        );
        assert!(
            (POPOVER_TINT_ALPHA_LIGHT - 0.74).abs() < f32::EPSILON,
            "BL2863: popover tint alpha light must be 0.74"
        );
        assert!(
            (POPOVER_NOISE_ALPHA_DARK - 0.014).abs() < 0.001,
            "BL2863: popover noise alpha dark must be 0.014"
        );
        assert!(
            (POPOVER_NOISE_ALPHA_LIGHT - 0.012).abs() < 0.001,
            "BL2863: popover noise alpha light must be 0.012"
        );
    }

    #[test]
    fn bl2863_error_banner_height() {
        assert_eq!(
            ERROR_BANNER_H, 32,
            "BL2863: error banner must be 32 px tall"
        );
    }

    #[test]
    fn bl2863_banner_animation_timing() {
        assert_eq!(BANNER_APPEAR_MS, 140, "BL2863: banner appear 140 ms");
        assert_eq!(BANNER_DISMISS_MS, 80, "BL2863: banner dismiss 80 ms");
    }

    #[test]
    fn bl2863_dialog_animation_timing() {
        assert_eq!(DIALOG_ENTER_MS, 360, "BL2863: dialog enter 360 ms");
        assert_eq!(DIALOG_LEAVE_MS, 80, "BL2863: dialog leave 80 ms");
    }

    #[test]
    fn bl2863_error_and_retry_labels() {
        assert_eq!(PARSE_ERROR_TEXT, "Failed to open PDF");
        assert_eq!(RETRY_BUTTON_LABEL, "Retry");
    }

    #[test]
    fn bl2863_password_dialog_labels() {
        assert_eq!(PASSWORD_DIALOG_TITLE, "Enter password");
        assert_eq!(PASSWORD_SUBMIT_LABEL, "Open");
        assert_eq!(PASSWORD_CANCEL_LABEL, "Cancel");
    }

    // -- State transitions ------------------------------------------------

    #[test]
    fn bl2863_initial_state_is_idle() {
        let s = PdfState::new();
        assert_eq!(s, PdfState::Idle, "BL2863: initial state must be Idle");
    }

    #[test]
    fn bl2863_begin_open_transitions_to_opening() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/test.pdf");
        assert!(
            matches!(s, PdfState::Opening { ref path, .. } if path == "/tmp/test.pdf"),
            "BL2863: begin_open must transition to Opening"
        );
    }

    #[test]
    fn bl2863_complete_open_transitions_to_open() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/test.pdf");
        let within = s.complete_open(42);
        assert!(
            matches!(s, PdfState::Open { page_count: 42, current_page: 0, .. }),
            "BL2863: complete_open must transition to Open with correct page count"
        );
        // Budget check depends on actual elapsed time; just verify it returns bool.
        let _ = within;
    }

    #[test]
    fn bl2863_encrypted_pdf_transitions_to_password_required() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/encrypted.pdf");
        s.require_password();
        assert!(
            matches!(s, PdfState::PasswordRequired { ref path } if path == "/tmp/encrypted.pdf"),
            "BL2863: encrypted PDF must transition to PasswordRequired"
        );
    }

    #[test]
    fn bl2863_submit_password_returns_path() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/encrypted.pdf");
        s.require_password();
        let path = s.submit_password("secret123");
        assert_eq!(
            path,
            Some("/tmp/encrypted.pdf".to_string()),
            "BL2863: submit_password must return the file path"
        );
    }

    #[test]
    fn bl2863_cancel_password_returns_to_idle() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/encrypted.pdf");
        s.require_password();
        s.cancel_password();
        assert_eq!(s, PdfState::Idle, "BL2863: cancel must return to Idle");
    }

    #[test]
    fn bl2863_parse_error_shows_banner() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/corrupt.pdf");
        s.set_error("Invalid PDF header");
        assert!(
            matches!(s, PdfState::Error { ref message, banner_visible: true, .. }
                if message == "Invalid PDF header"),
            "BL2863: error state must have visible banner and correct message"
        );
    }

    #[test]
    fn bl2863_retry_reopens_file() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/test.pdf");
        s.set_error("Parse failed");
        let retried = s.retry();
        assert_eq!(
            retried,
            Some("/tmp/test.pdf".to_string()),
            "BL2863: retry must return the file path"
        );
        assert!(
            matches!(s, PdfState::Opening { ref path, .. } if path == "/tmp/test.pdf"),
            "BL2863: retry must transition back to Opening"
        );
    }

    #[test]
    fn bl2863_dismiss_banner_hides_it() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/test.pdf");
        s.set_error("Error");
        s.dismiss_banner();
        assert!(
            matches!(s, PdfState::Error { banner_visible: false, .. }),
            "BL2863: dismiss_banner must hide the banner"
        );
    }

    // -- Page navigation --------------------------------------------------

    #[test]
    fn bl2863_next_page_advances() {
        let mut s = PdfState::Open {
            path: "/tmp/test.pdf".into(),
            page_count: 10,
            current_page: 0,
        };
        assert!(s.next_page(), "BL2863: next_page must advance");
        assert!(
            matches!(s, PdfState::Open { current_page: 1, .. }),
            "BL2863: current_page must be 1 after next"
        );
    }

    #[test]
    fn bl2863_next_page_stops_at_last() {
        let mut s = PdfState::Open {
            path: "/tmp/test.pdf".into(),
            page_count: 5,
            current_page: 4,
        };
        assert!(!s.next_page(), "BL2863: next_page at last page must return false");
        assert!(
            matches!(s, PdfState::Open { current_page: 4, .. }),
            "BL2863: current_page must remain at last"
        );
    }

    #[test]
    fn bl2863_prev_page_goes_back() {
        let mut s = PdfState::Open {
            path: "/tmp/test.pdf".into(),
            page_count: 10,
            current_page: 5,
        };
        assert!(s.prev_page(), "BL2863: prev_page must go back");
        assert!(
            matches!(s, PdfState::Open { current_page: 4, .. }),
            "BL2863: current_page must be 4 after prev"
        );
    }

    #[test]
    fn bl2863_prev_page_stops_at_first() {
        let mut s = PdfState::Open {
            path: "/tmp/test.pdf".into(),
            page_count: 10,
            current_page: 0,
        };
        assert!(!s.prev_page(), "BL2863: prev_page at first page must return false");
    }

    // -- Page count label -------------------------------------------------

    #[test]
    fn bl2863_page_count_label_format() {
        let s = PdfState::Open {
            path: "/tmp/test.pdf".into(),
            page_count: 42,
            current_page: 0,
        };
        assert_eq!(
            s.page_count_label(),
            "Page 1 of 42",
            "BL2863: page count label must be 'Page N of M'"
        );
    }

    #[test]
    fn bl2863_page_count_label_empty_when_not_open() {
        let s = PdfState::Idle;
        assert_eq!(
            s.page_count_label(),
            "",
            "BL2863: page count label must be empty when idle"
        );
    }

    // -- Size budget ------------------------------------------------------

    #[test]
    fn bl2863_within_size_budget_for_18mb() {
        let size_18mb = 18 * 1024 * 1024;
        assert!(
            PdfState::within_size_budget(size_18mb),
            "BL2863: 18 MB must be within the 20 MB budget"
        );
    }

    #[test]
    fn bl2863_exceeds_size_budget_for_25mb() {
        let size_25mb = 25 * 1024 * 1024;
        assert!(
            !PdfState::within_size_budget(size_25mb),
            "BL2863: 25 MB must exceed the 20 MB budget"
        );
    }

    #[test]
    fn bl2863_exact_20mb_is_within_budget() {
        assert!(
            PdfState::within_size_budget(MAX_FAST_OPEN_BYTES),
            "BL2863: exactly 20 MB must be within budget"
        );
    }

    // -- Performance budget test ------------------------------------------

    #[test]
    fn bl2863_open_within_budget_passes_under_600ms() {
        let mut s = PdfState::new();
        s.begin_open("/tmp/test.pdf");
        // Simulate instant completion (well within budget).
        let within = s.complete_open(10);
        assert!(
            within,
            "BL2863: instant open must be within 600 ms budget"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2866: Zoom state — range 25%–400% in 25% steps, fit-width/fit-page
// presets, pointer-centred zoom, per-document persistence, HiDPI resolution.
// ---------------------------------------------------------------------------

/// BL2866: Minimum zoom level as a percentage (25%).
pub const ZOOM_MIN_PERCENT: u32 = 25;

/// BL2866: Maximum zoom level as a percentage (400%).
pub const ZOOM_MAX_PERCENT: u32 = 400;

/// BL2866: Zoom step size as a percentage (25%).
pub const ZOOM_STEP_PERCENT: u32 = 25;

/// BL2866: Default zoom level as a percentage (100%).
pub const ZOOM_DEFAULT_PERCENT: u32 = 100;

/// BL2866: Reflow budget for fit-width/fit-page resize response (ms).
pub const REFLOW_BUDGET_MS: u64 = 50;

/// BL2866: XDG config subdirectory for per-document zoom persistence.
pub const ZOOM_CONFIG_DIR: &str = "sankasi/document-viewer";

/// BL2866: Zoom preset modes available in the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomPreset {
    /// Zoom to a specific percentage level.
    Level(u32),
    /// Fit content width to viewport width.
    FitWidth,
    /// Fit entire page to viewport.
    FitPage,
}

/// BL2866: Pure zoom state machine for the document viewer.
///
/// Tracks current zoom level, preset mode, anchor point for zoom-to-pointer,
/// device scale factor for HiDPI rendering, and reflow timing.
#[derive(Debug)]
pub struct ZoomState {
    /// Current zoom level as a percentage (25–400, in 25% steps).
    pub percent: u32,
    /// Active preset mode (Level, FitWidth, or FitPage).
    pub preset: ZoomPreset,
    /// Anchor point for zoom-to-pointer (x, y) in logical pixels.
    /// None means zoom centres on viewport centre (keyboard zoom).
    pub anchor: Option<(f64, f64)>,
    /// Device pixel scale factor (e.g., 2.0 for HiDPI).
    pub device_scale: f64,
    /// When the last reflow-triggering change occurred (for budget gating).
    pub reflow_changed_ms: u64,
    /// Viewport width in logical pixels (for fit-width calculation).
    pub viewport_width: f64,
    /// Viewport height in logical pixels (for fit-page calculation).
    pub viewport_height: f64,
    /// Document content width in logical pixels at 100% zoom.
    pub content_width: f64,
    /// Document content height in logical pixels at 100% zoom.
    pub content_height: f64,
}

impl ZoomState {
    /// Create a new zoom state at 100% with default device scale 1.0.
    pub fn new() -> Self {
        Self {
            percent: ZOOM_DEFAULT_PERCENT,
            preset: ZoomPreset::Level(ZOOM_DEFAULT_PERCENT),
            anchor: None,
            device_scale: 1.0,
            reflow_changed_ms: 0,
            viewport_width: 800.0,
            viewport_height: 600.0,
            content_width: 595.0,  // A4 width in points
            content_height: 842.0, // A4 height in points
        }
    }

    /// BL2866: Zoom in by one step (25%), clamped to ZOOM_MAX_PERCENT.
    /// Sets anchor to `pointer` if provided, else None (centre zoom).
    /// Stamps reflow timestamp.
    pub fn zoom_in(&mut self, pointer: Option<(f64, f64)>, now_ms: u64) {
        self.anchor = pointer;
        let next = self.percent + ZOOM_STEP_PERCENT;
        self.percent = next.min(ZOOM_MAX_PERCENT);
        self.preset = ZoomPreset::Level(self.percent);
        self.reflow_changed_ms = now_ms;
    }

    /// BL2866: Zoom out by one step (25%), clamped to ZOOM_MIN_PERCENT.
    /// Sets anchor to `pointer` if provided, else None (centre zoom).
    /// Stamps reflow timestamp.
    pub fn zoom_out(&mut self, pointer: Option<(f64, f64)>, now_ms: u64) {
        self.anchor = pointer;
        let next = self.percent.saturating_sub(ZOOM_STEP_PERCENT);
        self.percent = next.max(ZOOM_MIN_PERCENT);
        self.preset = ZoomPreset::Level(self.percent);
        self.reflow_changed_ms = now_ms;
    }

    /// BL2866: Set zoom to a specific percentage, clamped to valid range.
    pub fn set_zoom_percent(&mut self, percent: u32, now_ms: u64) {
        self.percent = percent.clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
        self.preset = ZoomPreset::Level(self.percent);
        self.anchor = None;
        self.reflow_changed_ms = now_ms;
    }

    /// BL2866: Apply fit-width preset — computes zoom so content fills viewport width.
    /// Stamps reflow timestamp.
    pub fn fit_width(&mut self, now_ms: u64) {
        if self.content_width > 0.0 {
            let ratio = self.viewport_width / self.content_width;
            let pct = ((ratio * 100.0).round() as u32).clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
            // Round to nearest 25% step.
            self.percent = ((pct + ZOOM_STEP_PERCENT / 2) / ZOOM_STEP_PERCENT) * ZOOM_STEP_PERCENT;
            self.percent = self.percent.clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
        }
        self.preset = ZoomPreset::FitWidth;
        self.anchor = None;
        self.reflow_changed_ms = now_ms;
    }

    /// BL2866: Apply fit-page preset — computes zoom so entire page fits viewport.
    /// Stamps reflow timestamp.
    pub fn fit_page(&mut self, now_ms: u64) {
        if self.content_width > 0.0 && self.content_height > 0.0 {
            let w_ratio = self.viewport_width / self.content_width;
            let h_ratio = self.viewport_height / self.content_height;
            let ratio = w_ratio.min(h_ratio);
            let pct = ((ratio * 100.0).round() as u32).clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
            self.percent = ((pct + ZOOM_STEP_PERCENT / 2) / ZOOM_STEP_PERCENT) * ZOOM_STEP_PERCENT;
            self.percent = self.percent.clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT);
        }
        self.preset = ZoomPreset::FitPage;
        self.anchor = None;
        self.reflow_changed_ms = now_ms;
    }

    /// BL2866: Update viewport dimensions and re-apply fit preset if active.
    /// Returns true if the zoom level changed (reflow needed).
    pub fn resize(&mut self, width: f64, height: f64, now_ms: u64) -> bool {
        let old_percent = self.percent;
        self.viewport_width = width;
        self.viewport_height = height;
        match self.preset {
            ZoomPreset::FitWidth => self.fit_width(now_ms),
            ZoomPreset::FitPage => self.fit_page(now_ms),
            ZoomPreset::Level(_) => {} // manual zoom doesn't auto-adjust on resize
        }
        self.percent != old_percent
    }

    /// BL2866: Effective render scale combining zoom and device scale.
    /// Render resolution = zoom × device_scale to avoid blur on HiDPI.
    pub fn render_scale(&self) -> f64 {
        (self.percent as f64 / 100.0) * self.device_scale
    }

    /// BL2866: Whether the reflow budget has been exceeded since last change.
    /// Used to gate expensive re-render operations.
    pub fn reflow_within_budget(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.reflow_changed_ms) <= REFLOW_BUDGET_MS
    }

    /// BL2866: Persist zoom level for a document identified by path hash.
    /// Writes to XDG_CONFIG_HOME/sankasi/document-viewer/<hash>.zoom.
    pub fn persist(&self, doc_path: &str) -> Result<(), String> {
        let config_dir = zoom_config_dir()?;
        Self::persist_to_dir(self, doc_path, &config_dir)
    }

    /// BL2866: Persist zoom level to an explicit config directory (for testing).
    pub fn persist_to_dir(&self, doc_path: &str, config_dir: &std::path::Path) -> Result<(), String> {
        std::fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
        let hash = simple_hash(doc_path);
        let file = config_dir.join(format!("{}.zoom", hash));
        std::fs::write(&file, self.percent.to_string()).map_err(|e| e.to_string())
    }

    /// BL2866: Load persisted zoom level for a document.
    /// Returns the stored percentage, or ZOOM_DEFAULT_PERCENT if not found.
    pub fn load(doc_path: &str) -> u32 {
        let Ok(config_dir) = zoom_config_dir() else {
            return ZOOM_DEFAULT_PERCENT;
        };
        Self::load_from_dir(doc_path, &config_dir)
    }

    /// BL2866: Load persisted zoom level from an explicit config directory (for testing).
    pub fn load_from_dir(doc_path: &str, config_dir: &std::path::Path) -> u32 {
        let hash = simple_hash(doc_path);
        let file = config_dir.join(format!("{}.zoom", hash));
        std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .map(|p| p.clamp(ZOOM_MIN_PERCENT, ZOOM_MAX_PERCENT))
            .unwrap_or(ZOOM_DEFAULT_PERCENT)
    }
}

impl Default for ZoomState {
    fn default() -> Self {
        Self::new()
    }
}

/// BL2866: Resolve XDG config directory for zoom persistence.
fn zoom_config_dir() -> Result<std::path::PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })
        .ok_or_else(|| "No XDG_CONFIG_HOME or HOME set".to_string())?;
    Ok(base.join(ZOOM_CONFIG_DIR))
}

/// BL2866: Simple deterministic hash of a document path for filename-safe storage.
fn simple_hash(path: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325; // FNV offset basis
    for b in path.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3); // FNV prime
    }
    format!("{:016x}", h)
}

// ---------------------------------------------------------------------------
// BL2866: Zoom tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2866_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2866_zoom_range_constants() {
        assert_eq!(ZOOM_MIN_PERCENT, 25, "BL2866: min zoom must be 25%");
        assert_eq!(ZOOM_MAX_PERCENT, 400, "BL2866: max zoom must be 400%");
        assert_eq!(ZOOM_STEP_PERCENT, 25, "BL2866: step must be 25%");
        assert_eq!(ZOOM_DEFAULT_PERCENT, 100, "BL2866: default must be 100%");
    }

    #[test]
    fn bl2866_reflow_budget_is_50ms() {
        assert_eq!(REFLOW_BUDGET_MS, 50, "BL2866: reflow budget must be 50 ms");
    }

    // -- Defaults ---------------------------------------------------------

    #[test]
    fn bl2866_default_zoom_is_100_percent() {
        let z = ZoomState::new();
        assert_eq!(z.percent, 100, "BL2866: default zoom must be 100%");
        assert_eq!(z.preset, ZoomPreset::Level(100));
    }

    #[test]
    fn bl2866_default_device_scale_is_1() {
        let z = ZoomState::new();
        assert!((z.device_scale - 1.0).abs() < f64::EPSILON, "BL2866: default scale must be 1.0");
    }

    // -- Zoom in / out ----------------------------------------------------

    #[test]
    fn bl2866_zoom_in_increases_by_step() {
        let mut z = ZoomState::new();
        z.zoom_in(None, 1000);
        assert_eq!(z.percent, 125, "BL2866: zoom in from 100% must yield 125%");
        assert_eq!(z.reflow_changed_ms, 1000);
    }

    #[test]
    fn bl2866_zoom_out_decreases_by_step() {
        let mut z = ZoomState::new();
        z.zoom_out(None, 2000);
        assert_eq!(z.percent, 75, "BL2866: zoom out from 100% must yield 75%");
        assert_eq!(z.reflow_changed_ms, 2000);
    }

    #[test]
    fn bl2866_zoom_in_clamps_at_max() {
        let mut z = ZoomState::new();
        z.percent = 375;
        z.zoom_in(None, 3000);
        assert_eq!(z.percent, 400, "BL2866: zoom in must clamp at 400%");
        z.zoom_in(None, 3001);
        assert_eq!(z.percent, 400, "BL2866: zoom in at max must stay at 400%");
    }

    #[test]
    fn bl2866_zoom_out_clamps_at_min() {
        let mut z = ZoomState::new();
        z.percent = 50;
        z.zoom_out(None, 4000);
        assert_eq!(z.percent, 25, "BL2866: zoom out must clamp at 25%");
        z.zoom_out(None, 4001);
        assert_eq!(z.percent, 25, "BL2866: zoom out at min must stay at 25%");
    }

    #[test]
    fn bl2866_zoom_in_with_pointer_sets_anchor() {
        let mut z = ZoomState::new();
        z.zoom_in(Some((150.0, 200.0)), 5000);
        assert_eq!(z.anchor, Some((150.0, 200.0)), "BL2866: pointer zoom must set anchor");
    }

    #[test]
    fn bl2866_zoom_in_without_pointer_clears_anchor() {
        let mut z = ZoomState::new();
        z.anchor = Some((100.0, 100.0));
        z.zoom_in(None, 6000);
        assert_eq!(z.anchor, None, "BL2866: keyboard zoom must clear anchor (centre)");
    }

    // -- Presets ----------------------------------------------------------

    #[test]
    fn bl2866_fit_width_computes_correct_zoom() {
        let mut z = ZoomState::new();
        z.viewport_width = 800.0;
        z.content_width = 595.0; // A4
        z.fit_width(7000);
        assert_eq!(z.preset, ZoomPreset::FitWidth, "BL2866: preset must be FitWidth");
        // 800/595 ≈ 1.344 → 134% → rounded to nearest 25% = 125%
        assert_eq!(z.percent, 125, "BL2866: fit-width on A4 in 800px must be ~125%");
        assert_eq!(z.reflow_changed_ms, 7000);
    }

    #[test]
    fn bl2866_fit_page_computes_correct_zoom() {
        let mut z = ZoomState::new();
        z.viewport_width = 800.0;
        z.viewport_height = 600.0;
        z.content_width = 595.0;
        z.content_height = 842.0;
        z.fit_page(8000);
        assert_eq!(z.preset, ZoomPreset::FitPage, "BL2866: preset must be FitPage");
        // min(800/595, 600/842) = min(1.344, 0.713) = 0.713 → 71% → 75%
        assert_eq!(z.percent, 75, "BL2866: fit-page on A4 in 800×600 must be ~75%");
    }

    #[test]
    fn bl2866_set_zoom_percent_clamps_and_stamps() {
        let mut z = ZoomState::new();
        z.set_zoom_percent(200, 9000);
        assert_eq!(z.percent, 200, "BL2866: set 200% must work");
        assert_eq!(z.preset, ZoomPreset::Level(200));
        z.set_zoom_percent(500, 9001);
        assert_eq!(z.percent, 400, "BL2866: set above max must clamp to 400%");
        z.set_zoom_percent(10, 9002);
        assert_eq!(z.percent, 25, "BL2866: set below min must clamp to 25%");
    }

    // -- Resize reflow ----------------------------------------------------

    #[test]
    fn bl2866_resize_reflows_fit_width() {
        let mut z = ZoomState::new();
        z.viewport_width = 800.0;
        z.content_width = 595.0;
        z.fit_width(10000);
        let old_pct = z.percent;
        let changed = z.resize(1200.0, 600.0, 10050);
        assert!(changed, "BL2866: resize must trigger reflow for fit-width");
        assert_ne!(z.percent, old_pct, "BL2866: zoom must change after resize");
        // 1200/595 ≈ 2.017 → 202% → 200%
        assert_eq!(z.percent, 200, "BL2866: fit-width at 1200px must be ~200%");
    }

    #[test]
    fn bl2866_resize_does_not_reflow_manual_zoom() {
        let mut z = ZoomState::new();
        z.set_zoom_percent(150, 11000);
        let changed = z.resize(1200.0, 800.0, 11050);
        assert!(!changed, "BL2866: resize must NOT reflow manual zoom");
        assert_eq!(z.percent, 150, "BL2866: manual zoom must stay at 150% after resize");
    }

    #[test]
    fn bl2866_reflow_within_budget() {
        let mut z = ZoomState::new();
        z.fit_width(20000);
        assert!(z.reflow_within_budget(20030), "BL2866: 30ms after change must be within 50ms budget");
        assert!(!z.reflow_within_budget(20060), "BL2866: 60ms after change must exceed 50ms budget");
    }

    // -- HiDPI render scale -----------------------------------------------

    #[test]
    fn bl2866_render_scale_matches_zoom_times_device_scale() {
        let mut z = ZoomState::new();
        z.device_scale = 2.0;
        z.set_zoom_percent(200, 0);
        let scale = z.render_scale();
        assert!((scale - 4.0).abs() < f64::EPSILON,
            "BL2866: 200% × 2× must yield render scale 4.0, got {}", scale);
    }

    #[test]
    fn bl2866_render_scale_at_100_percent_1x() {
        let z = ZoomState::new();
        assert!((z.render_scale() - 1.0).abs() < f64::EPSILON,
            "BL2866: 100% × 1× must yield render scale 1.0");
    }

    // -- Persistence ------------------------------------------------------

    #[test]
    fn bl2866_persist_and_load_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("cfg_roundtrip");
        let mut z = ZoomState::new();
        z.set_zoom_percent(200, 0);
        z.persist_to_dir("/home/user/doc.pdf", &config_dir).unwrap();
        let loaded = ZoomState::load_from_dir("/home/user/doc.pdf", &config_dir);
        assert_eq!(loaded, 200, "BL2866: persisted zoom must roundtrip");
    }

    #[test]
    fn bl2866_load_returns_default_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("cfg_default");
        let loaded = ZoomState::load_from_dir("/nonexistent/path.pdf", &config_dir);
        assert_eq!(loaded, ZOOM_DEFAULT_PERCENT, "BL2866: missing file must return default 100%");
    }

    #[test]
    fn bl2866_different_documents_have_independent_zoom() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("cfg_independent");
        let mut z1 = ZoomState::new();
        z1.set_zoom_percent(150, 0);
        z1.persist_to_dir("/doc/a.pdf", &config_dir).unwrap();
        let mut z2 = ZoomState::new();
        z2.set_zoom_percent(300, 0);
        z2.persist_to_dir("/doc/b.pdf", &config_dir).unwrap();
        assert_eq!(ZoomState::load_from_dir("/doc/a.pdf", &config_dir), 150, "BL2866: doc A must retain 150%");
        assert_eq!(ZoomState::load_from_dir("/doc/b.pdf", &config_dir), 300, "BL2866: doc B must retain 300%");
    }

    // -- Hash determinism -------------------------------------------------

    #[test]
    fn bl2866_simple_hash_is_deterministic() {
        let h1 = simple_hash("/home/user/report.pdf");
        let h2 = simple_hash("/home/user/report.pdf");
        assert_eq!(h1, h2, "BL2866: same path must produce same hash");
        let h3 = simple_hash("/home/user/other.pdf");
        assert_ne!(h1, h3, "BL2866: different paths must produce different hashes");
    }
}