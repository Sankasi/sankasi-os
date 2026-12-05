//! BL1245: Files header stack — merge controls strip, toolbar, FILES label and
//! column header into a clear two-level hierarchy with less height.
//!
//! Evidence: design review 2026-11-27-1014, build e99d912a0. the test machine screenshot.
//! Spec: docs/design/look-and-feel.md §Files.

#[test]
fn bl1245_toolbar_height_defined() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("TOOLBAR_H"),
        "layout.rs must define TOOLBAR_H constant for toolbar height"
    );
}

#[test]
fn bl1245_title_height_defined() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("TITLE_H"),
        "layout.rs must define TITLE_H constant for title row height"
    );
}

#[test]
fn bl1245_top_h_combines_title_and_toolbar() {
    let src = include_str!("../src/layout.rs");
    assert!(
        src.contains("TITLE_H + toolbar_h()") || src.contains("TITLE_H + TOOLBAR_H"),
        "layout.rs top_h() must combine title and toolbar into unified header height"
    );
}

#[test]
fn bl1245_list_header_h_includes_section_and_columns() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("LIST_HEADER_H"),
        "view.rs must define LIST_HEADER_H for section label + column headers"
    );
}

/// BL1245 merges the FILES label into the column-heading level: the list has one 32 px heading row, no separate
/// section-label level above it (the delivered two-level stack is action header + column headings).
#[test]
fn bl1245_files_section_label_is_merged_into_the_column_heading_level() {
    let src = include_str!("../src/view.rs");
    assert!(
        !src.contains("\"FILES\""),
        "view.rs must not render a separate 'FILES' label level above the column headings"
    );
    assert!(
        src.contains("pub const LIST_HEADER_H: i32 = 32;"),
        "the list heading level is one compact 32 px row"
    );
}

#[test]
fn bl1245_column_headers_rendered_with_sort_controls() {
    let src = include_str!("../src/view.rs");
    // Column headers (Name, Size, Type, Modified) are sort controls.
    assert!(
        src.contains("\"Name\"") && src.contains("\"Size\"") && src.contains("\"Type\"") && src.contains("\"Modified\""),
        "view.rs must render all four column headers as sort controls"
    );
}

#[test]
fn bl1245_column_headers_register_sort_actions() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("Act::Sort"),
        "view.rs must register Act::Sort hit targets for column header clicks"
    );
}

#[test]
fn bl1245_divider_under_column_headers() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("divider") && src.contains("fill_rect"),
        "view.rs must draw a divider line under column headers"
    );
}

#[test]
fn bl1245_toolbar_module_exists() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("pub struct Toolbar"),
        "toolbar.rs must define Toolbar struct for controls strip"
    );
}

#[test]
fn bl1245_toolbar_has_navigation_actions() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("Back") && src.contains("Forward") && src.contains("Up"),
        "toolbar.rs must define Back/Forward/Up navigation actions"
    );
}

#[test]
fn bl1245_toolbar_has_search_and_view_toggle() {
    let src = include_str!("../src/toolbar.rs");
    assert!(
        src.contains("Search") && src.contains("ViewToggle"),
        "toolbar.rs must define Search and ViewToggle actions"
    );
}

#[test]
fn bl1245_active_sort_column_marked_with_arrow() {
    let src = include_str!("../src/view.rs");
    // The active sort column shows an up arrow indicator.
    assert!(
        src.contains("is_active") && src.contains("arrow"),
        "view.rs must mark the active sort column with an arrow indicator"
    );
}