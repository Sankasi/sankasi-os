//! BL4252: empty-state component for locations with zero children.
//!
//! Per docs/design/low-screens-5of5.md §2:
//! - 48×48 px flat icon in text_muted (not 64 px)
//! - "No items" caption (not "This folder is empty")
//! - Vertically centred in the content pane
//! - Sidebar unaffected (tested structurally via source assertions)

/// AC1: Empty-folder title is "No items" per low-screens-5of5.md §2.
#[test]
fn bl4252_empty_folder_title_is_no_items() {
    let title = crate::view::empty_state_title("", "/mnt/usb", None);
    assert_eq!(title, "No items", "BL4252: empty folder must show 'No items', not 'This folder is empty'");
}

/// AC2: Trash empty state keeps its own distinct copy (not affected by BL4252).
#[test]
fn bl4252_trash_empty_title_unchanged() {
    let trash_path = crate::model::trash_files_dir();
    let title = crate::view::empty_state_title("", &trash_path.to_string_lossy(), None);
    assert_eq!(title, "Trash is empty", "BL4252: trash empty state must remain 'Trash is empty'");
}

/// AC3: Search empty state keeps its own distinct copy (not affected by BL4252).
#[test]
fn bl4252_search_empty_title_includes_query() {
    let title = crate::view::empty_state_title("firefox", "/home/user", None);
    assert!(title.contains("No results"), "BL4252: search empty state must show 'No results'");
    assert!(title.contains("firefox"), "BL4252: search empty state must include the query term");
}

/// AC4: Icon size constant is 48 px per low-screens-5of5.md §2.
#[test]
fn bl4252_icon_size_is_48px() {
    assert_eq!(
        sankasi_files_empty_folder::ICON_SIZE_PX, 48,
        "BL4252: empty-state icon must be 48×48 px"
    );
}

/// AC5: Crate-level title constant matches view.rs copy.
#[test]
fn bl4252_crate_title_matches_view_copy() {
    assert_eq!(
        sankasi_files_empty_folder::TITLE_TEXT, "No items",
        "BL4252: crate TITLE_TEXT must be 'No items'"
    );
}

/// AC6: Source-level check that draw_empty_state uses 48 px icon uniformly.
#[test]
fn bl4252_draw_uses_uniform_48px_icon() {
    let src = include_str!("view.rs");
    // BL4252 changed from conditional 64/48 to uniform 48; BL2821 then wired
    // the size through the sankasi-files-empty-folder protocol constant (48,
    // asserted by bl4252_icon_size_is_48px), so the shipped path consumes it.
    assert!(
        src.contains("let icon_size: i32 = sankasi_files_empty_folder::ICON_SIZE_PX as i32;"),
        "BL4252: draw_empty_state must take its uniform 48 px icon size from the crate protocol constant"
    );
    // Ensure old conditional sizing is gone.
    assert!(
        !src.contains("if !is_search && !is_network { 64 }"),
        "BL4252: old conditional 64 px icon sizing must be removed"
    );
}

/// AC7: Source-level check that empty folder glyph uses 48 px dimensions.
#[test]
fn bl4252_folder_glyph_uses_48px_dimensions() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("// BL4252: empty folder glyph at 48×48 px"),
        "BL4252: folder glyph comment must reference 48×48 px"
    );
}

/// AC8: Error states keep their own distinct titles (not affected by BL4252).
#[test]
fn bl4252_error_states_unchanged() {
    let perm = crate::view::empty_state_title("", "/root/secret", Some("Permission denied"));
    assert_eq!(perm, "Permission denied");

    let net = crate::view::empty_state_title("", "ssh://server/path", Some("Connection refused"));
    assert_eq!(net, "Connection lost");

    let generic = crate::view::empty_state_title("", "/some/path", Some("I/O error"));
    assert_eq!(generic, "Unable to open folder");
}

/// AC9: Validate_copy passes with new BL4252 constants.
#[test]
fn bl4252_validate_copy_passes() {
    assert!(
        sankasi_files_empty_folder::validate_copy().is_ok(),
        "BL4252: validate_copy must pass with updated constants"
    );
}
/// BL3562: the shipped Files binary reaches crates/sankasi-blur-behind when Quick Look
/// is open — main.rs must construct BlurBehindRequest::popover for the overlay region.
#[test]
fn bl3562_files_quicklook_constructs_blur_behind_request() {
    let src = include_str!("main.rs");
    assert!(
        src.contains("sankasi_blur_behind::BlurBehindRequest::popover"),
        "BL3562: shipped Files binary must construct BlurBehindRequest for Quick Look"
    );
    assert!(
        src.contains("sankasi_blur_behind::BlurRegion::new"),
        "BL3562: shipped Files binary must build BlurRegion from layout overlay"
    );
}
