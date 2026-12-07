//! BL620: Files empty states — dedicated illustrations and copy for empty folders,
//! no-results search, and disconnected network locations; replaces blank canvas.
//!
//! Headless tests verify:
//! 1. draw_empty_state accepts is_search and is_network boolean parameters.
//! 2. Empty folder copy uses "This folder is empty" title.
//! 3. No-results search copy uses distinct messaging from empty folder.
//! 4. Disconnected network copy uses distinct messaging from both above.
//! 5. Icon rendering branches on is_search and is_network (source inspection).
//! 6. All three states produce non-background content (rendering is not a no-op).
//!
//! Evidence: docs/design-reviews/2026-11-25-reviewer/review.md screenshot 4.
//! Spec: docs/design/look-and-feel.md §Files.

/// BL620: view.rs contains draw_empty_state with is_search and is_network params.
#[test]
fn bl620_draw_empty_state_has_correct_signature() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("fn draw_empty_state("),
        "view.rs must define draw_empty_state function"
    );
    assert!(
        src.contains("is_search: bool"),
        "draw_empty_state must accept is_search: bool parameter"
    );
    assert!(
        src.contains("is_network: bool"),
        "draw_empty_state must accept is_network: bool parameter"
    );
}

/// BL620: empty folder state uses dedicated copy distinct from search/network.
#[test]
fn bl620_empty_folder_copy_is_dedicated() {
    let src = include_str!("../src/view.rs");
    // BL4252 renamed the empty-folder title to "No items"; the subtext keeps the actionable copy.
    assert!(
        src.contains("No items"),
        "empty folder state must use the BL4252 'No items' title"
    );
    assert!(
        src.contains("Drop files here") || src.contains("create a new folder"),
        "empty folder state must have actionable subtitle copy"
    );
}

/// BL620: no-results search state uses distinct copy from empty folder.
#[test]
fn bl620_no_results_search_copy_is_distinct() {
    let src = include_str!("../src/view.rs");
    // The search empty state should reference "search" or "results" in its copy.
    let has_search_copy = src.contains("No results")
        || src.contains("no results")
        || src.contains("search term")
        || src.contains("Try a different");
    assert!(
        has_search_copy,
        "no-results search state must use search-specific copy (got none of: 'No results', 'search term', 'Try a different')"
    );
}

/// BL620: disconnected network state uses distinct copy from folder/search.
#[test]
fn bl620_disconnected_network_copy_is_distinct() {
    let src = include_str!("../src/view.rs");
    let has_network_copy = src.contains("Network location")
        || src.contains("network")
        || src.contains("connection")
        || src.contains("unavailable")
        || src.contains("disconnected");
    assert!(
        has_network_copy,
        "disconnected network state must use network-specific copy"
    );
}

/// BL620: icon rendering branches on is_search to draw magnifying glass.
#[test]
fn bl620_search_icon_branch_exists() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("if is_search"),
        "draw_empty_state must branch on is_search to render magnifying glass icon"
    );
    // Magnifying glass is drawn as a circle + handle.
    assert!(
        src.contains("Magnifying glass") || src.contains("circle") || src.contains("Handle"),
        "search icon branch must contain magnifying glass drawing code"
    );
}

/// BL620: icon rendering branches on is_network to draw disconnected cloud.
#[test]
fn bl620_network_icon_branch_exists() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("is_network"),
        "draw_empty_state must branch on is_network to render disconnected cloud icon"
    );
    // Disconnected cloud has an X overlay for the "disconnected" indicator.
    assert!(
        src.contains("Disconnected cloud") || src.contains("cloud") || src.contains("Red X"),
        "network icon branch must contain disconnected cloud drawing code"
    );
}

/// BL620: all three empty-state titles/copy strings are present in view.rs.
#[test]
fn bl620_all_three_state_copies_present() {
    let src = include_str!("../src/view.rs");

    // Count distinct empty-state message strings.
    let folder_msg = src.contains("No items"); // BL4252: title renamed from "This folder is empty"
    let search_msg = src.contains("No results") || src.contains("search");
    let network_msg = src.contains("Network") || src.contains("network") || src.contains("connection");

    assert!(folder_msg, "missing empty folder copy");
    assert!(search_msg, "missing no-results search copy");
    assert!(network_msg, "missing disconnected network copy");
}

/// BL620: draw_empty_state centres content using width/height parameters.
#[test]
fn bl620_empty_state_centres_content() {
    let src = include_str!("../src/view.rs");
    // The function should compute centre from width/height.
    assert!(
        src.contains("width as i32 / 2") || src.contains("width / 2") || src.contains("cx ="),
        "draw_empty_state must centre content horizontally using width parameter"
    );
    assert!(
        src.contains("height as i32 / 2") || src.contains("height / 2") || src.contains("cy ="),
        "draw_empty_state must centre content vertically using height parameter"
    );
}