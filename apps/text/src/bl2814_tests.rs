//! BL2814: keyboard-only toolbar navigation with F6 focus group cycling.

use super::*;

fn app_with(content: &str) -> App {
    let mut doc = Document::new();
    doc.set_content(content);
    App::new(doc)
}

#[test]
fn bl2814_f6_cycles_focus_groups_in_order() {
    let mut app = app_with("");
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: initial focus must be Editor");
    app.key(KEY_F6, false, false);
    assert_eq!(app.focus_group, FocusGroup::FileOps, "BL2814: first F6 must move to FileOps");
    app.key(KEY_F6, false, false);
    assert_eq!(app.focus_group, FocusGroup::Format, "BL2814: second F6 must move to Format");
    app.key(KEY_F6, false, false);
    assert_eq!(app.focus_group, FocusGroup::Search, "BL2814: third F6 must move to Search");
    app.key(KEY_F6, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: fourth F6 must wrap back to Editor");
}

#[test]
fn bl2814_ctrl_f_sets_focus_to_search_group() {
    let mut app = app_with("searchable text");
    assert_eq!(app.focus_group, FocusGroup::Editor);
    app.key(KEY_F, true, false);
    assert_eq!(app.focus_group, FocusGroup::Search, "BL2814: Ctrl+F must set focus_group to Search");
    assert!(app.find.open || app.find_bar_open, "BL2814: Ctrl+F must also open the find bar");
}

#[test]
fn bl2814_escape_returns_focus_to_editor() {
    let mut app = app_with("");
    app.focus_group = FocusGroup::FileOps;
    app.key(KEY_ESC, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: Escape from FileOps must return to Editor");

    app.focus_group = FocusGroup::Format;
    app.key(KEY_ESC, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: Escape from Format must return to Editor");

    app.focus_group = FocusGroup::Search;
    app.key(KEY_ESC, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: Escape from Search must return to Editor");
}

#[test]
fn bl2814_escape_in_editor_does_not_change_focus() {
    let mut app = app_with("text");
    assert_eq!(app.focus_group, FocusGroup::Editor);
    app.key(KEY_ESC, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: Escape in Editor must keep focus in Editor");
}

#[test]
fn bl2814_tab_in_toolbar_group_does_not_insert_spaces() {
    let mut app = app_with("hello");
    let before = app.editor.doc.content.clone();
    app.focus_group = FocusGroup::FileOps;
    app.key(KEY_TAB, false, false);
    assert_eq!(app.editor.doc.content, before, "BL2814: Tab in toolbar group must not modify document content");
    assert_eq!(app.focus_group, FocusGroup::FileOps, "BL2814: Tab in toolbar group must keep focus in that group");
}

#[test]
fn bl2814_tab_in_editor_still_inserts_spaces() {
    let mut app = app_with("hello");
    assert_eq!(app.focus_group, FocusGroup::Editor);
    app.key(KEY_TAB, false, false);
    assert!(app.editor.doc.content.contains("    "), "BL2814: Tab in Editor must still insert 4 spaces");
}

#[test]
fn bl2814_full_keyboard_workflow_f6_tab_ctrlf_escape() {
    let mut app = app_with("test content for keyboard nav");
    // F6 → FileOps
    app.key(KEY_F6, false, false);
    assert_eq!(app.focus_group, FocusGroup::FileOps);
    // Tab×4 stays in FileOps (single-stop group)
    for _ in 0..4 {
        app.key(KEY_TAB, false, false);
    }
    assert_eq!(app.focus_group, FocusGroup::FileOps, "BL2814: Tab×4 in FileOps must stay in FileOps");
    // Ctrl+F → Search
    app.key(KEY_F, true, false);
    assert_eq!(app.focus_group, FocusGroup::Search, "BL2814: Ctrl+F after Tab×4 must move to Search");
    // Escape → Editor
    app.key(KEY_ESC, false, false);
    assert_eq!(app.focus_group, FocusGroup::Editor, "BL2814: Escape after Ctrl+F must return to Editor");
}