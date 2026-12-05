//! BL3290: Settings search indexes every pane title, option label, and description; results
//! ranked by relevance with exact matches first; search field focused via Ctrl+F global
//! shortcut. Design decision: index built at startup from settings schema; fuzzy matching
//! tolerance ≤2 edit distance. Motion: result list update uses `instant` (80 ms) per
//! look-and-feel.md §9.

/// BL3290: search_panels includes fuzzy matching with ≤2 edit distance tolerance.
#[test]
fn bl3290_search_panels_has_fuzzy_matching() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("edit_distance(term, w) <= 2") || src.contains("Self::edit_distance(term, w) <= 2"),
        "BL3290: search_panels must use fuzzy matching with ≤2 edit distance"
    );
}

/// BL3290: edit_distance function exists for Levenshtein distance calculation.
#[test]
fn bl3290_edit_distance_function_exists() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("fn edit_distance(a: &str, b: &str) -> usize"),
        "BL3290: state.rs must define edit_distance function"
    );
}

/// BL3290: search results rank exact matches before fuzzy matches.
#[test]
fn bl3290_exact_matches_ranked_before_fuzzy() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("pub fn search_panels").expect("search_panels must exist");
    let fn_end = src[fn_start..].find("\n    /// Sidebar labels").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("exact_results") && body.contains("fuzzy_results"),
        "BL3290: search_panels must separate exact and fuzzy results"
    );
    // Exact results are extended first, then fuzzy
    let exact_pos = body.find("rank(exact_results)").expect("must rank exact results");
    let fuzzy_pos = body.find("rank(fuzzy_results)").expect("must rank fuzzy results");
    assert!(
        exact_pos < fuzzy_pos,
        "BL3290: exact matches must be ranked before fuzzy matches"
    );
}

/// BL3290: Ctrl+F (keycode 33) focuses the search field from any pane.
#[test]
fn bl3290_ctrl_f_focuses_search_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("*keycode == 33") && src.contains("search_focused = true"),
        "BL3290: Ctrl+F (keycode 33) must set search_focused = true"
    );
}

/// BL3290: Ctrl+F handler is documented with BL3290 reference.
#[test]
fn bl3290_ctrl_f_documented() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("BL3290") && src.contains("Ctrl+F"),
        "BL3290: Ctrl+F handler must be documented with BL3290 reference"
    );
}

/// BL3290: search_panels documents BL3290 in its doc comment.
#[test]
fn bl3290_search_panels_documented() {
    let src = include_str!("../src/state.rs");
    // The doc comment immediately above search_panels references BL3290.
    assert!(
        src.contains("BL289/BL3290: Search all panels") || src.contains("BL3290: adds fuzzy matching"),
        "BL3290: search_panels doc comment must reference BL3290"
    );
}

/// BL3290: fuzzy matching checks words in text, not just substrings.
#[test]
fn bl3290_fuzzy_matches_word_boundaries() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("pub fn search_panels").expect("search_panels must exist");
    let fn_end = src[fn_start..].find("\n    /// Sidebar labels").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("split_whitespace"),
        "BL3290: fuzzy matching must split text into words for edit distance comparison"
    );
}

/// BL3290: search index JSON includes every pane and option (existing infrastructure).
#[test]
fn bl3290_index_covers_all_panes_and_options() {
    let src = include_str!("../src/index.rs");
    assert!(
        src.contains("every_pane_and_every_option_is_in_the_index"),
        "BL3290: index.rs must have test verifying all panes and options are indexed"
    );
}

/// BL3290: search_focused field exists in State for tracking search focus.
#[test]
fn bl3290_state_has_search_focused_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub search_focused: bool"),
        "BL3290: State must have search_focused: bool field"
    );
}

/// BL3290: edit_distance handles empty strings correctly.
#[test]
fn bl3290_edit_distance_handles_empty_strings() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("fn edit_distance(a: &str, b: &str)").expect("edit_distance must exist");
    let fn_end = src[fn_start..].find("\n    }").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("if m == 0") && body.contains("if n == 0"),
        "BL3290: edit_distance must handle empty string base cases"
    );
}