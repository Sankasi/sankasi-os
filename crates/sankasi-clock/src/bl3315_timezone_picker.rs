//! BL3315: Timezone picker with fuzzy search, population sorting, and debounce.
//!
//! The world-clock add dialog handles timezone search with fuzzy match on
//! city or zone name (e.g., "tokyo" matches "Asia/Tokyo"). Results are sorted
//! by population then alphabetically. Selecting adds a clock with instant
//! feedback (80 ms) per look-and-feel.md §9. Search debounce is 200 ms to
//! reduce query load.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Search debounce duration in milliseconds.
pub const SEARCH_DEBOUNCE_MS: u64 = 200;

/// Instant feedback duration when adding a clock: `instant` token = 80 ms
/// per look-and-feel.md §9.
pub const ADD_FEEDBACK_MS: u64 = 80;

// ---------------------------------------------------------------------------
// City population data for sorting
// ---------------------------------------------------------------------------

/// A city entry with its IANA timezone and approximate population for
/// ranking search results. Population figures are approximate metro-area
/// values used only for relative ordering.
#[derive(Clone, Debug, PartialEq)]
pub struct CityEntry {
    /// IANA timezone identifier (e.g., "Asia/Tokyo").
    pub tz_id: &'static str,
    /// Display name (e.g., "Tokyo").
    pub name: &'static str,
    /// Approximate metro population for sort ranking.
    pub population: u64,
}

/// Built-in city table with population data for search result ranking.
/// Covers major world cities; unlisted zones fall back to alphabetical order.
pub const CITY_TABLE: &[CityEntry] = &[
    CityEntry { tz_id: "Asia/Tokyo", name: "Tokyo", population: 37_400_000 },
    CityEntry { tz_id: "Asia/Shanghai", name: "Shanghai", population: 28_500_000 },
    CityEntry { tz_id: "Asia/Kolkata", name: "Mumbai", population: 21_000_000 },
    CityEntry { tz_id: "America/Sao_Paulo", name: "São Paulo", population: 22_000_000 },
    CityEntry { tz_id: "America/Mexico_City", name: "Mexico City", population: 21_800_000 },
    CityEntry { tz_id: "Africa/Cairo", name: "Cairo", population: 21_300_000 },
    CityEntry { tz_id: "Asia/Dhaka", name: "Dhaka", population: 22_500_000 },
    CityEntry { tz_id: "Asia/Beijing", name: "Beijing", population: 21_500_000 },
    CityEntry { tz_id: "America/New_York", name: "New York", population: 18_800_000 },
    CityEntry { tz_id: "Asia/Karachi", name: "Karachi", population: 16_800_000 },
    CityEntry { tz_id: "Europe/Istanbul", name: "Istanbul", population: 15_600_000 },
    CityEntry { tz_id: "Asia/Manila", name: "Manila", population: 14_400_000 },
    CityEntry { tz_id: "Asia/Jakarta", name: "Jakarta", population: 11_200_000 },
    CityEntry { tz_id: "America/Los_Angeles", name: "Los Angeles", population: 13_200_000 },
    CityEntry { tz_id: "Europe/London", name: "London", population: 9_500_000 },
    CityEntry { tz_id: "Europe/Paris", name: "Paris", population: 12_400_000 },
    CityEntry { tz_id: "Asia/Seoul", name: "Seoul", population: 9_900_000 },
    CityEntry { tz_id: "Australia/Sydney", name: "Sydney", population: 5_300_000 },
    CityEntry { tz_id: "Europe/Berlin", name: "Berlin", population: 3_700_000 },
    CityEntry { tz_id: "Europe/Madrid", name: "Madrid", population: 6_700_000 },
    CityEntry { tz_id: "America/Chicago", name: "Chicago", population: 9_500_000 },
    CityEntry { tz_id: "America/Toronto", name: "Toronto", population: 6_200_000 },
    CityEntry { tz_id: "Asia/Dubai", name: "Dubai", population: 3_500_000 },
    CityEntry { tz_id: "Asia/Singapore", name: "Singapore", population: 5_900_000 },
    CityEntry { tz_id: "Asia/Hong_Kong", name: "Hong Kong", population: 7_500_000 },
    CityEntry { tz_id: "America/Buenos_Aires", name: "Buenos Aires", population: 15_400_000 },
    CityEntry { tz_id: "Africa/Lagos", name: "Lagos", population: 15_400_000 },
    CityEntry { tz_id: "Asia/Bangkok", name: "Bangkok", population: 10_700_000 },
    CityEntry { tz_id: "Asia/Tehran", name: "Tehran", population: 9_000_000 },
    CityEntry { tz_id: "Europe/Moscow", name: "Moscow", population: 12_600_000 },
];

/// Look up a city's population by timezone ID. Returns 0 if not in the table
/// (unlisted cities sort after listed ones, alphabetically among themselves).
pub fn city_population(tz_id: &str) -> u64 {
    CITY_TABLE
        .iter()
        .find(|c| c.tz_id == tz_id)
        .map(|c| c.population)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Fuzzy matching
// ---------------------------------------------------------------------------

/// Normalize a string for fuzzy comparison: lowercase, strip diacritics,
/// replace separators with spaces. Mirrors `tz_search::normalize`.
fn normalize(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        for l in c.to_lowercase() {
            out.push(match l {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
                'ç' | 'ć' | 'č' => 'c',
                'ď' | 'đ' => 'd',
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
                'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
                'ł' | 'ĺ' | 'ľ' => 'l',
                'ñ' | 'ń' | 'ň' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
                'ř' | 'ŕ' => 'r',
                'ś' | 'š' | 'ş' | 'ș' => 's',
                'ť' | 'ț' | 'ţ' => 't',
                'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
                'ý' | 'ÿ' => 'y',
                'ź' | 'ž' | 'ż' => 'z',
                '_' | '-' | '\'' => ' ',
                ch => ch,
            });
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Score how well a city name matches a query. Higher is better.
/// Returns 0 for no match.
fn match_score(city_name: &str, tz_id: &str, query: &str) -> u32 {
    let q = normalize(query);
    if q.is_empty() {
        return 0;
    }
    let city = normalize(city_name);
    let ascii = normalize(tz_id.rsplit('/').next().unwrap_or(""));

    if city == q || ascii == q {
        100
    } else if city.starts_with(&q) || ascii.starts_with(&q) {
        90
    } else if city.split(' ').any(|w| w.starts_with(&q)) {
        70
    } else if city.contains(&q) || ascii.contains(&q) {
        50
    } else {
        0
    }
}

/// A search result with score and population for sorting.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    /// IANA timezone identifier.
    pub tz_id: String,
    /// Display name.
    pub name: String,
    /// Match score (higher = better match).
    pub score: u32,
    /// Population for secondary sort (higher = more populous).
    pub population: u64,
}

/// Search the city table for entries matching the query. Results are sorted
/// by match score descending, then population descending, then alphabetically.
pub fn search_cities(query: &str) -> Vec<SearchResult> {
    if query.trim().is_empty() {
        return Vec::new();
    }

    let mut results: Vec<SearchResult> = CITY_TABLE
        .iter()
        .filter_map(|city| {
            let score = match_score(city.name, city.tz_id, query);
            if score > 0 {
                Some(SearchResult {
                    tz_id: city.tz_id.to_string(),
                    name: city.name.to_string(),
                    score,
                    population: city.population,
                })
            } else {
                None
            }
        })
        .collect();

    // Sort: score desc, population desc, name asc.
    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.population.cmp(&a.population))
            .then_with(|| a.name.cmp(&b.name))
    });

    results
}

// ---------------------------------------------------------------------------
// Debounce state machine
// ---------------------------------------------------------------------------

/// Tracks the debounce timer for search input. Queries are only executed
/// after [`SEARCH_DEBOUNCE_MS`] of inactivity.
#[derive(Debug)]
pub struct SearchDebouncer {
    /// When the last keystroke arrived.
    last_input: Option<Instant>,
    /// The pending query text.
    pending_query: String,
    /// Whether a search should fire now.
    pub ready: bool,
}

impl SearchDebouncer {
    /// Create a new debouncer with no pending query.
    pub fn new() -> Self {
        Self {
            last_input: None,
            pending_query: String::new(),
            ready: false,
        }
    }

    /// Record a keystroke / query change. Resets the debounce timer.
    pub fn on_input(&mut self, query: &str, now: Instant) {
        self.pending_query = query.to_string();
        self.last_input = Some(now);
        self.ready = false;
    }

    /// Check whether the debounce period has elapsed. Call this periodically
    /// (e.g., on each frame tick). Returns the query to search if ready,
    /// `None` if still waiting or no pending query.
    pub fn tick(&mut self, now: Instant) -> Option<&str> {
        if self.ready {
            return None;
        }
        let Some(last) = self.last_input else {
            return None;
        };
        if now.duration_since(last) >= Duration::from_millis(SEARCH_DEBOUNCE_MS) {
            self.ready = true;
            Some(&self.pending_query)
        } else {
            None
        }
    }

    /// The current pending query (regardless of debounce state).
    pub fn pending(&self) -> &str {
        &self.pending_query
    }

    /// Reset the debouncer entirely.
    pub fn reset(&mut self) {
        self.last_input = None;
        self.pending_query.clear();
        self.ready = false;
    }
}

impl Default for SearchDebouncer {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Add-clock feedback
// ---------------------------------------------------------------------------

/// Tracks the instant feedback animation shown when a clock is added.
#[derive(Debug)]
pub struct AddFeedback {
    /// When the feedback started.
    started: Option<Instant>,
}

impl AddFeedback {
    /// Create an inactive feedback state.
    pub fn new() -> Self {
        Self { started: None }
    }

    /// Trigger the feedback animation.
    pub fn trigger(&mut self, now: Instant) {
        self.started = Some(now);
    }

    /// Whether the feedback animation is still visible.
    pub fn is_visible(&self, now: Instant) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        now.duration_since(started) < Duration::from_millis(ADD_FEEDBACK_MS)
    }

    /// Whether feedback has completed.
    pub fn is_done(&self, now: Instant) -> bool {
        !self.is_visible(now)
    }
}

impl Default for AddFeedback {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Empty state
// ---------------------------------------------------------------------------

/// Whether to show the empty state (no results) after debounce completes
/// with a non-empty query that produced no matches.
pub fn show_empty_state(query: &str, results: &[SearchResult], debouncer_ready: bool) -> bool {
    !query.trim().is_empty() && results.is_empty() && debouncer_ready
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3315_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3315_debounce_is_200ms() {
        assert_eq!(SEARCH_DEBOUNCE_MS, 200);
    }

    #[test]
    fn bl3315_add_feedback_is_instant_80ms() {
        assert_eq!(
            ADD_FEEDBACK_MS, 80,
            "BL3315: add feedback must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    // -- Fuzzy matching ---------------------------------------------------

    #[test]
    fn bl3315_tok_matches_tokyo() {
        let results = search_cities("tok");
        assert!(!results.is_empty(), "BL3315: 'tok' must match Tokyo");
        assert_eq!(
            results[0].name, "Tokyo",
            "BL3315: 'tok' must return Tokyo first"
        );
    }

    #[test]
    fn bl3315_tokyo_full_name_matches() {
        let results = search_cities("tokyo");
        assert!(!results.is_empty());
        assert_eq!(results[0].name, "Tokyo");
    }

    #[test]
    fn bl3315_case_insensitive_match() {
        let results = search_cities("TOKYO");
        assert!(!results.is_empty());
        assert_eq!(results[0].name, "Tokyo");
    }

    #[test]
    fn bl3315_partial_city_match() {
        let results = search_cities("lond");
        assert!(!results.is_empty());
        assert_eq!(results[0].name, "London");
    }

    #[test]
    fn bl3315_gibberish_returns_empty() {
        let results = search_cities("xyzzy_qwerty_nope");
        assert!(
            results.is_empty(),
            "BL3315: gibberish must produce no results"
        );
    }

    #[test]
    fn bl3315_empty_query_returns_empty() {
        assert!(search_cities("").is_empty());
        assert!(search_cities("   ").is_empty());
    }

    // -- Population sorting -----------------------------------------------

    #[test]
    fn bl3315_results_sorted_by_population_when_equal_score() {
        // "a" matches many cities at the same prefix-score level.
        // Among equal scores, higher population must come first.
        let results = search_cities("a");
        if results.len() >= 2 {
            for pair in results.windows(2) {
                if pair[0].score == pair[1].score {
                    assert!(
                        pair[0].population >= pair[1].population,
                        "BL3315: equal-score results must be sorted by population desc ({} pop={} vs {} pop={})",
                        pair[0].name, pair[0].population, pair[1].name, pair[1].population
                    );
                }
            }
        }
    }

    #[test]
    fn bl3315_tokyo_appears_before_smaller_cities() {
        let results = search_cities("to");
        // Tokyo (pop 37.4M) should appear before Toronto (pop 6.2M) since
        // both start with "to" and have the same score.
        let tokyo_pos = results.iter().position(|r| r.name == "Tokyo");
        let toronto_pos = results.iter().position(|r| r.name == "Toronto");
        if let (Some(tp), Some(tr)) = (tokyo_pos, toronto_pos) {
            assert!(
                tp < tr,
                "BL3315: Tokyo must appear before Toronto (population sort)"
            );
        }
    }

    // -- Debounce ---------------------------------------------------------

    #[test]
    fn bl3315_debounce_not_ready_immediately() {
        let mut d = SearchDebouncer::new();
        let now = Instant::now();
        d.on_input("tok", now);
        assert!(d.tick(now).is_none(), "BL3315: must not be ready immediately");
    }

    #[test]
    fn bl3315_debounce_ready_after_200ms() {
        let mut d = SearchDebouncer::new();
        let now = Instant::now();
        d.on_input("tok", now);

        let later = now + Duration::from_millis(200);
        let query = d.tick(later);
        assert_eq!(query, Some("tok"), "BL3315: must be ready after 200 ms");
    }

    #[test]
    fn bl3315_debounce_resets_on_new_input() {
        let mut d = SearchDebouncer::new();
        let t0 = Instant::now();
        d.on_input("t", t0);

        let t1 = t0 + Duration::from_millis(150);
        d.on_input("to", t1); // resets timer

        let t2 = t1 + Duration::from_millis(100);
        assert!(
            d.tick(t2).is_none(),
            "BL3315: new input must reset debounce timer"
        );

        let t3 = t1 + Duration::from_millis(200);
        assert_eq!(d.tick(t3), Some("to"));
    }

    #[test]
    fn bl3315_debounce_tick_idempotent() {
        let mut d = SearchDebouncer::new();
        let now = Instant::now();
        d.on_input("tok", now);

        let later = now + Duration::from_millis(200);
        assert_eq!(d.tick(later), Some("tok"));
        // Second tick returns None (already fired).
        assert!(d.tick(later).is_none());
    }

    #[test]
    fn bl3315_debounce_reset_clears_state() {
        let mut d = SearchDebouncer::new();
        let now = Instant::now();
        d.on_input("tok", now);
        d.reset();
        assert!(d.pending().is_empty());
        assert!(d.tick(now + Duration::from_secs(1)).is_none());
    }

    // -- Add feedback -----------------------------------------------------

    #[test]
    fn bl3315_feedback_visible_within_80ms() {
        let mut f = AddFeedback::new();
        let now = Instant::now();
        f.trigger(now);
        assert!(f.is_visible(now));
        assert!(f.is_visible(now + Duration::from_millis(79)));
    }

    #[test]
    fn bl3315_feedback_done_after_80ms() {
        let mut f = AddFeedback::new();
        let now = Instant::now();
        f.trigger(now);
        assert!(
            f.is_done(now + Duration::from_millis(80)),
            "BL3315: feedback must complete within 80 ms"
        );
    }

    #[test]
    fn bl3315_feedback_not_visible_before_trigger() {
        let f = AddFeedback::new();
        assert!(!f.is_visible(Instant::now()));
    }

    // -- Empty state ------------------------------------------------------

    #[test]
    fn bl3315_empty_state_shown_for_no_matches_after_debounce() {
        assert!(show_empty_state("xyzzy", &[], true));
    }

    #[test]
    fn bl3315_empty_state_not_shown_before_debounce() {
        assert!(!show_empty_state("xyzzy", &[], false));
    }

    #[test]
    fn bl3315_empty_state_not_shown_with_results() {
        let results = vec![SearchResult {
            tz_id: "Asia/Tokyo".into(),
            name: "Tokyo".into(),
            score: 90,
            population: 37_400_000,
        }];
        assert!(!show_empty_state("tok", &results, true));
    }

    #[test]
    fn bl3315_empty_state_not_shown_for_empty_query() {
        assert!(!show_empty_state("", &[], true));
        assert!(!show_empty_state("   ", &[], true));
    }

    // -- Full workflow: type "tok", verify Tokyo first --------------------

    #[test]
    fn bl3315_type_tok_verify_tokyo_first() {
        let mut debouncer = SearchDebouncer::new();
        let t0 = Instant::now();

        // Simulate typing "tok" character by character.
        debouncer.on_input("t", t0);
        debouncer.on_input("to", t0 + Duration::from_millis(50));
        debouncer.on_input("tok", t0 + Duration::from_millis(100));

        // Before debounce: no results yet.
        assert!(debouncer.tick(t0 + Duration::from_millis(150)).is_none());

        // After debounce: search fires.
        let query = debouncer
            .tick(t0 + Duration::from_millis(300))
            .expect("BL3315: debounce must fire after 200 ms");
        let results = search_cities(query);
        assert_eq!(
            results[0].name, "Tokyo",
            "BL3315: 'tok' search must return Tokyo first"
        );
    }

    // -- Full workflow: select adds clock within 80 ms --------------------

    #[test]
    fn bl3315_select_adds_clock_within_80ms() {
        let mut feedback = AddFeedback::new();
        let now = Instant::now();

        // Simulate selecting Tokyo.
        feedback.trigger(now);

        // Feedback is visible immediately (within 80 ms budget).
        assert!(
            feedback.is_visible(now),
            "BL3315: add feedback must be visible instantly"
        );
        assert!(
            feedback.is_visible(now + Duration::from_millis(79)),
            "BL3315: feedback must remain visible within 80 ms window"
        );
    }

    // -- Full workflow: gibberish shows empty state after debounce --------

    #[test]
    fn bl3315_gibberish_shows_empty_state_after_debounce() {
        let mut debouncer = SearchDebouncer::new();
        let t0 = Instant::now();

        debouncer.on_input("xyzzy_qwerty", t0);

        // Before debounce: no empty state.
        assert!(!show_empty_state(debouncer.pending(), &[], false));

        // After debounce: empty state shown.
        let _ = debouncer.tick(t0 + Duration::from_millis(200));
        let results = search_cities(debouncer.pending());
        assert!(
            show_empty_state(debouncer.pending(), &results, debouncer.ready),
            "BL3315: gibberish must show empty state after debounce"
        );
    }

    // -- City table -------------------------------------------------------

    #[test]
    fn bl3315_city_table_has_entries() {
        assert!(
            CITY_TABLE.len() >= 20,
            "BL3315: city table must have at least 20 entries"
        );
    }

    #[test]
    fn bl3315_city_population_lookup() {
        assert_eq!(city_population("Asia/Tokyo"), 37_400_000);
        assert_eq!(city_population("Fake/Zone"), 0);
    }
}