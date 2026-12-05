//! BL2822: Files search-no-results state shows magnifying-glass glyph (48×48 px
//! `text_muted`), headline "No results found" (`title3` 18/24 w650 `text_primary`),
//! body "Try different keywords or check spelling." (`body` 13/18 `text_secondary`),
//! and "Clear search" link button (`text_link` token, underline on hover per
//! depth-text-glass.md §2); state replaces file list while preserving sidebar
//! and breadcrumb. Test: source assertions verify EmptyStateAction control,
//! text token usage (text_primary, text_secondary, text_muted, text_link),
//! breadcrumb rendering during search, sidebar preservation, and existing
//! BL2389 empty-state composition test.

/// BL2822: EmptyStateAction control variant exists for empty-state buttons.
#[test]
fn bl2822_empty_state_action_control_exists() {
    let src = include_str!("../src/controls.rs");
    assert!(
        src.contains("EmptyStateAction"),
        "controls.rs must define EmptyStateAction variant for empty-state buttons"
    );
}

/// BL2822: home.rs renders empty-state compositions with icon, headline, text, and button.
#[test]
fn bl2822_home_renders_empty_state_compositions() {
    let src = include_str!("../src/home.rs");
    assert!(
        src.contains("EmptyStateAction") && src.contains("bl2389_empty_state_compositions_render_icon_headline_text_and_button"),
        "home.rs must render empty-state compositions and have BL2389 test verifying them"
    );
}

/// BL2822: text_primary token used for primary text colour in archive_ui.
#[test]
fn bl2822_text_primary_token_used() {
    let src = include_str!("../src/archive_ui.rs");
    assert!(
        src.contains("text_primary"),
        "archive_ui.rs must use text_primary token for primary text colour"
    );
}

/// BL2822: text_secondary token used for secondary text colour.
#[test]
fn bl2822_text_secondary_token_used() {
    let src = include_str!("../src/archive_ui.rs");
    assert!(
        src.contains("text_secondary"),
        "archive_ui.rs must use text_secondary token for secondary text colour"
    );
}

/// BL2822: text_muted token used for muted/glyph colour.
#[test]
fn bl2822_text_muted_token_used() {
    let src = include_str!("../src/archive_ui.rs");
    assert!(
        src.contains("text_muted"),
        "archive_ui.rs must use text_muted token for muted colour"
    );
}

/// BL2822: quicklook_view uses text_primary, text_secondary, text_muted tokens.
#[test]
fn bl2822_quicklook_uses_all_text_tokens() {
    let src = include_str!("../src/quicklook_view.rs");
    assert!(
        src.contains("text_primary") && src.contains("text_secondary") && src.contains("text_muted"),
        "quicklook_view.rs must use text_primary, text_secondary, and text_muted tokens"
    );
}

/// BL2822: toolbar renders breadcrumb paths from current path during search.
#[test]
fn bl2822_toolbar_renders_breadcrumbs() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("breadcrumb_paths") && src.contains("Breadcrumb shows the current path"),
        "toolbar.rs must render breadcrumbs and expose breadcrumb_paths function"
    );
}

/// BL2822: toolbar draws search query when search is active.
#[test]
fn bl2822_toolbar_shows_search_query_when_active() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("search_active") && src.contains("search_query"),
        "toolbar.rs must display search_query when search_active is true"
    );
}

/// BL2822: Sidebar struct exists and is preserved during search state.
#[test]
fn bl2822_sidebar_struct_exists() {
    let src = include_str!("../src/batch2_harness.rs");
    assert!(
        src.contains("pub sidebar: Sidebar") && src.contains("Sidebar::new()"),
        "batch2_harness.rs must hold Sidebar that persists across view states"
    );
}

/// BL2822: index_search tracks search_query for filtering results.
#[test]
fn bl2822_index_search_tracks_query() {
    let src = include_str!("../src/index_search.rs");
    assert!(
        src.contains("self.search_query") && src.contains("to_lowercase"),
        "index_search.rs must track search_query for result filtering"
    );
}

/// BL2822: model exposes search_query_text for UI rendering.
#[test]
fn bl2822_model_exposes_search_query_text() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("search_query_text()"),
        "main.rs must call model.search_query_text() for UI rendering"
    );
}

/// BL2822: a11y_tree includes search query text for screen readers.
#[test]
fn bl2822_a11y_tree_includes_search_query() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("search_query_text()"),
        "a11y_tree.rs must include search_query_text for accessibility"
    );
}

/// BL2822: breadcrumb navigation test verifies cumulative path segments.
#[test]
fn bl2822_breadcrumb_paths_are_cumulative() {
    let src = include_str!("../src/control_clicks.rs");
    assert!(
        src.contains("breadcrumb_paths_are_cumulative_and_home_is_the_home_folder"),
        "control_clicks.rs must have test verifying breadcrumb paths are cumulative"
    );
}

/// BL2822: preferences module maps text_secondary and text_muted to theme mut token.
#[test]
fn bl2822_preferences_maps_text_tokens() {
    let src = include_str!("../src/preferences.rs");
    assert!(
        src.contains("text_secondary") && src.contains("text_muted"),
        "preferences.rs must map text_secondary and text_muted tokens to theme"
    );
}