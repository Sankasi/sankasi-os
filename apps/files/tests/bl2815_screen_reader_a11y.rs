//! BL2815 (screen-reader/files, P1): Files app exposes complete accessibility tree.
//!
//! Contract:
//! - Sidebar items have role="treeitem" with aria-expanded for folders.
//! - File list uses role="grid" with aria-rowcount in icon/gallery views.
//! - Breadcrumbs use role="navigation" with aria-label "Breadcrumb".
//! - Live region announces "{n} items selected" on multi-select.
//! - Empty folder state reads "Empty folder" via aria-live="polite".
//!
//! Test: source assertions verify each role and metadata field is defined
//! and used in the correct rendering context.

// ---------------------------------------------------------------------------
// Role definitions exist in sankasi-toolkit
// ---------------------------------------------------------------------------

#[test]
fn bl2815_role_enum_has_treeitem_variant() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(
        src.contains("TreeItem"),
        "BL2815: Role enum must define TreeItem variant for sidebar items"
    );
}

#[test]
fn bl2815_role_enum_has_grid_variant() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(
        src.contains("Grid"),
        "BL2815: Role enum must define Grid variant for icon/gallery views"
    );
}

#[test]
fn bl2815_role_enum_has_navigation_variant() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(
        src.contains("Navigation"),
        "BL2815: Role enum must define Navigation variant for breadcrumbs"
    );
}

// ---------------------------------------------------------------------------
// NodeMeta has expanded and row_count fields
// ---------------------------------------------------------------------------

#[test]
fn bl2815_node_meta_has_expanded_field() {
    let src = include_str!("../../../crates/sankasi-a11y/src/lib.rs");
    assert!(
        src.contains("pub expanded: Option<bool>"),
        "BL2815: NodeMeta must have expanded field for treeitem aria-expanded"
    );
}

#[test]
fn bl2815_node_meta_has_row_count_field() {
    let src = include_str!("../../../crates/sankasi-a11y/src/lib.rs");
    assert!(
        src.contains("pub row_count: Option<usize>"),
        "BL2815: NodeMeta must have row_count field for grid aria-rowcount"
    );
}

// ---------------------------------------------------------------------------
// Sidebar places map to Role::TreeItem
// ---------------------------------------------------------------------------

#[test]
fn bl2815_sidebar_places_use_treeitem_role() {
    let src = include_str!("../src/focusnav.rs");
    assert!(
        src.contains("Place(_, label) => (Role::TreeItem"),
        "BL2815: sidebar Place items must map to Role::TreeItem"
    );
}

// ---------------------------------------------------------------------------
// Breadcrumbs map to Role::Navigation
// ---------------------------------------------------------------------------

#[test]
fn bl2815_breadcrumbs_use_navigation_role() {
    let src = include_str!("../src/focusnav.rs");
    assert!(
        src.contains("Crumb(p) => (Role::Navigation"),
        "BL2815: breadcrumb Crumb items must map to Role::Navigation"
    );
}

// ---------------------------------------------------------------------------
// a11y_tree uses Role::Grid for icon/gallery views with row_count
// ---------------------------------------------------------------------------

#[test]
fn bl2815_a11y_tree_uses_grid_role_for_icon_views() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("Role::Grid") && src.contains("is_grid"),
        "BL2815: a11y_tree must use Role::Grid for icon/gallery view modes"
    );
}

#[test]
fn bl2815_a11y_tree_sets_row_count_on_grid() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("row_count: Some(row_count)"),
        "BL2815: a11y_tree must set row_count metadata on grid file-list node"
    );
}

// ---------------------------------------------------------------------------
// Breadcrumb navigation landmark exists in a11y_tree
// ---------------------------------------------------------------------------

#[test]
fn bl2815_a11y_tree_has_breadcrumb_navigation_node() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("breadcrumb-nav") && src.contains("Role::Navigation") && src.contains("\"Breadcrumb\""),
        "BL2815: a11y_tree must add breadcrumb navigation landmark with name 'Breadcrumb'"
    );
}

// ---------------------------------------------------------------------------
// Selection live region announces multi-select count
// ---------------------------------------------------------------------------

#[test]
fn bl2815_a11y_tree_has_selection_live_region() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("selection-live") && src.contains("items selected"),
        "BL2815: a11y_tree must add selection live region announcing item count"
    );
}

// ---------------------------------------------------------------------------
// Empty folder live region
// ---------------------------------------------------------------------------

#[test]
fn bl2815_a11y_tree_has_empty_folder_live_region() {
    let src = include_str!("../src/a11y_tree.rs");
    assert!(
        src.contains("empty-folder-live") && src.contains("\"Empty folder\""),
        "BL2815: a11y_tree must add empty folder live region with text 'Empty folder'"
    );
}

// ---------------------------------------------------------------------------
// Model exposes selection_count API
// ---------------------------------------------------------------------------

#[test]
fn bl2815_model_has_selection_count_method() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub fn selection_count(&self) -> usize"),
        "BL2815: model must expose selection_count() for accessibility announcements"
    );
}

// ---------------------------------------------------------------------------
// spec_name covers new roles
// ---------------------------------------------------------------------------

#[test]
fn bl2815_spec_name_covers_treeitem() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(
        src.contains("Role::TreeItem => \"selection\""),
        "BL2815: Role::spec_name must map TreeItem to 'selection' token"
    );
}

#[test]
fn bl2815_spec_name_covers_grid_and_navigation() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
    assert!(
        src.contains("Role::Grid") && src.contains("Role::Navigation") && src.contains("focus_inner"),
        "BL2815: Role::spec_name must map Grid and Navigation to 'focus_inner' token"
    );
}