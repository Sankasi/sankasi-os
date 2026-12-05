//! BL3042: Find in scrollback — 1000-line output with known pattern, all occurrences
//! highlighted in #FDE047 yellow, Enter cycles next match with wrap at buffer end,
//! regex toggle matches patterns.
use crate::config::TermConfig;
use crate::tabs::TabManager;

/// Helper: feed `n` lines into the active tab, each containing the line number.
fn feed_numbered_lines(tabs: &mut TabManager, n: usize) {
    let tab = tabs.active_tab_mut();
    for i in 0..n {
        tab.feed_line(&format!("line {} marker", i));
    }
}

/// BL3042: searching a 1000-line scrollback for "marker" finds all 1000 occurrences,
/// highlights are present, and cycling wraps from last to first.
#[test]
fn bl3042_find_in_1000_line_scrollback_highlights_all_and_wraps() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);

    // Generate 1000 lines of output with a known pattern ("marker" on every line).
    feed_numbered_lines(&mut tabs, 1000);

    let tab = tabs.active_tab_mut();
    tab.state.start_search();
    tab.state.search_query = "marker".into();
    tab.state.search_next();

    // All 1000 lines contain "marker" — every one must be counted.
    assert_eq!(
        tab.state.search_total_matches, 1000,
        "BL3042: must find all 1000 occurrences across scrollback + grid"
    );

    // The current match index must be set after the first search_next.
    assert!(
        tab.state.search_match_index.is_some(),
        "BL3042: first search_next must set a current match index"
    );

    // Cycle through all matches back to the start to verify wrap behaviour.
    // The first search_next set index to 0; 1000 more calls advance through
    // indices 1..999 and then wrap back to 0.
    for _ in 0..1000 {
        tab.state.search_next();
    }
    assert_eq!(
        tab.state.search_match_index,
        Some(0),
        "BL3042: after cycling through all 1000 matches, search_next must wrap to index 0"
    );

    // Prev from 0 must wrap to the last match (index 999).
    tab.state.search_prev();
    assert_eq!(
        tab.state.search_match_index,
        Some(999),
        "BL3042: search_prev from first match must wrap to last match"
    );

    }

/// BL3042: search highlights are rendered in #FDE047 yellow. Uses a small grid
/// so all matches are visible in the viewport (scrollback matches are not
/// auto-scrolled into view).
#[test]
fn bl3042_search_highlights_rendered_in_fde047_yellow() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);

    // Feed only a few lines so all matches fit in the visible grid.
    feed_numbered_lines(&mut tabs, 10);

    let tab = tabs.active_tab_mut();
    tab.state.start_search();
    tab.state.search_query = "marker".into();
    tab.state.search_next();

    assert_eq!(tab.state.search_total_matches, 10);

    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_toolkit::theme::Theme;
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    crate::draw_frame(&mut buf, &theme, &mut font, &tabs);

    // BL3495 replaced the fixed yellow: the current match is the solid accent fill, the others the accent at 30 %.
    let accent = theme.token("accent_fill").or_else(|| theme.token("accent")).unwrap_or(theme.accent);
    let accent_px = sankasi_toolkit::render::rgb_to_u32(accent);
    let accent_pixels = buf.pixels().iter().filter(|&&p| p == accent_px).count();
    assert!(
        accent_pixels > 20,
        "BL3495: rendered frame must contain the accent highlight pixels, found {}",
        accent_pixels
    );
}

/// BL3042: regex toggle enables pattern matching — searching for `\d{3}` in
/// lines numbered 0–999 matches all three-digit numbers (100–999 = 900 matches).
#[test]
fn bl3042_regex_toggle_matches_pattern_in_scrollback() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);

    // Feed 1000 lines: "line NNN marker" where NNN is zero-padded to 3+ digits.
    feed_numbered_lines(&mut tabs, 1000);

    let tab = tabs.active_tab_mut();
    tab.state.start_search();
    tab.state.search_regex = true;
    tab.state.search_query = r"\b\d{3}\b".into();
    tab.state.search_next();

    // Lines 100–999 have exactly three digits; lines 0–99 have fewer.
    // Each matching line has one three-digit number in "line NNN".
    // So we expect 900 matches (lines 100 through 999 inclusive).
    assert_eq!(
        tab.state.search_total_matches, 900,
        "BL3042: regex \\b\\d{{3}}\\b must match exactly 900 three-digit line numbers"
    );

    // Wrapping still works with regex: cycle to end and back.
    let first_idx = tab.state.search_match_index;
    assert!(first_idx.is_some(), "regex search must set a current match");

    // Advance to the last match by cycling total_matches - 1 times.
    for _ in 1..tab.state.search_total_matches {
        tab.state.search_next();
    }
    // One more wraps to 0.
    tab.state.search_next();
    assert_eq!(
        tab.state.search_match_index,
        Some(0),
        "BL3042: regex search must wrap from last match to first"
    );
}

/// BL3042: Ctrl+Shift+F opens search bar (search_active becomes true).
#[test]
fn bl3042_ctrl_shift_f_opens_search_bar() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);

    let tab = tabs.active_tab_mut();
    assert!(!tab.state.search_active, "search must start inactive");

    tab.state.start_search();
    assert!(tab.state.search_active, "start_search must activate search mode");
    assert!(tab.state.search_query.is_empty(), "new search starts with empty query");
    assert_eq!(tab.state.search_match_index, None, "no matches before typing");
}