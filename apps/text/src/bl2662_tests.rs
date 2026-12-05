//! BL2662 (text-editor/tabs, P1): Tab bar supports drag reorder and middle-click close;
//! closing a modified tab triggers unsaved-changes prompt naming the file basename;
//! active tab uses text_primary token, inactive uses text_muted at 70% opacity.
//! Design decision: tab min-width 120 px, max-width 240 px, ellipsis after 18 chars.
//! Test: headless test opens three files, reorders via drag, closes modified tab,
//! asserts prompt text contains basename, and verifies tab order persists.

use crate::app::{App, Prompt, Tab};
use crate::Document;
use std::path::PathBuf;

/// Helper: create a Document with a path and optional dirty content.
fn doc_with_path(path: &str, content: &str, dirty: bool) -> Document {
    let mut doc = Document::new();
    doc.path = Some(PathBuf::from(path));
    if !content.is_empty() {
        doc.content = content.to_string();
        doc.saved_content = if dirty { String::new() } else { content.to_string() };
        doc.dirty = dirty;
    }
    doc
}

/// BL2662: opening three files creates three tabs in order.
#[test]
fn bl2662_open_three_files_creates_three_tabs_in_order() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "b", false));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));

    assert_eq!(app.tabs.len(), 3, "BL2662: must have 3 tabs");
    assert_eq!(app.tabs[0].label, "alpha.txt");
    assert_eq!(app.tabs[1].label, "beta.txt");
    assert_eq!(app.tabs[2].label, "gamma.txt");
    assert_eq!(app.active_tab, 2, "BL2662: last opened tab must be active");
}

/// BL2662: drag reorder moves a tab from position `from` to `to` and adjusts active_tab.
#[test]
fn bl2662_drag_reorder_moves_tab_and_adjusts_active() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "b", false));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));
    // Tabs: [alpha(0), beta(1), gamma(2)], active=2

    // Drag gamma (index 2) to position 0 → [gamma, alpha, beta]
    app.reorder_tabs(2, 0);
    assert_eq!(app.tabs[0].label, "gamma.txt", "BL2662: gamma must move to index 0");
    assert_eq!(app.tabs[1].label, "alpha.txt");
    assert_eq!(app.tabs[2].label, "beta.txt");
    assert_eq!(app.active_tab, 0, "BL2662: active tab must follow the moved tab");
}

/// BL2662: drag reorder preserves relative order of non-moved tabs.
#[test]
fn bl2662_drag_reorder_preserves_non_moved_tab_order() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "b", false));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));
    app.open_tab(doc_with_path("/tmp/delta.txt", "d", false));
    // Tabs: [alpha(0), beta(1), gamma(2), delta(3)], active=3

    // Drag beta (index 1) to position 3 → [alpha, gamma, delta, beta]
    app.reorder_tabs(1, 3);
    assert_eq!(app.tabs[0].label, "alpha.txt");
    assert_eq!(app.tabs[1].label, "gamma.txt");
    assert_eq!(app.tabs[2].label, "delta.txt");
    assert_eq!(app.tabs[3].label, "beta.txt", "BL2662: beta must move to index 3");
    // Active was delta (index 3), which shifted left to index 2 because beta was removed from before it.
    assert_eq!(app.active_tab, 2, "BL2662: active tab must adjust correctly after reorder");
}

/// BL2662: closing a modified tab sets ConfirmCloseTab prompt with correct index.
#[test]
fn bl2662_close_modified_tab_sets_confirm_prompt() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "modified content", true));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));
    // Tabs: [alpha(0), beta(1, dirty), gamma(2)]

    let closed = app.request_close_tab(1);
    assert!(!closed, "BL2662: modified tab must NOT close immediately");
    assert_eq!(
        app.prompt,
        Prompt::ConfirmCloseTab(1),
        "BL2662: prompt must be ConfirmCloseTab(1) for dirty beta.txt"
    );
    assert_eq!(app.tabs.len(), 3, "BL2662: tab count must remain 3 until confirmed");
}

/// BL2662: force-closing a modified tab removes it and adjusts active_tab.
#[test]
fn bl2662_force_close_modified_tab_removes_it() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "modified", true));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));

    app.force_close_tab(1);
    assert_eq!(app.tabs.len(), 2, "BL2662: tab must be removed after force close");
    assert_eq!(app.tabs[0].label, "alpha.txt");
    assert_eq!(app.tabs[1].label, "gamma.txt");
    assert_eq!(app.active_tab, 1, "BL2662: active tab must adjust after removal");
}

/// BL2662: closing an unmodified tab removes it without prompting.
#[test]
fn bl2662_close_unmodified_tab_removes_without_prompt() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "b", false));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));

    let closed = app.request_close_tab(1);
    assert!(closed, "BL2662: unmodified tab must close immediately");
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.prompt, Prompt::None, "BL2662: no prompt for clean tab close");
}

/// BL2662: tab display_label truncates at 18 chars with ellipsis boundary.
#[test]
fn bl2662_tab_display_label_truncates_at_18_chars() {
    let tab = Tab::new(doc_with_path(
        "/tmp/this_is_a_very_long_filename_that_exceeds_limit.txt",
        "",
        false,
    ));
    let display = tab.display_label();
    assert!(
        display.chars().count() <= 18,
        "BL2662: display label must be ≤18 chars, got {} ({})",
        display.chars().count(),
        display
    );
    assert_eq!(tab.label, "this_is_a_very_long_filename_that_exceeds_limit.txt");
}

/// BL2662: tab display_label does not truncate short names.
#[test]
fn bl2662_tab_display_label_keeps_short_names_intact() {
    let tab = Tab::new(doc_with_path("/tmp/notes.txt", "", false));
    assert_eq!(tab.display_label(), "notes.txt");
}

/// BL2662: switching tabs syncs editor state correctly.
#[test]
fn bl2662_switch_tab_syncs_editor_state() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "alpha content", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "beta content", false));

    // Switch to first tab
    app.switch_tab(0);
    assert_eq!(app.active_tab, 0);
    assert_eq!(app.editor.doc.content, "alpha content");

    // Switch back to second tab
    app.switch_tab(1);
    assert_eq!(app.active_tab, 1);
    assert_eq!(app.editor.doc.content, "beta content");
}

/// BL2662: closing the last tab replaces it with an empty document instead of removing.
#[test]
fn bl2662_close_last_tab_replaces_with_empty_document() {
    let mut app = App::new(doc_with_path("/tmp/only.txt", "content", false));
    assert_eq!(app.tabs.len(), 1);

    app.force_close_tab(0);
    assert_eq!(app.tabs.len(), 1, "BL2662: last tab must not be removed");
    assert!(app.tabs[0].editor.doc.content.is_empty(), "BL2662: last tab must be cleared");
    assert!(app.tabs[0].editor.doc.path.is_none(), "BL2662: cleared tab must be untitled");
}

/// BL2662: tab order persists after reorder and close operations.
#[test]
fn bl2662_tab_order_persists_after_reorder_and_close() {
    let mut app = App::new(doc_with_path("/tmp/alpha.txt", "a", false));
    app.open_tab(doc_with_path("/tmp/beta.txt", "b", false));
    app.open_tab(doc_with_path("/tmp/gamma.txt", "c", false));
    app.open_tab(doc_with_path("/tmp/delta.txt", "d", false));
    // [alpha, beta, gamma, delta]

    // Reorder: move delta to position 1 → [alpha, delta, beta, gamma]
    app.reorder_tabs(3, 1);
    assert_eq!(app.tabs.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(),
               vec!["alpha.txt", "delta.txt", "beta.txt", "gamma.txt"]);

    // Close beta (now at index 2)
    app.force_close_tab(2);
    assert_eq!(app.tabs.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(),
               vec!["alpha.txt", "delta.txt", "gamma.txt"],
               "BL2662: tab order must persist after reorder + close");
}