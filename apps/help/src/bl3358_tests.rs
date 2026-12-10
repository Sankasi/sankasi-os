//! BL3358: Tests for help search enhancements — instant filtering (≤50 ms),
//! breadcrumb paths, empty state, and content crossfade animation.

use super::*;
use sankasi_toolkit::render::Renderer;
use std::time::{Duration, Instant};

/// BL3358: Build a 100-topic index for latency testing.
/// Creates 10 categories × 10 subtopics each = 100 topics.
fn build_100_topic_index() -> Vec<IndexEntry> {
    let mut entries = Vec::with_capacity(100);
    for ci in 0..10 {
        for si in 0..10 {
            let title = format!("Topic {}-{}", ci, si);
            let text =
                format!(
                "Category {} Subtopic {} content about feature {} with details on usage pattern {}",
                ci, si, ci * 10 + si, si
            );
            entries.push(IndexEntry {
                cat_index: ci,
                sub_index: si,
                title: title.clone(),
                text_lower: text.to_lowercase(),
                text_original: text,
            });
        }
    }
    entries
}

/// BL3358: 3-char query over 100-topic index filters within 50 ms per keystroke.
#[test]
fn bl3358_filter_latency_within_50ms_over_100_topics() {
    let index = build_100_topic_index();
    assert_eq!(index.len(), 100, "BL3358: test index must have 100 topics");

    // Simulate typing "top" one character at a time, measuring each filter.
    let queries = ["t", "to", "top"];
    for q in &queries {
        let start = Instant::now();
        let results = search_index(&index, q);
        let elapsed = start.elapsed();
        assert!(
            elapsed <= Duration::from_millis(50),
            "BL3358: filter for '{}' took {:?}, must be ≤50 ms (got {} results)",
            q,
            elapsed,
            results.len()
        );
    }
}

/// BL3358: SEARCH_DEBOUNCE_MS is 0 for instant filtering.
#[test]
fn bl3358_debounce_is_zero_for_instant_filter() {
    assert_eq!(
        SEARCH_DEBOUNCE_MS, 0,
        "BL3358: debounce must be 0 ms for instant filtering"
    );
}

/// BL3358: update_search executes immediately with zero debounce.
#[test]
fn bl3358_update_search_executes_immediately() {
    let mut state = HelpState::new();
    state.search_input_char('k');
    state.search_input_char('e');
    state.search_input_char('y');
    // With 0 ms debounce, update_search should execute immediately.
    state.update_search();
    assert!(
        !state.search_results.is_empty(),
        "BL3358: results must populate immediately with 0 ms debounce"
    );
    assert!(
        state.search_last_keystroke.is_none(),
        "BL3358: keystroke timestamp must clear after immediate search"
    );
}

/// BL3358: SearchResult contains breadcrumb path in "Category > Title" format.
#[test]
fn bl3358_search_result_has_breadcrumb_path() {
    let index = build_search_index();
    let results = search_index(&index, "keyboard");
    assert!(
        !results.is_empty(),
        "BL3358: 'keyboard' must return results"
    );
    let r = &results[0];
    assert!(
        r.breadcrumb.contains(BREADCRUMB_SEP),
        "BL3358: breadcrumb must contain '{}' separator, got: '{}'",
        BREADCRUMB_SEP,
        r.breadcrumb
    );
    // Breadcrumb should start with category name.
    assert!(
        r.breadcrumb.starts_with("Getting Started"),
        "BL3358: Keyboard Shortcuts breadcrumb should start with 'Getting Started', got: '{}'",
        r.breadcrumb
    );
}

/// BL3358: clearing query shows empty state when no results match.
#[test]
fn bl3358_empty_state_on_no_matches() {
    let mut state = HelpState::new();
    // Type nonsense that matches nothing.
    for ch in "xyzzyplugh".chars() {
        state.search_input_char(ch);
    }
    state.update_search();
    assert!(
        state.search_results.is_empty(),
        "BL3358: nonsense query must yield no results"
    );
    assert!(
        state.is_searching(),
        "BL3358: must still be in searching state"
    );

    // Draw and verify empty state text is rendered (muted colour pixels in sidebar).
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    state.draw(&mut buf, &theme, &mut font);

    // The empty state message "No matching topics" should be drawn in the sidebar area.
    // Verify by checking that muted-colour pixels exist in the sidebar region below CONTENT_PAD.
    let muted = theme
        .token("text_secondary")
        .or_else(|| theme.token("muted"))
        .unwrap_or(theme.mut_);
    let muted_u32 = ((muted[0] as u32) << 16) | ((muted[1] as u32) << 8) | (muted[2] as u32);
    let stride = buf.size_px().0 as usize;
    let mut muted_pixels = 0u32;
    for py in CONTENT_PAD as u32..200 {
        for px in 0..SIDEBAR_W as u32 {
            if buf.pixels()[py as usize * stride + px as usize] == muted_u32 {
                muted_pixels += 1;
            }
        }
    }
    assert!(
        muted_pixels > 10,
        "BL3358: empty state must render 'No matching topics' in muted colour (found {} muted pixels)",
        muted_pixels
    );
}

/// BL3358: selecting a search result triggers content crossfade.
#[test]
fn bl3358_select_result_triggers_crossfade() {
    let mut state = HelpState::new();
    // Search for something with results.
    for ch in "display".chars() {
        state.search_input_char(ch);
    }
    state.update_search();
    assert!(
        !state.search_results.is_empty(),
        "BL3358: 'display' must return results"
    );

    // Select first result's topic.
    let r = &state.search_results[0];
    let (ci, si) = (r.cat_index, r.sub_index);
    state.select_subtopic(ci, si);

    // Crossfade should have started.
    assert!(
        state.content_fade_start.is_some(),
        "BL3358: selecting a result must set content_fade_start"
    );
    assert!(
        state.content_fade_animating(),
        "BL3358: crossfade must be animating immediately after selection"
    );
}

/// BL3358: content crossfade completes within 140 ms (fast token).
#[test]
fn bl3358_crossfade_completes_within_140ms() {
    let mut state = HelpState::new();
    state.select_subtopic(0, 0);
    assert!(
        state.content_fade_start.is_some(),
        "BL3358: fade must start on selection"
    );

    // Simulate 140 ms elapsed.
    state.content_fade_start =
        Some(Instant::now() - Duration::from_millis(HelpState::CONTENT_FADE_MS));
    assert!(
        !state.content_fade_animating(),
        "BL3358: crossfade must complete after {} ms",
        HelpState::CONTENT_FADE_MS
    );
    assert_eq!(
        state.content_fade_progress(),
        1.0,
        "BL3358: progress must be 1.0 after fade duration"
    );
}

/// BL3358: content_fade_progress returns fractional value during animation.
#[test]
fn bl3358_crossfade_progress_is_fractional_during_animation() {
    let mut state = HelpState::new();
    state.select_subtopic(0, 0);
    // Set fade start to half the duration ago.
    state.content_fade_start =
        Some(Instant::now() - Duration::from_millis(HelpState::CONTENT_FADE_MS / 2));
    let progress = state.content_fade_progress();
    assert!(
        progress > 0.0 && progress < 1.0,
        "BL3358: progress must be between 0 and 1 during animation, got {}",
        progress
    );
}

/// BL3358: CONTENT_FADE_MS constant is 140 (fast token).
#[test]
fn bl3358_content_fade_ms_is_140() {
    assert_eq!(
        HelpState::CONTENT_FADE_MS,
        140,
        "BL3358: content fade must use fast token (140 ms)"
    );
}

/// BL3358: breadcrumb separator constant is " > ".
#[test]
fn bl3358_breadcrumb_separator_format() {
    assert_eq!(
        BREADCRUMB_SEP, " > ",
        "BL3358: breadcrumb separator must be ' > '"
    );
}

/// BL3358: search_selected resets on query change.
#[test]
fn bl3358_search_selected_resets_on_query_change() {
    let mut state = HelpState::new();
    state.search_selected = Some(2);
    state.search_input_char('a');
    assert!(
        state.search_selected.is_none(),
        "BL3358: search_selected must reset on input"
    );

    state.search_selected = Some(1);
    state.search_backspace();
    assert!(
        state.search_selected.is_none(),
        "BL3358: search_selected must reset on backspace"
    );
}
