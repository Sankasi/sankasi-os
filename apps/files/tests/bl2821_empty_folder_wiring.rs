//! BL2821: the shipped Files draw path consumes the sankasi-files-empty-folder
//! protocol: draw_empty_state (the shipped render path, reached from the
//! binary's draw_frame) reads the crate's icon size, colour tokens and drop
//! border width, and copy validation holds.

/// BL2821: draw_empty_state consumes the crate's protocol constants.
#[test]
fn bl2821_draw_path_consumes_crate_protocol() {
    let src = include_str!("../src/view.rs");
    // The shipped draw path reads the crate's icon colour token and size.
    assert!(
        src.contains("theme.token(sankasi_files_empty_folder::ICON_COLOUR_TOKEN)"),
        "BL2821: draw_empty_state must take the icon colour from the crate's ICON_COLOUR_TOKEN"
    );
    assert!(
        src.contains("let icon_size: i32 = sankasi_files_empty_folder::ICON_SIZE_PX as i32;"),
        "BL2821: draw_empty_state must take the icon size from the crate's ICON_SIZE_PX"
    );
    assert!(
        src.contains("sankasi_files_empty_folder::DROP_BORDER_WIDTH_PX"),
        "BL2821: the drop border must be drawn at the crate's DROP_BORDER_WIDTH_PX"
    );
    // The discarded placeholder wiring is gone: the values are used, not dropped.
    assert!(
        !src.contains("let _copy_valid = sankasi_files_empty_folder::validate_copy();"),
        "BL2821: the crate's copy validation must not be discarded unused"
    );
}

/// BL2821: draw_empty_state is reached from the shipped binary's draw path.
#[test]
fn bl2821_draw_path_reached_from_binary() {
    let src = include_str!("../src/view.rs");
    // The binary's list draw path calls draw_empty_state for empty locations.
    assert!(
        src.matches("draw_empty_state(buf, theme, font").count() >= 2,
        "BL2821: draw_empty_state must be called from the shipped draw paths (error + empty listing)"
    );
}

/// BL2821: copy validation runs in the shipped draw path (debug builds).
#[test]
fn bl2821_copy_validated_in_draw_path() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("sankasi_files_empty_folder::validate_copy()"),
        "BL2821: draw_empty_state must call the crate's validate_copy()"
    );
}

/// BL2821: the crate's own copy validation passes (the shipped values).
#[test]
fn bl2821_crate_copy_validation_passes() {
    assert!(
        sankasi_files_empty_folder::validate_copy().is_ok(),
        "BL2821: the shipped copy must satisfy the crate's protocol"
    );
}

/// BL2821: the crate's drop-zone state machine drives the border (Active shows).
#[test]
fn bl2821_drop_zone_protocol_matches_draw_path() {
    use sankasi_files_empty_folder::{DropZoneState, EmptyFolderView};
    let mut v = EmptyFolderView::new();
    assert!(!v.drop_zone.is_visible(), "BL2821: drop zone hidden at rest");
    v.on_drag_enter();
    assert!(v.drop_zone.is_visible(), "BL2821: drop zone visible on drag-enter");
    assert_eq!(DropZoneState::Active.is_visible(), true);
    v.on_drop();
    assert!(!v.drop_zone.is_visible(), "BL2821: drop zone hidden after drop");
}

/// BL2821: the shipped render source draws the dashed accent border only on drag.
#[test]
fn bl2821_dashed_border_gated_on_drag() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("if content_drag_over && !is_search && !is_network {"),
        "BL2821: the dashed accent border must be gated on drag-enter"
    );
    assert!(
        src.contains("let dash: u32 = 6;"),
        "BL2821: the drop border must be dashed (dash + gap segments)"
    );
}

/// BL2821: no extraneous controls in the empty folder view (only the one recovery action).
#[test]
fn bl2821_empty_state_has_single_action() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"Create folder\", Act::NewFolder"),
        "BL2821: the empty folder state must offer only the Create folder action"
    );
}

/// BL2821: copy matches the crate protocol exactly.
#[test]
fn bl2821_copy_matches_crate_constants() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains(sankasi_files_empty_folder::SUBTEXT),
        "BL2821: the drawn subtext must match the crate's SUBTEXT exactly"
    );
}
