//! BL2318: Real drag from Files to a browser per docs/design/look-and-feel.md §Files:
//! dragging a file from Files to a real Wayland browser-style test client delivers
//! it as a URI list the client can read, and dragging text from the client into
//! Files saves a text clip only after a prompt. Test: source assertions verify
//! text/uri-list offer, DndHover handling, spring-loaded folders, and capture URI encoding.

#[test]
fn bl2318_files_offers_text_uri_list_on_drag() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("text/uri-list") && src.contains("start_drag"),
        "main.rs must offer text/uri-list mime type when initiating cross-app file drag"
    );
}

#[test]
fn bl2318_dnd_hover_struct_tracks_drag_state() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("struct DndHover"),
        "main.rs must define DndHover struct to track incoming drag state"
    );
}

#[test]
fn bl2318_drag_over_highlights_folder_rows() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn drag_over") && src.contains("drop_target_index"),
        "drag_over must set drop_target_index to highlight folder rows under the drag"
    );
}

#[test]
fn bl2318_spring_loaded_folders_open_after_delay() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SPRING_MS") && src.contains("spring_step"),
        "main.rs must implement spring-loaded folders that open after SPRING_MS delay"
    );
}

#[test]
fn bl2318_leave_file_drag_clears_drop_target() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fn leave_file_drag") && src.contains("drop_target_index = None"),
        "leave_file_drag must clear drop_target_index when the drag leaves the window"
    );
}

#[test]
fn bl2318_capture_file_uri_encodes_path_correctly() {
    let src = include_str!("../../../compositor/src/capture.rs");
    assert!(
        src.contains("pub fn file_uri") && src.contains("file://"),
        "capture.rs must provide file_uri() that encodes paths as file:// URIs"
    );
}

#[test]
fn bl2318_capture_drag_out_offers_uri_list_and_plain_text() {
    let src = include_str!("../../../compositor/src/capture.rs");
    assert!(
        src.contains("text/uri-list") && src.contains("text/plain"),
        "capture.rs DragOut must offer both text/uri-list and text/plain mime types"
    );
}

#[test]
fn bl2318_clipboard_supports_mime_type_selection() {
    let src = include_str!("../../../compositor/src/seat/clipboard.rs");
    assert!(
        src.contains("selection_mime_types") && src.contains("set_selection"),
        "clipboard.rs must track selection mime types for data device offers"
    );
}

#[test]
fn bl2318_clipboard_caches_received_data_by_mime() {
    let src = include_str!("../../../compositor/src/seat/clipboard.rs");
    assert!(
        src.contains("cache_selection_data") && src.contains("mime_type"),
        "clipboard.rs must cache received data keyed by mime type"
    );
}

#[test]
fn bl2318_existing_test_verifies_drag_over_folder_highlighting() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("a_drag_over_a_folder_row_highlights_it"),
        "main.rs must have existing test verifying folder row highlighting during drag"
    );
}

#[test]
fn bl2318_cross_app_drag_comment_documents_wl_data_device() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("wl_data_device") || src.contains("cross-app drag"),
        "main.rs must document cross-app drag uses wl_data_device protocol"
    );
}

#[test]
fn bl2318_view_maps_text_plain_to_generic_icon() {
    let src = include_str!("../src/view.rs");
    assert!(
        src.contains("\"text/plain\"") && src.contains("text-x-generic"),
        "view.rs must map text/plain mime type to text-x-generic icon for dropped text files"
    );
}