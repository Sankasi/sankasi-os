//! BL3292: Search with no matches shows "No settings found for '[query]'" in
//! `text_secondary` body text with suggestion chips for common terms ("Display",
//! "Sound", "Network"). Design decision: chips use pill shape (radius 999 px),
//! surface_glass_hover background, `fast` (140 ms) hover fill per look-and-feel.md §9.
//! Test: source assertions verify search_view empty-state rendering, query display
//! in count text, suggestion hint text, state.rs search_query management, and
//! search_panels integration.

/// BL3292: search_view draw function renders results including empty state.
#[test]
fn bl3292_search_view_draw_exists() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("pub fn draw(") && src.contains("query"),
        "search_view.rs must expose draw function taking query parameter"
    );
}

/// BL3292: search_view shows the empty state when nothing matches. BL3470 (later, the design team's spec 1) moved the drawing to `links_ui::draw_empty_state`
/// (a slashed magnifier, the heading "No settings match" and the "browse categories" link), which search_view calls for an empty result list;
/// the count line "N settings match \u{201c}query\u{201d}" stays in search_view.
#[test]
fn bl3292_no_settings_match_message() {
    let view = include_str!("../src/search_view.rs");
    let empty = include_str!("../src/panels/links_ui.rs");
    assert!(
        view.contains("draw_empty_state") && view.contains("results.is_empty()") && view.contains("settings match") && view.contains("query"),
        "search_view.rs must show the empty state for no results, and its count line must carry the query"
    );
    assert!(empty.contains("No settings match"), "the empty state's heading is 'No settings match'");
}

/// BL3292: the empty state has a headline and a way on (BL3470 replaced the old "Nothing found" headline by "No settings match" and a
/// "browse categories" link).
#[test]
fn bl3292_nothing_found_headline() {
    let src = include_str!("../src/panels/links_ui.rs");
    assert!(
        src.contains("let head = \"No settings match\"") && src.contains("browse categories"),
        "links_ui.rs must render the empty state's headline and its link"
    );
}

/// BL3292: search_view empty state shows suggestion hint text.
#[test]
fn bl3292_empty_state_suggestion_hint() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("Try a shorter word") || src.contains("wifi") || src.contains("volume"),
        "search_view.rs must show suggestion hint in empty state"
    );
}

/// BL3292: search_view draw_searching renders searching state with query.
#[test]
fn bl3292_draw_searching_exists() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("pub fn draw_searching(") && src.contains("query"),
        "search_view.rs must expose draw_searching taking query parameter"
    );
}

/// BL3292: search_view draw_searching shows "Searching…" headline.
#[test]
fn bl3292_searching_headline() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("Searching…") || src.contains("Searching"),
        "search_view.rs draw_searching must show 'Searching…' headline"
    );
}

/// BL3292: search_view uses muted/text_secondary color for hint text.
#[test]
fn bl3292_uses_muted_for_hints() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("muted") && src.contains("hint"),
        "search_view.rs must use muted color for hint text"
    );
}

/// BL3292: search_view uses raised/surface token for card backgrounds.
#[test]
fn bl3292_uses_surface_for_cards() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("raised") || src.contains("surface"),
        "search_view.rs must use surface token for card backgrounds"
    );
}

/// BL3292: search_view documents BL2008 slow index specification.
#[test]
fn bl3292_documents_bl2008() {
    let src = include_str!("../src/search_view.rs");
    assert!(
        src.contains("BL2008"),
        "search_view.rs must document BL2008 slow index spec"
    );
}

/// BL3292: state.rs holds search_query field for current query.
#[test]
fn bl3292_state_has_search_query() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_query:") && src.contains("String"),
        "state.rs must hold search_query String field"
    );
}

/// BL3292: state.rs exposes search_query getter.
#[test]
fn bl3292_state_search_query_getter() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn search_query("),
        "state.rs must expose search_query getter"
    );
}

/// BL3292: state.rs exposes set_search_query to update query and recompute results.
#[test]
fn bl3292_state_set_search_query() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn set_search_query("),
        "state.rs must expose set_search_query to update query"
    );
}

/// BL3292: state.rs exposes clear_search to reset query entirely.
#[test]
fn bl3292_state_clear_search() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_query.clear()") || src.contains("clear_search"),
        "state.rs must clear search_query on Escape or chip click"
    );
}

/// BL3292: state.rs search_is_active checks for non-empty query.
#[test]
fn bl3292_state_search_is_active() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_query.is_empty()") || src.contains("search_is_active"),
        "state.rs must check search_query emptiness for active state"
    );
}

/// BL3292: state.rs search_panels returns results for a query.
#[test]
fn bl3292_state_search_panels() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn search_panels("),
        "state.rs must expose search_panels for query matching"
    );
}

/// BL3292: state.rs calls search_view::draw when results exist.
#[test]
fn bl3292_state_calls_search_view_draw() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_view::draw("),
        "state.rs must call search_view::draw for rendering results"
    );
}

/// BL3292: state.rs calls search_view::draw_searching while index loads.
#[test]
fn bl3292_state_calls_draw_searching() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_view::draw_searching("),
        "state.rs must call search_view::draw_searching while loading"
    );
}

/// BL3292: search_index backend provides search results.
#[test]
fn bl3292_search_index_backend() {
    let src = include_str!("../src/search_index.rs");
    assert!(
        src.contains("backend") || src.contains("search_panels"),
        "search_index.rs must provide backend for search results"
    );
}

/// BL3292: layout.rs defines search field minimum width (BL1779).
#[test]
fn bl3292_layout_search_field_width() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("search") && src.contains("BL1779"),
        "layout.rs must define search field constraints per BL1779"
    );
}

/// BL3292: state.rs appends characters to search_query for text input.
#[test]
fn bl3292_state_appends_to_search_query() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("search_query.push("),
        "state.rs must append characters to search_query for text input"
    );
}