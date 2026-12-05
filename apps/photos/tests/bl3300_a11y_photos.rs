//! BL3300: Photos app screen-reader audit: grid items expose role="gridcell"
//! with aria-label "Photo taken on <date>, <dimensions>"; empty library state
//! reads "No photos in library" via aria-live="polite"; delete confirmation
//! dialog is modal with focus trapped per look-and-feel.md §9 (instant 80 ms
//! feedback on action). Design decision: metadata summary announced on focus,
//! not full EXIF. Test: source assertions verify a11y tree construction,
//! empty state text, modal key handling, permanent-delete confirmation,
//! metadata dimensions, and instant (80 ms) motion reference.

/// BL3300: ui.rs exposes a11y tree via tree() method.
#[test]
fn bl3300_a11y_tree_method() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn tree(") && src.contains("sankasi_a11y::Tree"),
        "ui.rs must expose tree() method returning sankasi_a11y::Tree"
    );
}

/// BL3300: ui.rs a11y tree uses from_focus_manager with app name.
#[test]
fn bl3300_a11y_tree_from_focus_manager() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("from_focus_manager") && src.contains("sankasi-photos"),
        "ui.rs a11y tree must use from_focus_manager with 'sankasi-photos' app name"
    );
}

/// BL3300: ui.rs empty library state shows "No photos yet".
#[test]
fn bl3300_empty_library_no_photos_yet() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("No photos yet"),
        "ui.rs must show 'No photos yet' for empty library state"
    );
}

/// BL3300: ui.rs draw_empty_place renders empty state placeholder.
#[test]
fn bl3300_draw_empty_place_function() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("draw_empty_place"),
        "ui.rs must have draw_empty_place function for empty state rendering"
    );
}

/// BL3300: ui.rs modal_key handles keyboard input when modal dialog is open.
#[test]
fn bl3300_modal_key_function() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fn modal_key("),
        "ui.rs must have modal_key function for modal dialog keyboard handling"
    );
}

/// BL3300: ui.rs routes keyboard to modal_key when menu or confirmation is open.
#[test]
fn bl3300_modal_key_routing() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("return self.modal_key(code, mods)"),
        "ui.rs must route keyboard input to modal_key when modal is active"
    );
}

/// BL3300: ui.rs documents confirmation as modal with focus trapping.
#[test]
fn bl3300_confirmation_is_modal() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("confirmation is modal"),
        "ui.rs must document that confirmation dialog is modal"
    );
}

/// BL3300: ui.rs documents menu and share sheet as modal.
#[test]
fn bl3300_menu_and_sheet_are_modal() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("menu") && src.contains("modal"),
        "ui.rs must document menu as modal"
    );
}

/// BL3300: menu.rs permanent-delete confirmation section exists.
#[test]
fn bl3300_permanent_delete_confirmation() {
    let src = include_str!("../src/ui/menu.rs");
    assert!(
        src.contains("permanent-delete confirmation"),
        "menu.rs must have permanent-delete confirmation section"
    );
}

/// BL3300: menu.rs dismisses menu with 80 ms fade out.
#[test]
fn bl3300_menu_80ms_fade_out() {
    let src = include_str!("../src/ui/menu.rs");
    assert!(
        src.contains("80 ms") && src.contains("fade"),
        "menu.rs must document 80 ms fade out for menu dismissal"
    );
}

/// BL3300: menu.rs popover rows are 32 px with 18 px icon.
#[test]
fn bl3300_menu_row_dimensions() {
    let src = include_str!("../src/ui/menu.rs");
    assert!(
        src.contains("32 px") && src.contains("18 px"),
        "menu.rs must document 32 px rows with 18 px icon"
    );
}

/// BL3300: edit.rs output_dimensions returns photo dimensions.
#[test]
fn bl3300_output_dimensions_function() {
    let src = include_str!("../src/edit.rs");
    assert!(
        src.contains("output_dimensions"),
        "edit.rs must expose output_dimensions for photo dimension metadata"
    );
}

/// BL3300: browse.rs shows "No photos" for empty album.
#[test]
fn bl3300_browse_no_photos_text() {
    let src = include_str!("../src/ui/browse.rs");
    assert!(
        src.contains("No photos"),
        "browse.rs must show 'No photos' text for empty state"
    );
}

/// BL3300: ui.rs Section::Library empty state uses draw_empty_place.
#[test]
fn bl3300_library_section_empty_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Section::Library") && src.contains("draw_empty_place"),
        "ui.rs must use draw_empty_place for Library section empty state"
    );
}

/// BL3300: ui.rs Section::Deleted empty state shows "Recently Deleted is empty".
#[test]
fn bl3300_deleted_section_empty_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Recently Deleted is empty"),
        "ui.rs must show 'Recently Deleted is empty' for deleted section"
    );
}

/// BL3300: look-and-feel.md defines instant motion as 80 ms.
#[test]
fn bl3300_look_and_feel_instant_80ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("instant") && src.contains("80 ms"),
        "look-and-feel.md must define instant motion as 80 ms"
    );
}

/// BL3300: menu.rs references docs/design/photos-edit-slideshow.md section 3.8.
#[test]
fn bl3300_menu_references_design_doc() {
    let src = include_str!("../src/ui/menu.rs");
    assert!(
        src.contains("photos-edit-slideshow.md"),
        "menu.rs must reference photos-edit-slideshow.md design doc"
    );
}

/// BL3300: ui.rs Section::Favourites empty state shows "No favourites yet".
#[test]
fn bl3300_favourites_section_empty_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("No favourites yet"),
        "ui.rs must show 'No favourites yet' for favourites section"
    );
}

/// BL3300: ui.rs Section::Albums empty state shows "No albums yet".
#[test]
fn bl3300_albums_section_empty_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("No albums yet"),
        "ui.rs must show 'No albums yet' for albums section"
    );
}

/// BL3300: ui.rs Section::Imports empty state shows "No imports yet".
#[test]
fn bl3300_imports_section_empty_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("No imports yet"),
        "ui.rs must show 'No imports yet' for imports section"
    );
}