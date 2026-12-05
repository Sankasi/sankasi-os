//! BL3294: Settings search results keyboard navigation.
//!
//! Search results navigable via Arrow keys; Enter activates result;
//! Escape clears search and returns to previous pane; focus wraps at
//! list boundaries. Follows standard listbox pattern per WAI-ARIA.
//! Focus ring uses `fast` (140 ms) per look-and-feel.md §9.

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Focus ring transition: fast 140 ms per look-and-feel.md §9.
pub const FOCUS_RING_MS: u64 = 140;

/// Pane restore animation: base 220 ms per look-and-feel.md §9.
pub const PANE_RESTORE_MS: u64 = 220;

// ---------------------------------------------------------------------------
// ARIA roles
// ---------------------------------------------------------------------------

/// ARIA role for the search results container.
pub const RESULTS_ROLE: &str = "listbox";

/// ARIA role for individual search result items.
pub const RESULT_ITEM_ROLE: &str = "option";

/// ARIA label for the search results list.
pub const RESULTS_LABEL: &str = "Search results";

// ---------------------------------------------------------------------------
// Navigation state
// ---------------------------------------------------------------------------

/// Keyboard navigation state for search results.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchKeyboardNav {
    /// Whether search is currently active (query non-empty).
    pub searching: bool,
    /// Number of results in the current result set.
    pub result_count: usize,
    /// Index of the currently focused result (0-based), or None if no focus.
    pub focused: Option<usize>,
    /// The query text that produced the current results.
    pub query: String,
    /// The pane index to restore to when Escape is pressed.
    pub previous_pane_index: usize,
}

impl SearchKeyboardNav {
    /// Create a new inactive navigation state.
    pub fn new() -> Self {
        Self {
            searching: false,
            result_count: 0,
            focused: None,
            query: String::new(),
            previous_pane_index: 0,
        }
    }

    /// Begin a search session with the given query and previous pane.
    pub fn start_search(&mut self, query: impl Into<String>, previous_pane: usize) {
        let q = query.into();
        self.searching = !q.is_empty();
        self.query = q;
        self.previous_pane_index = previous_pane;
        self.result_count = 0;
        self.focused = None;
    }

    /// Update the result count after a search completes.
    /// Auto-focuses the first result if there are any.
    pub fn set_results(&mut self, count: usize) {
        self.result_count = count;
        if count > 0 && self.searching {
            self.focused = Some(0);
        } else {
            self.focused = None;
        }
    }

    /// Clear the search and return to the previous pane.
    /// Returns the pane index to restore to, or None if not searching.
    pub fn clear_search(&mut self) -> Option<usize> {
        if !self.searching {
            return None;
        }
        let pane = self.previous_pane_index;
        self.searching = false;
        self.query.clear();
        self.result_count = 0;
        self.focused = None;
        Some(pane)
    }

    /// Move focus down (ArrowDown). Wraps to first item at bottom.
    /// Returns the new focused index, or None if no results.
    pub fn move_down(&mut self) -> Option<usize> {
        if !self.searching || self.result_count == 0 {
            return None;
        }
        self.focused = Some(match self.focused {
            Some(i) => (i + 1) % self.result_count,
            None => 0,
        });
        self.focused
    }

    /// Move focus up (ArrowUp). Wraps to last item at top.
    /// Returns the new focused index, or None if no results.
    pub fn move_up(&mut self) -> Option<usize> {
        if !self.searching || self.result_count == 0 {
            return None;
        }
        self.focused = Some(match self.focused {
            Some(0) => self.result_count - 1,
            Some(i) => i - 1,
            None => self.result_count - 1,
        });
        self.focused
    }

    /// Activate the focused result (Enter).
    /// Returns the index of the result to navigate to, or None.
    pub fn activate(&self) -> Option<usize> {
        if self.searching {
            self.focused.filter(|_| self.result_count > 0)
        } else {
            None
        }
    }

    /// Handle Escape key: clears search and returns previous pane.
    /// Returns what happened.
    pub fn handle_escape(&mut self) -> EscapeResult {
        match self.clear_search() {
            Some(pane) => EscapeResult::ClearedAndRestored(pane),
            None => EscapeResult::None,
        }
    }

    /// The accessible announcement for the current focus state.
    pub fn announcement(&self) -> Option<String> {
        if !self.searching || self.result_count == 0 {
            return None;
        }
        let idx = self.focused?;
        Some(format!(
            "Result {} of {}, {}",
            idx + 1,
            self.result_count,
            RESULTS_LABEL
        ))
    }

    /// Whether a specific result index is currently focused.
    pub fn is_focused(&self, index: usize) -> bool {
        self.focused == Some(index)
    }
}

impl Default for SearchKeyboardNav {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Result types
// ---------------------------------------------------------------------------

/// Result of pressing Escape during search.
#[derive(Clone, Debug, PartialEq)]
pub enum EscapeResult {
    /// Nothing happened (not searching).
    None,
    /// Search was cleared and the given pane index should be restored.
    ClearedAndRestored(usize),
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3294_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3294_focus_ring_is_fast_140ms() {
        assert_eq!(
            FOCUS_RING_MS, 140,
            "BL3294: focus ring must use fast (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3294_pane_restore_is_base_220ms() {
        assert_eq!(PANE_RESTORE_MS, 220);
    }

    // -- ARIA roles -------------------------------------------------------

    #[test]
    fn bl3294_results_role_is_listbox() {
        assert_eq!(RESULTS_ROLE, "listbox");
    }

    #[test]
    fn bl3294_result_item_role_is_option() {
        assert_eq!(RESULT_ITEM_ROLE, "option");
    }

    #[test]
    fn bl3294_results_label() {
        assert_eq!(RESULTS_LABEL, "Search results");
    }

    // -- Initial state ----------------------------------------------------

    #[test]
    fn bl3294_initially_not_searching() {
        let nav = SearchKeyboardNav::new();
        assert!(!nav.searching);
        assert_eq!(nav.result_count, 0);
        assert!(nav.focused.is_none());
    }

    // -- Start search -----------------------------------------------------

    #[test]
    fn bl3294_start_search_with_query() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("wifi", 2);
        assert!(nav.searching);
        assert_eq!(nav.query, "wifi");
        assert_eq!(nav.previous_pane_index, 2);
    }

    #[test]
    fn bl3294_start_search_empty_query_not_searching() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("", 0);
        assert!(!nav.searching);
    }

    // -- Set results ------------------------------------------------------

    #[test]
    fn bl3294_set_results_auto_focuses_first() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("display", 1);
        nav.set_results(5);
        assert_eq!(nav.result_count, 5);
        assert_eq!(nav.focused, Some(0));
    }

    #[test]
    fn bl3294_set_results_zero_clears_focus() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("xyz", 0);
        nav.set_results(0);
        assert_eq!(nav.result_count, 0);
        assert!(nav.focused.is_none());
    }

    // -- Arrow navigation -------------------------------------------------

    #[test]
    fn bl3294_arrow_down_moves_focus() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        assert_eq!(nav.move_down(), Some(1));
        assert_eq!(nav.move_down(), Some(2));
        assert_eq!(nav.move_down(), Some(3));
    }

    #[test]
    fn bl3294_arrow_down_wraps_at_bottom() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(3);
        nav.focused = Some(2);
        assert_eq!(nav.move_down(), Some(0), "BL3294: ArrowDown must wrap at bottom");
    }

    #[test]
    fn bl3294_arrow_up_moves_focus() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = Some(3);
        assert_eq!(nav.move_up(), Some(2));
        assert_eq!(nav.move_up(), Some(1));
    }

    #[test]
    fn bl3294_arrow_up_wraps_at_top() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(3);
        nav.focused = Some(0);
        assert_eq!(nav.move_up(), Some(2), "BL3294: ArrowUp must wrap at top");
    }

    #[test]
    fn bl3294_arrows_do_nothing_when_not_searching() {
        let mut nav = SearchKeyboardNav::new();
        assert!(nav.move_down().is_none());
        assert!(nav.move_up().is_none());
    }

    #[test]
    fn bl3294_arrows_do_nothing_with_zero_results() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("xyz", 0);
        nav.set_results(0);
        assert!(nav.move_down().is_none());
        assert!(nav.move_up().is_none());
    }

    #[test]
    fn bl3294_arrow_down_from_none_starts_at_zero() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = None;
        assert_eq!(nav.move_down(), Some(0));
    }

    #[test]
    fn bl3294_arrow_up_from_none_starts_at_last() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = None;
        assert_eq!(nav.move_up(), Some(4));
    }

    // -- Activation -------------------------------------------------------

    #[test]
    fn bl3294_activate_returns_focused_index() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = Some(2);
        assert_eq!(nav.activate(), Some(2));
    }

    #[test]
    fn bl3294_activate_returns_none_when_not_searching() {
        let nav = SearchKeyboardNav::new();
        assert!(nav.activate().is_none());
    }

    #[test]
    fn bl3294_activate_returns_none_when_no_focus() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(0);
        assert!(nav.activate().is_none());
    }

    // -- Escape / clear ---------------------------------------------------

    #[test]
    fn bl3294_escape_clears_search_and_restores_pane() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("wifi", 3);
        nav.set_results(5);
        let result = nav.handle_escape();
        assert_eq!(result, EscapeResult::ClearedAndRestored(3));
        assert!(!nav.searching);
        assert!(nav.query.is_empty());
        assert_eq!(nav.result_count, 0);
        assert!(nav.focused.is_none());
    }

    #[test]
    fn bl3294_escape_when_not_searching_does_nothing() {
        let mut nav = SearchKeyboardNav::new();
        let result = nav.handle_escape();
        assert_eq!(result, EscapeResult::None);
    }

    #[test]
    fn bl3294_clear_search_returns_pane_index() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("sound", 5);
        nav.set_results(3);
        let pane = nav.clear_search();
        assert_eq!(pane, Some(5));
    }

    // -- Announcements ----------------------------------------------------

    #[test]
    fn bl3294_announcement_format() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = Some(2);
        let msg = nav.announcement().unwrap();
        assert_eq!(msg, "Result 3 of 5, Search results");
    }

    #[test]
    fn bl3294_announcement_none_when_not_searching() {
        let nav = SearchKeyboardNav::new();
        assert!(nav.announcement().is_none());
    }

    #[test]
    fn bl3294_announcement_none_with_zero_results() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("xyz", 0);
        nav.set_results(0);
        assert!(nav.announcement().is_none());
    }

    // -- is_focused -------------------------------------------------------

    #[test]
    fn bl3294_is_focused_correct() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(5);
        nav.focused = Some(2);
        assert!(nav.is_focused(2));
        assert!(!nav.is_focused(0));
        assert!(!nav.is_focused(4));
    }

    // -- Full workflow: type query, Down 3x, Enter, Escape ----------------

    #[test]
    fn bl3294_full_workflow_type_navigate_activate_escape() {
        let mut nav = SearchKeyboardNav::new();

        // Step 1: Type query (simulated by start_search).
        nav.start_search("display", 1);
        assert!(nav.searching);

        // Step 2: Results arrive.
        nav.set_results(5);
        assert_eq!(nav.focused, Some(0));

        // Step 3: Press Down 3 times — assert third result highlighted.
        nav.move_down(); // → 1
        nav.move_down(); // → 2
        nav.move_down(); // → 3
        assert_eq!(nav.focused, Some(3), "BL3294: third Down press must highlight result index 3");

        // Step 4: Press Enter — assert navigation occurs.
        let activated = nav.activate();
        assert_eq!(activated, Some(3), "BL3294: Enter must activate focused result");

        // Step 5: Press Escape — assert search cleared and previous pane restored.
        let esc = nav.handle_escape();
        assert_eq!(
            esc,
            EscapeResult::ClearedAndRestored(1),
            "BL3294: Escape must clear search and restore pane 1"
        );
        assert!(!nav.searching);
        assert!(nav.query.is_empty());
    }

    // -- Full workflow: wrap-around navigation ----------------------------

    #[test]
    fn bl3294_full_workflow_wrap_around() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("test", 0);
        nav.set_results(3);

        // Down from last wraps to first.
        nav.focused = Some(2);
        assert_eq!(nav.move_down(), Some(0));

        // Up from first wraps to last.
        assert_eq!(nav.move_up(), Some(2));
    }

    // -- Full workflow: single result -------------------------------------

    #[test]
    fn bl3294_single_result_navigation() {
        let mut nav = SearchKeyboardNav::new();
        nav.start_search("unique", 0);
        nav.set_results(1);
        assert_eq!(nav.focused, Some(0));

        // Down wraps to same (only one item).
        assert_eq!(nav.move_down(), Some(0));
        // Up wraps to same.
        assert_eq!(nav.move_up(), Some(0));
        // Activate works.
        assert_eq!(nav.activate(), Some(0));
    }
}