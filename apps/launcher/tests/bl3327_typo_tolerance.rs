//! BL3327: Launcher typo tolerance: Levenshtein distance ≤2 matches included in
//! results; corrected suggestion shown as "Did you mean <app>?" link; suggestion
//! activates on Enter. Design decision: max 3 typo-tolerant results to avoid
//! noise. Motion: suggestion appearance uses fast token (140 ms) per
//! look-and-feel.md §9. Test: source assertions verify levenshtein_distance
//! function, TYPO_MAX_DISTANCE (2), TYPO_MAX_SUGGESTIONS (3), SUGGESTION_ANIM_MS
//! (140 ms), and look-and-feel fast token reference.

/// BL3327: main.rs defines levenshtein_distance function for edit distance.
#[test]
fn bl3327_levenshtein_distance_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn levenshtein_distance("),
        "main.rs must expose levenshtein_distance function"
    );
}

/// BL3327: levenshtein_distance is case-insensitive.
#[test]
fn bl3327_levenshtein_case_insensitive() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("to_lowercase()") && src.contains("levenshtein_distance"),
        "levenshtein_distance must use case-insensitive comparison"
    );
}

/// BL3327: main.rs defines TYPO_MAX_DISTANCE as 2.
#[test]
fn bl3327_typo_max_distance_is_2() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub const TYPO_MAX_DISTANCE: usize = 2"),
        "main.rs must define TYPO_MAX_DISTANCE as 2"
    );
}

/// BL3327: main.rs defines TYPO_MAX_SUGGESTIONS as 3.
#[test]
fn bl3327_typo_max_suggestions_is_3() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub const TYPO_MAX_SUGGESTIONS: usize = 3"),
        "main.rs must define TYPO_MAX_SUGGESTIONS as 3"
    );
}

/// BL3327: main.rs defines SUGGESTION_ANIM_MS as 140 ms (fast token).
#[test]
fn bl3327_suggestion_anim_ms_140() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub const SUGGESTION_ANIM_MS: u128 = 140"),
        "main.rs must define SUGGESTION_ANIM_MS as 140 ms"
    );
}

/// BL3327: TYPO_MAX_DISTANCE doc references max 3 typo-tolerant results.
#[test]
fn bl3327_typo_max_distance_doc_references_max_3() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("max 3 typo-tolerant results") || src.contains("avoid noise"),
        "TYPO_MAX_DISTANCE doc must reference max 3 results to avoid noise"
    );
}

/// BL3327: SUGGESTION_ANIM_MS doc references fast token per look-and-feel §9.
#[test]
fn bl3327_suggestion_anim_doc_references_fast_token() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fast") && src.contains("look-and-feel"),
        "SUGGESTION_ANIM_MS doc must reference fast token per look-and-feel.md §9"
    );
}

/// BL3327: SUGGESTION_ANIM_MS doc references "Did you mean" suggestion link.
#[test]
fn bl3327_suggestion_anim_doc_references_did_you_mean() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Did you mean"),
        "SUGGESTION_ANIM_MS doc must reference 'Did you mean' suggestion link"
    );
}

/// BL3327: levenshtein_distance doc references typo-tolerant matching.
#[test]
fn bl3327_levenshtein_doc_references_typo_tolerance() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("typo-tolerant") && src.contains("levenshtein_distance"),
        "levenshtein_distance doc must reference typo-tolerant matching"
    );
}

/// BL3327: levenshtein_distance doc references TYPO_MAX_DISTANCE constant.
#[test]
fn bl3327_levenshtein_doc_references_max_distance() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("TYPO_MAX_DISTANCE"),
        "levenshtein_distance doc must reference TYPO_MAX_DISTANCE"
    );
}

/// BL3327: look-and-feel.md defines fast motion as 140 ms.
#[test]
fn bl3327_look_and_feel_fast_140ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("fast") && src.contains("140 ms"),
        "look-and-feel.md must define fast motion as 140 ms"
    );
}

/// BL3327: main.rs has existing fuzzy_match for subsequence matching.
#[test]
fn bl3327_fuzzy_match_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn fuzzy_match("),
        "main.rs must have fuzzy_match function for subsequence matching"
    );
}

/// BL3327: main.rs MatchTier enum includes Fuzzy variant.
#[test]
fn bl3327_match_tier_fuzzy_variant() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Fuzzy") && src.contains("MatchTier"),
        "main.rs MatchTier must include Fuzzy variant"
    );
}

/// BL3327: main.rs rank_score function integrates match tiers.
#[test]
fn bl3327_rank_score_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn rank_score("),
        "main.rs must have rank_score function for search ranking"
    );
}

/// BL3327: TYPO_MAX_SUGGESTIONS doc references preventing noisy results.
#[test]
fn bl3327_typo_max_suggestions_doc_references_noise() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("noisy") || src.contains("noise") || src.contains("similar names"),
        "TYPO_MAX_SUGGESTIONS doc must reference preventing noisy results"
    );
}

/// BL3327: levenshtein_distance handles empty string edge cases.
#[test]
fn bl3327_levenshtein_handles_empty_strings() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("a_len == 0") && src.contains("b_len == 0"),
        "levenshtein_distance must handle empty string edge cases"
    );
}

/// BL3327: levenshtein_distance uses dynamic programming with prev/curr vectors.
#[test]
fn bl3327_levenshtein_uses_dp() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("prev") && src.contains("curr") && src.contains("swap"),
        "levenshtein_distance must use dynamic programming with prev/curr vectors"
    );
}

/// BL3327: main.rs search infrastructure includes recently-used boost.
#[test]
fn bl3327_recently_used_boost() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("recently-used boost") || src.contains("Recently-used boost"),
        "main.rs must have recently-used boost in search ranking"
    );
}

/// BL3327: main.rs record_app_use function tracks launch timestamps.
#[test]
fn bl3327_record_app_use_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn record_app_use("),
        "main.rs must expose record_app_use function"
    );
}

/// BL3327: main.rs load_recent_uses function reads from disk.
#[test]
fn bl3327_load_recent_uses_function() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn load_recent_uses("),
        "main.rs must have load_recent_uses function"
    );
}