//! BL2980: Shell launcher keyboard navigation protocol.
//!
//! Launcher reachable via Super key; arrow keys navigate tiles in row-major
//! order; Enter launches; Escape closes launcher and restores prior focus;
//! focus ring on each tile uses 2-colour inset ring per focus-ring-and-rulings.md §2;
//! type-ahead filters tiles by app name prefix.

/// Activation key for the shell launcher.
pub const LAUNCHER_ACTIVATION_KEY: &str = "Super";

/// Focus ring inner colour token (accent).
pub const FOCUS_RING_INNER_TOKEN: &str = "accent";

/// Focus ring outer colour token (background contrast).
pub const FOCUS_RING_OUTER_TOKEN: &str = "focus_ring_outer";

/// Focus ring width in logical pixels (2-colour inset ring).
pub const FOCUS_RING_WIDTH_PX: u32 = 2;

/// An application tile in the launcher grid.
#[derive(Clone, Debug, PartialEq)]
pub struct LauncherTile {
    /// Display name of the application.
    pub name: String,
    /// Desktop file ID for launching.
    pub desktop_id: String,
}

impl LauncherTile {
    /// Create a new launcher tile.
    pub fn new(name: impl Into<String>, desktop_id: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            desktop_id: desktop_id.into(),
        }
    }

    /// Check whether this tile matches a type-ahead query prefix (case-insensitive).
    pub fn matches_prefix(&self, query: &str) -> bool {
        self.name.to_lowercase().starts_with(&query.to_lowercase())
    }
}

/// BL3327: maximum number of typo-tolerant results to include (avoid noise).
pub const MAX_TYPO_RESULTS: usize = 3;

/// BL3327: maximum Levenshtein edit distance for typo-tolerant matching.
pub const MAX_LEVENSHTEIN_DISTANCE: usize = 2;

/// BL3327: compute Levenshtein edit distance between two strings (case-insensitive).
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let m = a.len();
    let n = b.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// Navigation direction for arrow key movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Launcher state managing tile grid, focus, and type-ahead filtering.
#[derive(Clone, Debug)]
pub struct LauncherState {
    /// All available tiles (unfiltered).
    all_tiles: Vec<LauncherTile>,
    /// Currently visible tiles (after type-ahead filtering).
    visible_tiles: Vec<LauncherTile>,
    /// Index of the focused tile within visible_tiles.
    focus_index: usize,
    /// Current type-ahead query string.
    query: String,
    /// Whether the launcher is open.
    pub is_open: bool,
    /// Number of columns in the tile grid for row-major navigation.
    pub columns: usize,
    /// BL3327: best typo-tolerant suggestion name, if any (shown as "Did you mean <app>?").
    pub typo_suggestion: Option<String>,
}

impl LauncherState {
    /// Create a new launcher state with the given tiles and grid columns.
    pub fn new(tiles: Vec<LauncherTile>, columns: usize) -> Self {
        let visible_tiles = tiles.clone();
        Self {
            all_tiles: tiles,
            visible_tiles,
            focus_index: 0,
            query: String::new(),
            is_open: false,
            columns: if columns == 0 { 1 } else { columns },
            typo_suggestion: None,
        }
    }

    /// Open the launcher, resetting focus to the first tile.
    pub fn open(&mut self) {
        self.is_open = true;
        self.query.clear();
        self.apply_filter();
        self.focus_index = 0;
    }

    /// Close the launcher. Returns true if it was open (caller should restore prior focus).
    pub fn close(&mut self) -> bool {
        let was_open = self.is_open;
        self.is_open = false;
        self.query.clear();
        self.apply_filter();
        was_open
    }

    /// Navigate in the given direction using row-major order.
    /// Returns the new focus index.
    pub fn navigate(&mut self, direction: NavDirection) -> usize {
        if self.visible_tiles.is_empty() {
            return 0;
        }
        let count = self.visible_tiles.len();
        let cols = self.columns;
        let current_row = self.focus_index / cols;
        let current_col = self.focus_index % cols;

        let new_index = match direction {
            NavDirection::Left => {
                if current_col > 0 {
                    self.focus_index - 1
                } else {
                    // Wrap to end of previous row, or stay
                    if self.focus_index > 0 {
                        self.focus_index - 1
                    } else {
                        0
                    }
                }
            }
            NavDirection::Right => {
                if self.focus_index + 1 < count {
                    self.focus_index + 1
                } else {
                    count - 1
                }
            }
            NavDirection::Up => {
                if current_row > 0 {
                    let target = self.focus_index.saturating_sub(cols);
                    target.min(count - 1)
                } else {
                    0
                }
            }
            NavDirection::Down => {
                let target = self.focus_index + cols;
                if target < count {
                    target
                } else {
                    count - 1
                }
            }
        };

        self.focus_index = new_index;
        new_index
    }

    /// Append a character to the type-ahead query and re-filter.
    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.apply_filter();
        self.focus_index = 0;
    }

    /// Remove the last character from the type-ahead query and re-filter.
    pub fn backspace(&mut self) {
        self.query.pop();
        self.apply_filter();
        self.focus_index = 0;
    }

    /// Get the currently focused tile, if any.
    pub fn focused_tile(&self) -> Option<&LauncherTile> {
        self.visible_tiles.get(self.focus_index)
    }

    /// Get the current type-ahead query.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Get the number of visible tiles after filtering.
    pub fn visible_count(&self) -> usize {
        self.visible_tiles.len()
    }

    /// Apply the current query filter to produce visible_tiles from all_tiles.
    /// BL3327: after prefix matches, append up to MAX_TYPO_RESULTS tiles whose
    /// name has Levenshtein distance ≤ MAX_LEVENSHTEIN_DISTANCE from the query
    /// (excluding tiles already matched by prefix). Sets typo_suggestion to the
    /// best match name when typo results are included.
    fn apply_filter(&mut self) {
        if self.query.is_empty() {
            self.visible_tiles = self.all_tiles.clone();
            self.typo_suggestion = None;
        } else {
            // Prefix matches first.
            let mut prefix_matches: Vec<LauncherTile> = self
                .all_tiles
                .iter()
                .filter(|t| t.matches_prefix(&self.query))
                .cloned()
                .collect();
            let prefix_count = prefix_matches.len();

            // BL3327: typo-tolerant matches for queries that didn't prefix-match enough.
            self.typo_suggestion = None;
            if prefix_count == 0 || prefix_count < MAX_TYPO_RESULTS {
                let slots = MAX_TYPO_RESULTS.saturating_sub(prefix_count);
                let prefix_names: std::collections::HashSet<&str> =
                    prefix_matches.iter().map(|t| t.name.as_str()).collect();
                let mut typo_candidates: Vec<(usize, &LauncherTile)> = self
                    .all_tiles
                    .iter()
                    .filter(|t| !prefix_names.contains(t.name.as_str()))
                    .map(|t| (levenshtein_distance(&self.query, &t.name), t))
                    .filter(|(d, _)| *d <= MAX_LEVENSHTEIN_DISTANCE && *d > 0)
                    .collect();
                typo_candidates.sort_by_key(|(d, _)| *d);
                for (_, tile) in typo_candidates.into_iter().take(slots) {
                    if self.typo_suggestion.is_none() {
                        self.typo_suggestion = Some(tile.name.clone());
                    }
                    prefix_matches.push(tile.clone());
                }
            }
            self.visible_tiles = prefix_matches;
        }
    }
}

// ---------------------------------------------------------------------------
// BL3420: Calendar event search results for launcher
// ---------------------------------------------------------------------------

/// BL3420: A calendar event result returned by launcher search.
/// Shows calendar icon, title, and date/time in caption.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEventResult {
    /// Event UID for launching the calendar app to this event.
    pub uid: String,
    /// Event title (e.g., "Daily Standup", "Sprint Review").
    pub title: String,
    /// Formatted date/time string for caption display (e.g., "Today 14:00–15:00").
    pub datetime_caption: String,
    /// Start time as Unix timestamp seconds for sorting (next occurrence first).
    pub start_unix: i64,
}

/// BL3420: Maximum number of calendar event results shown in launcher search.
pub const MAX_CALENDAR_RESULTS: usize = 5;

/// BL3420: Search calendar events by title substring or attendee email.
/// Returns up to MAX_CALENDAR_RESULTS matching events, sorted by next occurrence.
///
/// Queries the sankasi-calendar Store directly (design decision: EDS integration
/// via the existing store layer which syncs with Evolution Data Server).
///
/// # Arguments
/// * `store` - The calendar event store to search
/// * `query` - Search query: matches against event title (case-insensitive substring)
///   or attendee email addresses (case-insensitive contains)
/// * `now` - Current local time for filtering future occurrences and sorting
pub fn search_calendar_events(
    store: &sankasi_calendar::Store,
    query: &str,
    now: chrono::NaiveDateTime,
) -> Vec<CalendarEventResult> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    // Search window: from now to 90 days ahead (covers recurring events).
    let horizon = now + chrono::Duration::days(90);

    let mut results: Vec<CalendarEventResult> = Vec::new();

    for event in &store.events {
        // Match by title substring or attendee email.
        let title_match = event.title.to_lowercase().contains(&q);
        let attendee_match = event.attendees.iter().any(|a| a.to_lowercase().contains(&q));

        if !title_match && !attendee_match {
            continue;
        }

        // Find the next occurrence at or after `now`.
        let occurrences = event.occurrences(now, horizon);
        if let Some(next) = occurrences.first() {
            let caption = format!(
                "{} {}",
                next.start.format("%b %d"),
                next.time_range()
            );
            results.push(CalendarEventResult {
                uid: event.uid.clone(),
                title: event.title.clone(),
                datetime_caption: caption,
                start_unix: next.start.and_utc().timestamp(),
            });
        }
    }

    // Sort by start time ascending (soonest first).
    results.sort_by_key(|r| r.start_unix);
    results.truncate(MAX_CALENDAR_RESULTS);
    results
}

// ---------------------------------------------------------------------------
// BL2980: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2980_tests {
    use super::*;

    fn sample_tiles() -> Vec<LauncherTile> {
        vec![
            LauncherTile::new("Files", "org.sankasi.Files.desktop"),
            LauncherTile::new("Browser", "org.sankasi.Browser.desktop"),
            LauncherTile::new("Terminal", "org.sankasi.Terminal.desktop"),
            LauncherTile::new("Mail", "org.sankasi.Mail.desktop"),
            LauncherTile::new("Calendar", "org.sankasi.Calendar.desktop"),
            LauncherTile::new("Settings", "org.sankasi.Settings.desktop"),
            LauncherTile::new("Text Editor", "org.sankasi.TextEditor.desktop"),
            LauncherTile::new("Calculator", "org.sankasi.Calculator.desktop"),
        ]
    }

    #[test]
    fn bl2980_activation_key_is_super() {
        assert_eq!(LAUNCHER_ACTIVATION_KEY, "Super");
    }

    #[test]
    fn bl2980_focus_ring_spec() {
        assert_eq!(FOCUS_RING_INNER_TOKEN, "accent");
        assert_eq!(FOCUS_RING_OUTER_TOKEN, "focus_ring_outer");
        assert_eq!(FOCUS_RING_WIDTH_PX, 2, "BL2980: focus ring must be 2 px inset");
    }

    #[test]
    fn bl2980_launcher_opens_and_closes() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        assert!(!state.is_open);
        state.open();
        assert!(state.is_open);
        let was_open = state.close();
        assert!(was_open);
        assert!(!state.is_open);
    }

    #[test]
    fn bl2980_close_returns_false_when_already_closed() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        assert!(!state.close());
    }

    #[test]
    fn bl2980_open_resets_focus_to_first_tile() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.navigate(NavDirection::Right);
        state.navigate(NavDirection::Right);
        assert_ne!(state.focus_index, 0);
        // Re-open should reset
        state.open();
        assert_eq!(state.focus_index, 0);
    }

    #[test]
    fn bl2980_arrow_right_navigates_row_major() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        assert_eq!(state.focus_index, 0);
        state.navigate(NavDirection::Right);
        assert_eq!(state.focus_index, 1);
        state.navigate(NavDirection::Right);
        assert_eq!(state.focus_index, 2);
    }

    #[test]
    fn bl2980_arrow_left_navigates_row_major() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.navigate(NavDirection::Right);
        state.navigate(NavDirection::Right);
        assert_eq!(state.focus_index, 2);
        state.navigate(NavDirection::Left);
        assert_eq!(state.focus_index, 1);
    }

    #[test]
    fn bl2980_arrow_down_moves_to_next_row() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        assert_eq!(state.focus_index, 0);
        state.navigate(NavDirection::Down);
        assert_eq!(state.focus_index, 4, "BL2980: down from index 0 with 4 cols should go to index 4");
    }

    #[test]
    fn bl2980_arrow_up_moves_to_previous_row() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.navigate(NavDirection::Down);
        assert_eq!(state.focus_index, 4);
        state.navigate(NavDirection::Up);
        assert_eq!(state.focus_index, 0);
    }

    #[test]
    fn bl2980_arrow_right_clamps_at_end() {
        let tiles = vec![
            LauncherTile::new("A", "a.desktop"),
            LauncherTile::new("B", "b.desktop"),
        ];
        let mut state = LauncherState::new(tiles, 4);
        state.open();
        state.navigate(NavDirection::Right);
        assert_eq!(state.focus_index, 1);
        state.navigate(NavDirection::Right);
        assert_eq!(state.focus_index, 1, "BL2980: right at end must clamp");
    }

    #[test]
    fn bl2980_arrow_up_clamps_at_top() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.navigate(NavDirection::Up);
        assert_eq!(state.focus_index, 0, "BL2980: up at top must clamp to 0");
    }

    #[test]
    fn bl2980_type_ahead_filters_by_prefix() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        assert_eq!(state.visible_count(), 8);
        state.type_char('t');
        state.type_char('e');
        state.type_char('r');
        state.type_char('m');
        // "term" should match "Terminal" only
        assert_eq!(state.visible_count(), 1);
        assert_eq!(state.focused_tile().unwrap().name, "Terminal");
    }

    #[test]
    fn bl2980_type_ahead_case_insensitive() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.type_char('T');
        state.type_char('E');
        state.type_char('R');
        state.type_char('M');
        assert_eq!(state.visible_count(), 1);
        assert_eq!(state.focused_tile().unwrap().name, "Terminal");
    }

    #[test]
    fn bl2980_backspace_restores_tiles() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.type_char('t');
        state.type_char('e');
        state.type_char('r');
        state.type_char('m');
        assert_eq!(state.visible_count(), 1);
        state.backspace();
        state.backspace();
        state.backspace();
        state.backspace();
        assert_eq!(state.visible_count(), 8, "BL2980: clearing query must restore all tiles");
    }

    #[test]
    fn bl2980_type_ahead_resets_focus() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        state.navigate(NavDirection::Right);
        state.navigate(NavDirection::Right);
        assert_ne!(state.focus_index, 0);
        state.type_char('f');
        assert_eq!(state.focus_index, 0, "BL2980: typing must reset focus to first match");
    }

    #[test]
    fn bl2980_focused_tile_returns_correct_entry() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        assert_eq!(state.focused_tile().unwrap().name, "Files");
        state.navigate(NavDirection::Right);
        assert_eq!(state.focused_tile().unwrap().name, "Browser");
        state.navigate(NavDirection::Right);
        assert_eq!(state.focused_tile().unwrap().name, "Terminal");
    }

    #[test]
    fn bl2980_empty_launcher_navigation_safe() {
        let mut state = LauncherState::new(vec![], 4);
        state.open();
        state.navigate(NavDirection::Right);
        state.navigate(NavDirection::Down);
        assert_eq!(state.focus_index, 0);
        assert!(state.focused_tile().is_none());
    }

    #[test]
    fn bl2980_tile_matches_prefix() {
        let tile = LauncherTile::new("Terminal", "org.sankasi.Terminal.desktop");
        assert!(tile.matches_prefix("term"));
        assert!(tile.matches_prefix("Term"));
        assert!(tile.matches_prefix("TERMINAL"));
        assert!(tile.matches_prefix(""));
        assert!(!tile.matches_prefix("browser"));
    }

    #[test]
    fn bl2980_query_accessor() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        assert_eq!(state.query(), "");
        state.type_char('c');
        state.type_char('a');
        assert_eq!(state.query(), "ca");
    }

    // -----------------------------------------------------------------------
    // BL3327: typo tolerance (Levenshtein ≤ 2, max 3 results)
    // -----------------------------------------------------------------------

    #[test]
    fn bl3327_levenshtein_distance_identical_strings() {
        assert_eq!(levenshtein_distance("terminal", "terminal"), 0);
        assert_eq!(levenshtein_distance("", ""), 0);
    }

    #[test]
    fn bl3327_levenshtein_distance_case_insensitive() {
        assert_eq!(levenshtein_distance("Terminal", "terminal"), 0);
        assert_eq!(levenshtein_distance("TERMINAL", "terminal"), 0);
    }

    #[test]
    fn bl3327_levenshtein_distance_single_edit() {
        // Insertion
        assert_eq!(levenshtein_distance("terminal", "terminall"), 1);
        // Deletion
        assert_eq!(levenshtein_distance("terminal", "termina"), 1);
        // Substitution
        assert_eq!(levenshtein_distance("terminal", "terminel"), 1);
    }

    #[test]
    fn bl3327_levenshtein_distance_double_m_typo() {
        // "termminal" vs "terminal" — one extra 'm' = distance 1
        assert_eq!(levenshtein_distance("termminal", "terminal"), 1);
    }

    #[test]
    fn bl3327_levenshtein_distance_empty_vs_nonempty() {
        assert_eq!(levenshtein_distance("", "abc"), 3);
        assert_eq!(levenshtein_distance("abc", ""), 3);
    }

    #[test]
    fn bl3327_levenshtein_distance_completely_different() {
        assert!(levenshtein_distance("xyzabc", "terminal") > MAX_LEVENSHTEIN_DISTANCE);
    }

    #[test]
    fn bl3327_typo_match_termminal_finds_terminal() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        // Type "termminal" (double m) — no prefix match, but Levenshtein=1 to "Terminal"
        for c in "termminal".chars() {
            state.type_char(c);
        }
        assert!(
            state.visible_count() >= 1,
            "BL3327: 'termminal' must produce at least one typo-tolerant result"
        );
        let names: Vec<&str> = state.visible_tiles.iter().map(|t| t.name.as_str()).collect();
        assert!(
            names.contains(&"Terminal"),
            "BL3327: 'termminal' must match 'Terminal', got {:?}",
            names
        );
        assert_eq!(
            state.typo_suggestion.as_deref(),
            Some("Terminal"),
            "BL3327: typo_suggestion must be 'Terminal'"
        );
    }

    #[test]
    fn bl3327_no_match_for_completely_unrelated_query() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        for c in "xyzabc".chars() {
            state.type_char(c);
        }
        assert_eq!(
            state.visible_count(),
            0,
            "BL3327: 'xyzabc' must produce zero results (distance > 2 from all apps)"
        );
        assert!(
            state.typo_suggestion.is_none(),
            "BL3327: no typo suggestion for completely unrelated query"
        );
    }

    #[test]
    fn bl3327_max_three_typo_results() {
        // Create tiles where many are within distance 2 of "file"
        let tiles = vec![
            LauncherTile::new("Files", "files.desktop"),
            LauncherTile::new("File", "file.desktop"),
            LauncherTile::new("Fire", "fire.desktop"),
            LauncherTile::new("Fife", "fife.desktop"),
            LauncherTile::new("Tile", "tile.desktop"),
            LauncherTile::new("Mile", "mile.desktop"),
        ];
        let mut state = LauncherState::new(tiles, 4);
        state.open();
        for c in "filr".chars() {
            state.type_char(c);
        }
        // "filr" has distance 1 to "File", "Fire"; distance 2 to "Files", "Fife"
        // Prefix matches: none start with "filr"
        // Typo matches should be capped at MAX_TYPO_RESULTS (3)
        assert!(
            state.visible_count() <= MAX_TYPO_RESULTS,
            "BL3327: typo results must not exceed {}, got {}",
            MAX_TYPO_RESULTS,
            state.visible_count()
        );
    }

    #[test]
    fn bl3327_prefix_matches_not_duplicated_as_typo() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        // "term" is a prefix match for "Terminal" — should appear once, not duplicated
        for c in "term".chars() {
            state.type_char(c);
        }
        let terminal_count = state
            .visible_tiles
            .iter()
            .filter(|t| t.name == "Terminal")
            .count();
        assert_eq!(
            terminal_count, 1,
            "BL3327: prefix-matched tile must not be duplicated as typo result"
        );
        assert!(
            state.typo_suggestion.is_none(),
            "BL3327: no typo suggestion when prefix match exists"
        );
    }

    #[test]
    fn bl3327_typo_suggestion_cleared_on_empty_query() {
        let mut state = LauncherState::new(sample_tiles(), 4);
        state.open();
        for c in "termminal".chars() {
            state.type_char(c);
        }
        assert!(state.typo_suggestion.is_some());
        // Clear query
        while !state.query().is_empty() {
            state.backspace();
        }
        assert!(
            state.typo_suggestion.is_none(),
            "BL3327: typo_suggestion must be cleared when query is empty"
        );
    }

    #[test]
    fn bl3327_constants() {
        assert_eq!(MAX_LEVENSHTEIN_DISTANCE, 2, "BL3327: max edit distance must be 2");
        assert_eq!(MAX_TYPO_RESULTS, 3, "BL3327: max typo results must be 3");
    }
}

// ---------------------------------------------------------------------------
// BL3420: Calendar event search tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3420_tests {
    use super::*;
    use chrono::NaiveDateTime;
    use sankasi_calendar::{Event, Store};

    fn make_store_with_events() -> (Store, NaiveDateTime) {
        let mut store = Store::new();
        let now = NaiveDateTime::parse_from_str("2026-12-01 10:00:00", "%Y-%m-%d %H:%M:%S").unwrap();

        // Event 1: "Daily Standup" — recurring daily, no attendees
        let mut standup = Event::new(
            "Daily Standup",
            NaiveDateTime::parse_from_str("2026-12-01 09:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
            NaiveDateTime::parse_from_str("2026-12-01 09:30:00", "%Y-%m-%d %H:%M:%S").unwrap(),
        );
        standup.uid = "standup-uid".into();
        standup.recurrence = Some(sankasi_calendar::Recurrence::new(
            sankasi_calendar::Freq::Daily,
            sankasi_calendar::End::Never,
        ));
        let _ = store.add(standup);

        // Event 2: "Sprint Review" with attendee bob@test.com
        let mut review = Event::new(
            "Sprint Review",
            NaiveDateTime::parse_from_str("2026-12-02 14:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
            NaiveDateTime::parse_from_str("2026-12-02 15:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
        );
        review.uid = "review-uid".into();
        review.attendees = vec!["bob@test.com".into(), "alice@example.com".into()];
        let _ = store.add(review);

        // Event 3: "Team Lunch" — no match for our queries
        let mut lunch = Event::new(
            "Team Lunch",
            NaiveDateTime::parse_from_str("2026-12-03 12:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
            NaiveDateTime::parse_from_str("2026-12-03 13:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
        );
        lunch.uid = "lunch-uid".into();
        let _ = store.add(lunch);

        (store, now)
    }

    /// BL3420: searching "standup" returns the Daily Standup event.
    #[test]
    fn bl3420_title_search_finds_standup() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "standup", now);
        assert!(!results.is_empty(), "BL3420: 'standup' must return at least one result");
        assert_eq!(results[0].title, "Daily Standup", "BL3420: first result must be Daily Standup");
        assert_eq!(results[0].uid, "standup-uid", "BL3420: UID must match");
    }

    /// BL3420: searching "sprint review" returns the Sprint Review event.
    #[test]
    fn bl3420_title_search_finds_sprint_review() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "sprint review", now);
        assert!(!results.is_empty(), "BL3420: 'sprint review' must return at least one result");
        assert_eq!(results[0].title, "Sprint Review", "BL3420: must find Sprint Review by title");
    }

    /// BL3420: searching by attendee email returns events with that attendee.
    #[test]
    fn bl3420_attendee_search_finds_event() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "bob@test.com", now);
        assert!(!results.is_empty(), "BL3420: 'bob@test.com' must return at least one result");
        assert_eq!(results[0].title, "Sprint Review", "BL3420: attendee search must find Sprint Review");
    }

    /// BL3420: searching by second attendee also works.
    #[test]
    fn bl3420_second_attendee_search_works() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "alice@example.com", now);
        assert!(!results.is_empty(), "BL3420: 'alice@example.com' must return at least one result");
        assert_eq!(results[0].title, "Sprint Review");
    }

    /// BL3420: empty query returns no results.
    #[test]
    fn bl3420_empty_query_returns_nothing() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "", now);
        assert!(results.is_empty(), "BL3420: empty query must return no results");
    }

    /// BL3420: unrelated query returns no results.
    #[test]
    fn bl3420_unrelated_query_returns_nothing() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "xyznonexistent", now);
        assert!(results.is_empty(), "BL3420: unrelated query must return no results");
    }

    /// BL3420: results are sorted by start time ascending (soonest first).
    #[test]
    fn bl3420_results_sorted_by_start_time() {
        let (_store, now) = make_store_with_events();
        // Search for something that matches multiple events — use a very broad query
        // that won't match anything specific, so test with a store that has two matching events.
        let mut store2 = Store::new();
        let later = Event::new(
            "Meeting Alpha",
            NaiveDateTime::parse_from_str("2026-12-05 14:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
            NaiveDateTime::parse_from_str("2026-12-05 15:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
        );
        let mut earlier = Event::new(
            "Meeting Beta",
            NaiveDateTime::parse_from_str("2026-12-03 10:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
            NaiveDateTime::parse_from_str("2026-12-03 11:00:00", "%Y-%m-%d %H:%M:%S").unwrap(),
        );
        earlier.uid = "earlier".into();
        let _ = store2.add(later); // added first but starts later
        let _ = store2.add(earlier); // added second but starts earlier
        let results = search_calendar_events(&store2, "meeting", now);
        assert_eq!(results.len(), 2, "BL3420: must find both meetings");
        assert_eq!(results[0].title, "Meeting Beta", "BL3420: sooner event must come first");
        assert_eq!(results[1].title, "Meeting Alpha", "BL3420: later event must come second");
    }

    /// BL3420: datetime_caption contains formatted date and time range.
    #[test]
    fn bl3420_caption_contains_date_and_time() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "sprint review", now);
        assert!(!results.is_empty());
        let caption = &results[0].datetime_caption;
        // Caption should contain "Dec 02" and a time range with en-dash
        assert!(caption.contains("Dec"), "BL3420: caption must contain month: {}", caption);
        assert!(caption.contains("14:00"), "BL3420: caption must contain start time: {}", caption);
        assert!(caption.contains("\u{2013}"), "BL3420: caption must contain en-dash separator: {}", caption);
    }

    /// BL3420: MAX_CALENDAR_RESULTS constant is 5.
    #[test]
    fn bl3420_max_results_constant() {
        assert_eq!(MAX_CALENDAR_RESULTS, 5, "BL3420: max calendar results must be 5");
    }

    /// BL3420: case-insensitive title matching.
    #[test]
    fn bl3420_case_insensitive_title_match() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "SPRINT REVIEW", now);
        assert!(!results.is_empty(), "BL3420: uppercase query must still match");
        assert_eq!(results[0].title, "Sprint Review");
    }

    /// BL3420: case-insensitive attendee matching.
    #[test]
    fn bl3420_case_insensitive_attendee_match() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "BOB@TEST.COM", now);
        assert!(!results.is_empty(), "BL3420: uppercase attendee must still match");
    }

    /// BL3420: partial attendee email substring matches.
    #[test]
    fn bl3420_partial_attendee_substring_matches() {
        let (store, now) = make_store_with_events();
        let results = search_calendar_events(&store, "bob@", now);
        assert!(!results.is_empty(), "BL3420: partial email 'bob@' must match");
        assert_eq!(results[0].title, "Sprint Review");
    }
}