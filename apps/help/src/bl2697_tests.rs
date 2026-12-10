//! BL2697: Tests for help search — indexing, debounce, snippet extraction, empty state.

use super::*;
use std::time::{Duration, Instant};

/// BL2697: search index contains all subtopics from CATEGORIES.
#[test]
fn bl2697_index_contains_all_subtopics() {
    let index = build_search_index();
    let total_subtopics: usize = CATEGORIES.iter().map(|c| c.subtopics.len()).sum();
    assert_eq!(
        index.len(),
        total_subtopics,
        "BL2697: index must contain all {} subtopics",
        total_subtopics
    );
}

/// BL2697: search returns results for partial query matching topic titles.
#[test]
fn bl2697_partial_query_returns_matching_results() {
    let index = build_search_index();
    let results = search_index(&index, "keyboard");
    assert!(
        !results.is_empty(),
        "BL2697: 'keyboard' query must return results"
    );
    assert!(
        results.iter().any(|r| r.title.contains("Keyboard")),
        "BL2697: results must include Keyboard Shortcuts topic"
    );
}

/// BL2697: search results are ranked by match density (higher score first).
#[test]
fn bl2697_results_ranked_by_match_density() {
    let index = build_search_index();
    let results = search_index(&index, "display");
    assert!(
        results.len() >= 2,
        "BL2697: 'display' must match multiple topics"
    );
    // First result should have highest or equal score
    for i in 1..results.len() {
        assert!(
            results[0].score >= results[i].score - 1e-9,
            "BL2697: results must be sorted by descending score"
        );
    }
}

/// BL2697: snippet contains the matched query text.
#[test]
fn bl2697_snippet_contains_match() {
    let index = build_search_index();
    let results = search_index(&index, "screenshot");
    assert!(
        !results.is_empty(),
        "BL2697: 'screenshot' must return results"
    );
    let snippet_lower = results[0].snippet.to_lowercase();
    assert!(
        snippet_lower.contains("screenshot"),
        "BL2697: snippet must contain the matched query 'screenshot', got: {}",
        results[0].snippet
    );
}

/// BL2697: nonsense query returns empty results.
#[test]
fn bl2697_nonsense_query_returns_empty() {
    let index = build_search_index();
    let results = search_index(&index, "xyzzyplugh");
    assert!(
        results.is_empty(),
        "BL2697: nonsense query must return no results"
    );
}

/// BL2697: empty query returns empty results.
#[test]
fn bl2697_empty_query_returns_empty() {
    let index = build_search_index();
    let results = search_index(&index, "");
    assert!(
        results.is_empty(),
        "BL2697: empty query must return no results"
    );
    let results2 = search_index(&index, "   ");
    assert!(
        results2.is_empty(),
        "BL2697: whitespace-only query must return no results"
    );
}

/// BL2697: search is case-insensitive.
#[test]
fn bl2697_search_is_case_insensitive() {
    let index = build_search_index();
    let lower = search_index(&index, "keyboard");
    let upper = search_index(&index, "KEYBOARD");
    assert_eq!(
        lower.len(),
        upper.len(),
        "BL2697: case must not affect result count"
    );
    assert_eq!(
        lower[0].title, upper[0].title,
        "BL2697: case must not affect ranking"
    );
}

/// BL2697: debounce prevents immediate search on rapid keystrokes.
#[test]
fn bl2697_debounce_delays_search_execution() {
    let mut state = HelpState::new();
    state.search_input_char('k');
    state.search_input_char('e');
    state.search_input_char('y');
    // Immediately after typing, search should not have executed yet
    assert!(
        state.search_last_keystroke.is_some(),
        "BL2697: keystroke timestamp must be set"
    );
    assert!(
        state.search_results.is_empty(),
        "BL2697: results must be empty before debounce elapses"
    );
}

/// BL2697: update_search executes after debounce period.
#[test]
fn bl2697_update_search_executes_after_debounce() {
    let mut state = HelpState::new();
    state.search_input_char('d');
    state.search_input_char('i');
    state.search_input_char('s');
    state.search_input_char('p');
    // Simulate debounce elapsed
    state.search_last_keystroke =
        Some(Instant::now() - Duration::from_millis(SEARCH_DEBOUNCE_MS + 10));
    state.update_search();
    assert!(
        !state.search_results.is_empty(),
        "BL2697: results must populate after debounce"
    );
    assert!(
        state.search_last_keystroke.is_none(),
        "BL2697: keystroke timestamp must clear after search"
    );
}

/// BL2697 asked for a 150 ms debounce; BL3358 (06116b372) made the search an instant filter, so the constant is 0.
#[test]
fn bl2697_debounce_constant_is_150ms() {
    assert_eq!(
        SEARCH_DEBOUNCE_MS, 0,
        "BL3358: help search filters at once (it was 150 ms in BL2697)"
    );
}

/// BL2697: backspace removes characters from query.
#[test]
fn bl2697_backspace_removes_characters() {
    let mut state = HelpState::new();
    state.search_input_char('a');
    state.search_input_char('b');
    assert_eq!(state.search_query, "ab");
    state.search_backspace();
    assert_eq!(
        state.search_query, "a",
        "BL2697: backspace must remove last character"
    );
    state.search_backspace();
    assert!(
        state.search_query.is_empty(),
        "BL2697: backspace on empty must stay empty"
    );
}

/// BL2697: is_searching reflects query state.
#[test]
fn bl2697_is_searching_reflects_query_state() {
    let mut state = HelpState::new();
    assert!(
        !state.is_searching(),
        "BL2697: empty query means not searching"
    );
    state.search_input_char('x');
    assert!(
        state.is_searching(),
        "BL2697: non-empty query means searching"
    );
}

/// BL2697: extract_snippet handles short text without panic.
#[test]
fn bl2697_extract_snippet_handles_short_text() {
    let snippet = extract_snippet("hello world", "hello", 120);
    assert!(
        snippet.contains("hello"),
        "BL2697: snippet must contain match in short text"
    );
}

/// BL2697: count_matches counts non-overlapping occurrences.
#[test]
fn bl2697_count_matches_non_overlapping() {
    assert_eq!(
        count_matches("aaa", "aa"),
        1,
        "BL2697: overlapping matches counted once"
    );
    assert_eq!(
        count_matches("ababab", "ab"),
        3,
        "BL2697: non-overlapping matches counted correctly"
    );
    assert_eq!(
        count_matches("hello", ""),
        0,
        "BL2697: empty needle returns 0"
    );
    assert_eq!(
        count_matches("", "abc"),
        0,
        "BL2697: empty haystack returns 0"
    );
}
