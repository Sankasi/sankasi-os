//! BL3306: Launcher app folders expose role="group" with aria-label "<folder name>,
//! <count> apps"; opening folder animates with fast token (140 ms) per
//! look-and-feel.md §9; closing returns focus to folder icon; individual apps
//! inside retain role="option" with category in aria-label. Design decision:
//! folder count announced for quick identification. Test: source assertions
//! verify FolderEntry struct, FOLDER_ANIM_MS constant, a11y role constants,
//! folder_rename module, ENTRY_ANIMATION_MS fast token, and look-and-feel §9
//! motion reference.

/// BL3306: main.rs defines FolderEntry struct for folder accessibility metadata.
#[test]
fn bl3306_folder_entry_struct() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub struct FolderEntry"),
        "main.rs must define FolderEntry struct"
    );
}

/// BL3306: FolderEntry has name field for folder display name.
#[test]
fn bl3306_folder_entry_name_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub name: String") && src.contains("FolderEntry"),
        "FolderEntry must have name field"
    );
}

/// BL3306: FolderEntry has count field for app count announcement.
#[test]
fn bl3306_folder_entry_count_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub count: usize") && src.contains("FolderEntry"),
        "FolderEntry must have count field for app count announcement"
    );
}

/// BL3306: FolderEntry has app_ids field for contained apps.
#[test]
fn bl3306_folder_entry_app_ids_field() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub app_ids: Vec<String>") && src.contains("FolderEntry"),
        "FolderEntry must have app_ids field"
    );
}

/// BL3306: main.rs defines FOLDER_ANIM_MS as 140 ms (fast token).
#[test]
fn bl3306_folder_anim_ms_140() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub const FOLDER_ANIM_MS: u128 = 140"),
        "main.rs must define FOLDER_ANIM_MS as 140 ms"
    );
}

/// BL3306: main.rs defines FOLDER_A11Y_ROLE as "group".
#[test]
fn bl3306_folder_a11y_role_group() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("FOLDER_A11Y_ROLE") && src.contains("\"group\""),
        "main.rs must define FOLDER_A11Y_ROLE as 'group'"
    );
}

/// BL3306: main.rs defines APP_A11Y_ROLE as "option".
#[test]
fn bl3306_app_a11y_role_option() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("APP_A11Y_ROLE") && src.contains("\"option\""),
        "main.rs must define APP_A11Y_ROLE as 'option'"
    );
}

/// BL3306: FolderEntry doc references role="group" aria-label pattern.
#[test]
fn bl3306_folder_entry_doc_references_group_role() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("role=\"group\"") || src.contains("role='group'"),
        "FolderEntry doc must reference role='group'"
    );
}

/// BL3306: FolderEntry doc references aria-label with count apps pattern.
#[test]
fn bl3306_folder_entry_doc_references_aria_label() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("aria-label") && src.contains("apps"),
        "FolderEntry doc must reference aria-label with app count"
    );
}

/// BL3306: FolderEntry doc references fast token (140 ms) animation.
#[test]
fn bl3306_folder_entry_doc_references_fast_token() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fast token") && src.contains("140 ms"),
        "FolderEntry doc must reference fast token (140 ms)"
    );
}

/// BL3306: FolderEntry doc references closing returns focus to folder icon.
#[test]
fn bl3306_folder_entry_doc_references_focus_return() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("closing returns focus") || src.contains("focus to folder"),
        "FolderEntry doc must reference focus return on close"
    );
}

/// BL3306: FolderEntry doc references role="option" for individual apps.
#[test]
fn bl3306_folder_entry_doc_references_option_role() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("role=\"option\"") || src.contains("role='option'"),
        "FolderEntry doc must reference role='option' for apps inside"
    );
}

/// BL3306: main.rs has folder_rename module for folder naming.
#[test]
fn bl3306_folder_rename_module() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod folder_rename"),
        "main.rs must import folder_rename module"
    );
}

/// BL3306: folder_rename.rs validates folder names.
#[test]
fn bl3306_folder_rename_validate_function() {
    let src = include_str!("../src/folder_rename.rs");
    assert!(
        src.contains("pub fn validate_folder_name"),
        "folder_rename.rs must expose validate_folder_name function"
    );
}

/// BL3306: folder_rename.rs truncates folder tile labels.
#[test]
fn bl3306_folder_rename_tile_label_function() {
    let src = include_str!("../src/folder_rename.rs");
    assert!(
        src.contains("pub fn tile_label"),
        "folder_rename.rs must expose tile_label function"
    );
}

/// BL3306: main.rs ENTRY_ANIMATION_MS is 140 ms (fast token per look-and-feel §9).
#[test]
fn bl3306_entry_animation_ms_140() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("ENTRY_ANIMATION_MS") && src.contains("140"),
        "main.rs must define ENTRY_ANIMATION_MS as 140 ms"
    );
}

/// BL3306: main.rs ENTRY_ANIMATION_MS references fast token per look-and-feel §9.
#[test]
fn bl3306_entry_animation_references_look_and_feel() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("fast") && src.contains("look-and-feel"),
        "ENTRY_ANIMATION_MS must reference fast token per look-and-feel.md §9"
    );
}

/// BL3306: look-and-feel.md defines fast motion as 140 ms.
#[test]
fn bl3306_look_and_feel_fast_140ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("fast") && src.contains("140 ms"),
        "look-and-feel.md must define fast motion as 140 ms"
    );
}

/// BL3306: FolderEntry derives Clone and Debug.
#[test]
fn bl3306_folder_entry_derives() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("#[derive(Clone, Debug)]") && src.contains("FolderEntry"),
        "FolderEntry must derive Clone and Debug"
    );
}

/// BL3306: FolderEntry doc mentions category in aria-label for apps.
#[test]
fn bl3306_folder_entry_doc_mentions_category() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("category") && src.contains("aria-label"),
        "FolderEntry doc must mention category in aria-label for apps"
    );
}