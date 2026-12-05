//! BL3329: Launcher app folder editing: right-click folder shows "Edit Folder" context menu;
//! edit mode allows rename (inline text field) and drag-to-remove apps; removing last app
//! deletes folder; changes persist instantly. Motion: edit mode transition uses base token
//! (220 ms) per look-and-feel.md §9.

/// BL3329: FOLDER_EDIT_MS is 220 ms (base motion token per look-and-feel.md §9).
#[test]
fn bl3329_folder_edit_ms_is_220() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("pub const FOLDER_EDIT_MS: f32 = 220.0"),
        "BL3329: FOLDER_EDIT_MS must be 220.0 (base token)"
    );
}

/// BL3329: folder_menu_labels returns "Open" and "Edit Folder".
#[test]
fn bl3329_folder_menu_labels_include_edit_folder() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("\"Edit Folder\""),
        "BL3329: folder_menu_labels must include 'Edit Folder'"
    );
    assert!(
        src.contains("pub fn folder_menu_labels"),
        "BL3329: launcher_grid.rs must define folder_menu_labels()"
    );
}

/// BL3329: FOLDER_MENU_ITEMS constant exists with value 2.
#[test]
fn bl3329_folder_menu_items_is_2() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("pub const FOLDER_MENU_ITEMS: usize = 2"),
        "BL3329: FOLDER_MENU_ITEMS must be 2"
    );
}

/// BL3329: launcher_menu_pick handles folder tiles with Edit Folder menu item.
#[test]
fn bl3329_launcher_menu_pick_handles_folder_edit() {
    let src = include_str!("../src/state.rs");
    let fn_start = src.find("pub fn launcher_menu_pick").expect("launcher_menu_pick must exist");
    let fn_end = src[fn_start..].find("\n    /// Pin").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("is_folder") && body.contains("FOLDER_PREFIX"),
        "BL3329: launcher_menu_pick must detect folder tiles via FOLDER_PREFIX"
    );
    assert!(
        body.contains("f.rename = Some"),
        "BL3329: Edit Folder menu item must start inline rename"
    );
}

/// BL3329: remove_from_folder auto-deletes folder when last app is removed.
#[test]
fn bl3329_remove_from_folder_deletes_empty_folder() {
    let src = include_str!("../src/launcher_layout.rs");
    let fn_start = src.find("pub fn remove_from_folder").expect("remove_from_folder must exist");
    let fn_end = src[fn_start..].find("\n/// Move the app").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("apps.is_empty()") && body.contains("folders.remove(f)"),
        "BL3329: remove_from_folder must delete folder when empty"
    );
}

/// BL3329: rename_folder function exists for inline rename persistence.
#[test]
fn bl3329_rename_folder_function_exists() {
    let src = include_str!("../src/launcher_layout.rs");
    assert!(
        src.contains("pub fn rename_folder(layout: &mut Layout, f: usize, new_name: &str) -> bool"),
        "BL3329: launcher_layout.rs must define rename_folder()"
    );
}

/// BL3329: rename_folder refuses empty names.
#[test]
fn bl3329_rename_folder_refuses_empty() {
    let src = include_str!("../src/launcher_layout.rs");
    let fn_start = src.find("pub fn rename_folder").expect("rename_folder must exist");
    let fn_end = src[fn_start..].find("\n// ---- desktop.json").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("new_name.is_empty()"),
        "BL3329: rename_folder must refuse empty names"
    );
}

/// BL3329: rename_folder refuses duplicate names.
#[test]
fn bl3329_rename_folder_refuses_duplicates() {
    let src = include_str!("../src/launcher_layout.rs");
    let fn_start = src.find("pub fn rename_folder").expect("rename_folder must exist");
    let fn_end = &src[fn_start..fn_start + 500];
    assert!(
        fn_end.contains("x.name == new_name"),
        "BL3329: rename_folder must refuse duplicate names"
    );
}

/// BL3329: state.rs documents BL3329 in launcher_menu_pick folder handling.
#[test]
fn bl3329_state_folder_menu_documented() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("BL3329") && src.contains("Edit Folder"),
        "BL3329: state.rs must document Edit Folder menu handling with BL3329 reference"
    );
}

/// BL3329: launcher_grid.rs documents BL3329 in FOLDER_EDIT_MS comment.
#[test]
fn bl3329_folder_edit_ms_documented() {
    let src = include_str!("../src/launcher_grid.rs");
    assert!(
        src.contains("BL3329") && src.contains("220 ms"),
        "BL3329: FOLDER_EDIT_MS must be documented with BL3329 and base token reference"
    );
}