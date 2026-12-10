//! BL3490: Help app Text Editor Shortcuts topic — two-column table with kbd
//! elements (surface.inset bg, radius sm), instant (80 ms) row filtering,
//! and anchor links to menu items.

use crate::{filter_editor_shortcuts, ShortcutEntry, EDITOR_FILTER_MS, SHORTCUTS};

/// BL3490: Editor-scope shortcuts exist in the SHORTCUTS array.
#[test]
fn bl3490_editor_shortcuts_exist() {
    let editor_count = SHORTCUTS.iter().filter(|e| e.scope == "Editor").count();
    assert!(
        editor_count >= 17,
        "BL3490: must have at least 17 Editor shortcuts, found {}",
        editor_count
    );
}

/// BL3490: Essential editor shortcuts are present (Ctrl+N, Ctrl+S, Ctrl+F).
#[test]
fn bl3490_essential_shortcuts_present() {
    let editor: Vec<&ShortcutEntry> = SHORTCUTS.iter().filter(|e| e.scope == "Editor").collect();
    assert!(
        editor
            .iter()
            .any(|e| e.keys == "Ctrl+N" && e.action == "New file"),
        "BL3490: Ctrl+N (New file) must be present"
    );
    assert!(
        editor
            .iter()
            .any(|e| e.keys == "Ctrl+S" && e.action == "Save file"),
        "BL3490: Ctrl+S (Save file) must be present"
    );
    assert!(
        editor
            .iter()
            .any(|e| e.keys == "Ctrl+F" && e.action == "Find in file"),
        "BL3490: Ctrl+F (Find in file) must be present"
    );
}

/// BL3490: Filter returns all Editor shortcuts when query is empty.
#[test]
fn bl3490_filter_empty_returns_all_editor() {
    let indices = filter_editor_shortcuts("");
    let expected = SHORTCUTS
        .iter()
        .enumerate()
        .filter(|(_, e)| e.scope == "Editor")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(
        indices, expected,
        "BL3490: empty query must return all Editor shortcuts"
    );
}

/// BL3490: Filter by "save" returns only save-related shortcuts.
#[test]
fn bl3490_filter_save_matches_correct_rows() {
    let indices = filter_editor_shortcuts("save");
    assert!(
        !indices.is_empty(),
        "BL3490: 'save' query must match at least one shortcut"
    );
    for &i in &indices {
        let entry = &SHORTCUTS[i];
        assert_eq!(
            entry.scope, "Editor",
            "BL3490: filtered results must be Editor scope"
        );
        assert!(
            entry.action.to_lowercase().contains("save")
                || entry.keys.to_lowercase().contains("save"),
            "BL3490: 'save' match must contain 'save' in action or keys, got '{}' / '{}'",
            entry.action,
            entry.keys
        );
    }
}

/// BL3490: Filter by "ctrl+s" matches Save file shortcut.
#[test]
fn bl3490_filter_ctrl_s_matches_save() {
    let indices = filter_editor_shortcuts("ctrl+s");
    assert!(
        !indices.is_empty(),
        "BL3490: 'ctrl+s' must match at least one shortcut"
    );
    let matched: Vec<&str> = indices.iter().map(|&i| SHORTCUTS[i].action).collect();
    assert!(
        matched.contains(&"Save file"),
        "BL3490: 'ctrl+s' must match 'Save file', got {:?}",
        matched
    );
}

/// BL3490: Filter is case-insensitive.
#[test]
fn bl3490_filter_case_insensitive() {
    let lower = filter_editor_shortcuts("save");
    let upper = filter_editor_shortcuts("SAVE");
    let mixed = filter_editor_shortcuts("SaVe");
    assert_eq!(
        lower, upper,
        "BL3490: filter must be case-insensitive (lower vs upper)"
    );
    assert_eq!(
        lower, mixed,
        "BL3490: filter must be case-insensitive (lower vs mixed)"
    );
}

/// BL3490: Filter excludes non-Editor scope shortcuts.
#[test]
fn bl3490_filter_excludes_non_editor_scope() {
    let indices = filter_editor_shortcuts("launcher");
    assert!(
        indices.is_empty(),
        "BL3490: 'launcher' should not match any Editor shortcut"
    );
    // Verify Shell-scope "Open launcher" exists but is excluded
    assert!(
        SHORTCUTS
            .iter()
            .any(|e| e.action == "Open launcher" && e.scope == "Shell"),
        "BL3490: 'Open launcher' exists in Shell scope but must be excluded from Editor filter"
    );
}

/// BL3490: Instant filter duration is 80 ms per look-and-feel.md §9.
#[test]
fn bl3490_filter_duration_is_80ms() {
    assert_eq!(
        EDITOR_FILTER_MS, 80,
        "BL3490: filter duration must be 80 ms (instant token) per look-and-feel.md §9"
    );
}

/// BL3490: All Editor shortcuts have non-empty action and keys.
#[test]
fn bl3490_editor_shortcuts_have_action_and_keys() {
    for entry in SHORTCUTS.iter().filter(|e| e.scope == "Editor") {
        assert!(
            !entry.action.is_empty(),
            "BL3490: Editor shortcut must have non-empty action"
        );
        assert!(
            !entry.keys.is_empty(),
            "BL3490: Editor shortcut must have non-empty keys"
        );
    }
}

/// BL3490: Text Editor Shortcuts subtopic exists in Apps category.
#[test]
fn bl3490_text_editor_shortcuts_subtopic_exists() {
    let apps_cat = crate::CATEGORIES
        .iter()
        .find(|c| c.name == "Apps")
        .expect("BL3490: Apps category must exist");
    let subtopic = apps_cat
        .subtopics
        .iter()
        .find(|s| s.title == "Text Editor Shortcuts");
    assert!(
        subtopic.is_some(),
        "BL3490: 'Text Editor Shortcuts' subtopic must exist in Apps category"
    );
}

/// BL3490: Text Editor Shortcuts content contains anchor links.
#[test]
fn bl3490_content_contains_anchor_links() {
    let apps_cat = crate::CATEGORIES.iter().find(|c| c.name == "Apps").unwrap();
    let subtopic = apps_cat
        .subtopics
        .iter()
        .find(|s| s.title == "Text Editor Shortcuts")
        .unwrap();
    assert!(
        subtopic.content.contains("<a href=\"#editor-"),
        "BL3490: content must contain anchor links with #editor- prefix"
    );
    assert!(
        subtopic.content.contains("#editor-save"),
        "BL3490: content must contain #editor-save anchor"
    );
    assert!(
        subtopic.content.contains("#editor-new"),
        "BL3490: content must contain #editor-new anchor"
    );
}

/// BL3490: Content references kbd styling and surface.inset.
#[test]
fn bl3490_content_references_kbd_styling() {
    let apps_cat = crate::CATEGORIES.iter().find(|c| c.name == "Apps").unwrap();
    let subtopic = apps_cat
        .subtopics
        .iter()
        .find(|s| s.title == "Text Editor Shortcuts")
        .unwrap();
    assert!(
        subtopic.content.contains("kbd"),
        "BL3490: content must reference kbd styling"
    );
    assert!(
        subtopic.content.contains("surface.inset"),
        "BL3490: content must reference surface.inset background per look-and-feel.md §7"
    );
}

/// BL3490: Filter performance — filtering 17 entries completes well within 80 ms.
#[test]
fn bl3490_filter_completes_within_instant_token() {
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        let _ = filter_editor_shortcuts("save");
    }
    let elapsed = start.elapsed();
    // 1000 iterations should complete well within 80 ms total (each < 0.08 ms)
    assert!(
        elapsed.as_millis() < 80,
        "BL3490: 1000 filter calls must complete within 80 ms, took {} ms",
        elapsed.as_millis()
    );
}

/// BL3490: All 17 expected Editor shortcuts are present with correct keys.
#[test]
fn bl3490_all_expected_editor_shortcuts() {
    let expected = [
        ("New file", "Ctrl+N"),
        ("Open file", "Ctrl+O"),
        ("Save file", "Ctrl+S"),
        ("Save as", "Ctrl+Shift+S"),
        ("Close file", "Ctrl+W"),
        ("Find in file", "Ctrl+F"),
        ("Replace", "Ctrl+H"),
        ("Go to line", "Ctrl+G"),
        ("Select all", "Ctrl+A"),
        ("Cut", "Ctrl+X"),
        ("Copy", "Ctrl+C"),
        ("Paste", "Ctrl+V"),
        ("Undo", "Ctrl+Z"),
        ("Redo", "Ctrl+Shift+Z"),
        ("Bold", "Ctrl+B"),
        ("Italic", "Ctrl+I"),
        ("Print", "Ctrl+P"),
    ];
    let editor: Vec<&ShortcutEntry> = SHORTCUTS.iter().filter(|e| e.scope == "Editor").collect();
    for (action, keys) in &expected {
        assert!(
            editor
                .iter()
                .any(|e| e.action == *action && e.keys == *keys),
            "BL3490: missing Editor shortcut '{}' = '{}'",
            action,
            keys
        );
    }
}
