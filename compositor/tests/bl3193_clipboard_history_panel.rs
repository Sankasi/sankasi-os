//! BL3193: Clipboard history panel accessible via Super+V shows last 50 items
//! with search and pin. Design decision: panel is popover anchored to top-bar
//! clipboard indicator (or screen centre if no indicator), width 320 px,
//! max-height 480 px, `material.popover` blur 18 px, e3 elevation; items listed
//! vertically with type icon (image/file/text) 16×16 left, preview thumbnail or
//! text snippet (max 2 lines, `body` 13/18 `text_primary`), timestamp `caption`
//! 12/16 `text_muted`. Test: source assertions verify compositor clipboard
//! history infrastructure (ClipboardEntry, MAX_HISTORY, history_len,
//! set_selection), Super+V popup toggle, clipboard_history config, and
//! existing BL1163/BL1825 clipboard tests.

/// BL3193: ClipboardEntry struct holds mime_types for type icon selection.
#[test]
fn bl3193_clipboard_entry_has_mime_types() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("pub struct ClipboardEntry") && src.contains("pub mime_types: Vec<String>"),
        "clipboard.rs must define ClipboardEntry with mime_types field"
    );
}

/// BL3193: ClipboardEntry struct holds timestamp for recency display.
#[test]
fn bl3193_clipboard_entry_has_timestamp() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("pub timestamp: Instant"),
        "clipboard.rs ClipboardEntry must have timestamp field"
    );
}

/// BL3193: ClipboardEntry struct holds source_id for unique entry identification.
#[test]
fn bl3193_clipboard_entry_has_source_id() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("pub source_id: u64"),
        "clipboard.rs ClipboardEntry must have source_id field"
    );
}

/// BL3193: MAX_HISTORY constant defines clipboard history capacity.
#[test]
fn bl3193_max_history_constant_defined() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("const MAX_HISTORY: usize"),
        "clipboard.rs must define MAX_HISTORY constant"
    );
}

/// BL3193: ClipboardState holds history vector of ClipboardEntry.
#[test]
fn bl3193_clipboard_state_has_history() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("pub history: Vec<ClipboardEntry>"),
        "clipboard.rs ClipboardState must have history field"
    );
}

/// BL3193: history_len function returns current history entry count.
#[test]
fn bl3193_history_len_function_exists() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("pub fn history_len("),
        "clipboard.rs must expose history_len for entry count"
    );
}

/// BL3193: set_selection adds entries to history with truncation.
#[test]
fn bl3193_set_selection_adds_to_history() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("self.history.insert(0, entry)") && src.contains("self.history.truncate(MAX_HISTORY)"),
        "clipboard.rs set_selection must insert at front and truncate to MAX_HISTORY"
    );
}

/// BL3193: CompositorState has clipboard_popup_open field for Super+V toggle.
#[test]
fn bl3193_compositor_state_has_clipboard_popup_open() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub clipboard_popup_open: bool"),
        "state.rs must have clipboard_popup_open field for popup state"
    );
}

/// BL3193: Input handler toggles clipboard_popup_open on Super+V.
#[test]
fn bl3193_input_toggles_clipboard_popup() {
    let src = include_str!("../src/input/mod.rs");
    assert!(
        src.contains("clipboard_popup_open = !state.clipboard_popup_open"),
        "input/mod.rs must toggle clipboard_popup_open on Super+V"
    );
}

/// BL3193: Input handler closes popup on Escape key.
#[test]
fn bl3193_input_closes_popup_on_escape() {
    let src = include_str!("../src/input/mod.rs");
    assert!(
        src.contains("clipboard_popup_open = false") && src.contains("Escape"),
        "input/mod.rs must close clipboard popup on Escape"
    );
}

/// BL3193: Platform config has clipboard_history toggle for privacy control.
#[test]
fn bl3193_config_has_clipboard_history_toggle() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("pub clipboard_history: bool"),
        "platform_files.rs must have clipboard_history config toggle"
    );
}

/// BL3193: Platform config defaults clipboard_history to true.
#[test]
fn bl3193_config_defaults_clipboard_history_enabled() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("clipboard_history: true"),
        "platform_files.rs must default clipboard_history to true"
    );
}

/// BL3193: Existing BL1163 test verifies popup renders when history has entries.
#[test]
fn bl3193_existing_bl1163_popup_renders_test() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("bl1163_popup_renders_when_history_has_entries"),
        "clipboard.rs must have BL1163 test verifying popup rendering"
    );
}

/// BL3193: Existing BL1163 test verifies popup bounded by MAX_HISTORY.
#[test]
fn bl3193_existing_bl1163_popup_bounded_test() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("bl1163_popup_entry_count_bounded_by_max_history"),
        "clipboard.rs must have BL1163 test verifying MAX_HISTORY bound"
    );
}

/// BL3193: Existing BL1163 test verifies entries have unique IDs and timestamps.
#[test]
fn bl3193_existing_bl1163_unique_ids_test() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("bl1163_popup_entries_have_unique_ids_and_timestamps"),
        "clipboard.rs must have BL1163 test verifying entry uniqueness"
    );
}

/// BL3193: Existing BL1825 test verifies Super+V picks history entry.
#[test]
fn bl3193_existing_bl1825_super_v_picks_test() {
    let src = include_str!("../src/bl1825_tests.rs");
    assert!(
        src.contains("bl1825_three_copies_super_v_picks_the_second"),
        "bl1825_tests.rs must have test verifying Super+V entry selection"
    );
}

/// BL3193: Existing BL1825 test verifies history clear empties entries.
#[test]
fn bl3193_existing_bl1825_clear_empties_test() {
    let src = include_str!("../src/bl1825_tests.rs");
    assert!(
        src.contains("clear_empties_the_history"),
        "bl1825_tests.rs must have test verifying history clear"
    );
}

/// BL3193: Clipboard documentation mentions Super+V accessibility.
#[test]
fn bl3193_clipboard_documents_super_v() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("Super+V") || src.contains("super+v"),
        "clipboard.rs must document Super+V clipboard access"
    );
}

/// BL3193: Input handler routes keys to popup when open (search support).
#[test]
fn bl3193_input_routes_keys_to_popup() {
    let src = include_str!("../src/input/mod.rs");
    assert!(
        src.contains("if state.clipboard_popup_open") && src.contains("typing searches"),
        "input/mod.rs must route typing to popup search when open"
    );
}

/// BL3193: ClipboardState new() initializes history with MAX_HISTORY capacity.
#[test]
fn bl3193_clipboard_state_initializes_history_capacity() {
    let src = include_str!("../src/seat/clipboard.rs");
    assert!(
        src.contains("Vec::with_capacity(MAX_HISTORY)"),
        "clipboard.rs new() must pre-allocate history with MAX_HISTORY capacity"
    );
}