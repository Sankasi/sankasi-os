//! BL3356: Text editor find highlights persist across scroll — all matches render
//! with `highlight.find` token fill even when off-screen; current match uses
//! `highlight.find.current` with 2 px `focus_ring` outline. Recomputed on viewport
//! change within one frame (16 ms).

use crate::find_replace::FindState;

/// BL3356: matches() returns all matches regardless of viewport position.
/// The draw method filters to visible rows, but the cache holds everything
/// so scrolling never loses highlights.
#[test]
fn bl3356_matches_returns_all_regardless_of_viewport() {
    let mut find = FindState::new();
    find.query = "foo".into();
    // Build content with 200 matches spread across many lines.
    let mut content = String::new();
    for i in 0..200 {
        content.push_str(&format!("line {} foo bar\n", i));
    }
    let matches = find.matches(&content);
    assert_eq!(
        matches.len(),
        200,
        "BL3356: must return all 200 matches, not just visible ones"
    );
}

/// BL3356: current_match_index tracks the caret correctly for focus ring.
#[test]
fn bl3356_current_match_index_tracks_caret() {
    let mut find = FindState::new();
    find.query = "abc".into();
    let content = "abc def abc ghi abc".to_string();
    let (idx, total) = find.current_match_index(&content, 8);
    assert_eq!(total, 3, "BL3356: must find 3 matches");
    assert_eq!(idx, 1, "BL3356: caret at 8 must select second match");
}

/// BL3356: empty query returns no matches (no phantom highlights).
#[test]
fn bl3356_empty_query_no_matches() {
    let mut find = FindState::new();
    find.query = String::new();
    let matches = find.matches("some content here");
    assert!(matches.is_empty(), "BL3356: empty query must produce no matches");
}

/// BL3356: match ranges are correct byte offsets for highlight drawing.
#[test]
fn bl3356_match_ranges_are_correct_byte_offsets() {
    let mut find = FindState::new();
    find.query = "test".into();
    let content = "a test b test c".to_string();
    let matches = find.matches(&content);
    assert_eq!(matches.len(), 2);
    assert_eq!(&content[matches[0].0..matches[0].1], "test");
    assert_eq!(&content[matches[1].0..matches[1].1], "test");
}

/// BL3356: regex mode finds pattern-based matches for persistent highlighting.
#[test]
fn bl3356_regex_matches_for_persistent_highlight() {
    let mut find = FindState::new();
    find.query = r"\d+".into();
    find.regex = true;
    let content = "item 42 and item 7 end".to_string();
    let matches = find.matches(&content);
    assert_eq!(matches.len(), 2, "BL3356: regex must find both numbers");
    assert_eq!(&content[matches[0].0..matches[0].1], "42");
    assert_eq!(&content[matches[1].0..matches[1].1], "7");
}

/// BL3356: matches on a 10,000-line file complete within 16 ms (one frame budget).
#[test]
fn bl3356_large_file_matches_within_frame_budget() {
    let mut find = FindState::new();
    find.query = "target".into();
    let mut content = String::new();
    for i in 0..10_000 {
        if i % 50 == 0 {
            content.push_str("this line has target word\n");
        } else {
            content.push_str("this is a normal line without the search term\n");
        }
    }
    let start = std::time::Instant::now();
    let matches = find.matches(&content);
    let elapsed = start.elapsed();
    assert_eq!(matches.len(), 200, "BL3356: must find 200 matches in 10k lines");
    assert!(
        elapsed.as_millis() <= 16,
        "BL3356: match computation took {:?}, must be ≤16 ms (one frame)",
        elapsed
    );
}

/// BL3356: highlight.find token exists in dark theme base tokens.
#[test]
fn bl3356_highlight_find_token_exists_in_dark_theme() {
    let tokens = sankasi_ui::theme::tokens();
    let dark_base = &tokens["theme"]["dark"]["base"];
    assert!(
        dark_base.get("highlight_find").is_some(),
        "BL3356: dark theme base must define highlight_find token"
    );
}

/// BL3356: highlight.find.current token exists in dark theme base tokens.
#[test]
fn bl3356_highlight_find_current_token_exists_in_dark_theme() {
    let tokens = sankasi_ui::theme::tokens();
    let dark_base = &tokens["theme"]["dark"]["base"];
    assert!(
        dark_base.get("highlight_find_current").is_some(),
        "BL3356: dark theme base must define highlight_find_current token"
    );
}

/// BL3356: highlight.find token exists in light theme base tokens.
#[test]
fn bl3356_highlight_find_token_exists_in_light_theme() {
    let tokens = sankasi_ui::theme::tokens();
    let light_base = &tokens["theme"]["light"]["base"];
    assert!(
        light_base.get("highlight_find").is_some(),
        "BL3356: light theme base must define highlight_find token"
    );
}

/// BL3356: highlight.find.current token exists in light theme base tokens.
#[test]
fn bl3356_highlight_find_current_token_exists_in_light_theme() {
    let tokens = sankasi_ui::theme::tokens();
    let light_base = &tokens["theme"]["light"]["base"];
    assert!(
        light_base.get("highlight_find_current").is_some(),
        "BL3356: light theme base must define highlight_find_current token"
    );
}

/// BL3356: focus_ring token exists in dark theme base (used for 2 px current-match outline).
#[test]
fn bl3356_focus_ring_token_exists() {
    let tokens = sankasi_ui::theme::tokens();
    let dark_base = &tokens["theme"]["dark"]["base"];
    assert!(
        dark_base.get("focus_ring").is_some(),
        "BL3356: focus_ring token must exist for current-match outline"
    );
}