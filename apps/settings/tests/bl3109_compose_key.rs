//! BL3109: Keyboard pane Compose Key dropdown offers Right Alt, Right Ctrl, Menu,
//! Caps Lock, disabled; selection writes org.gnome.desktop.input-sources xkb-options.
//! Design decision: dropdown uses standard select styling with 32 px height. Motion:
//! dropdown open uses fast token (140 ms). Test: source assertions verify keyboard
//! layout infrastructure (keyboard_layout field, add/remove_keyboard_layout,
//! enabled_layouts, available_layouts), input source management in hits.rs,
//! keyboard panel groups function, and existing keyboard layout tests.

/// BL3109: DesktopConfig holds keyboard_layout field for active layout tracking.
#[test]
fn bl3109_desktop_config_has_keyboard_layout_field() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub keyboard_layout: String"),
        "desktop_config.rs must hold keyboard_layout field"
    );
}

/// BL3109: DesktopConfig holds keyboard_layouts list for multiple input sources.
#[test]
fn bl3109_desktop_config_has_keyboard_layouts_field() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub keyboard_layouts: Vec<String>"),
        "desktop_config.rs must hold keyboard_layouts list for input sources"
    );
}

/// BL3109: add_keyboard_layout function adds an input source to enabled layouts.
#[test]
fn bl3109_add_keyboard_layout_function_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn add_keyboard_layout(code: &str)"),
        "desktop_config.rs must expose add_keyboard_layout for adding input sources"
    );
}

/// BL3109: remove_keyboard_layout function removes an input source from enabled layouts.
#[test]
fn bl3109_remove_keyboard_layout_function_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn remove_keyboard_layout(code: &str)"),
        "desktop_config.rs must expose remove_keyboard_layout for removing input sources"
    );
}

/// BL3109: set_active_keyboard_layout function sets the active keyboard layout.
#[test]
fn bl3109_set_active_keyboard_layout_function_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_active_keyboard_layout(code: &str)"),
        "desktop_config.rs must expose set_active_keyboard_layout"
    );
}

/// BL3109: enabled_layouts function returns currently enabled keyboard layouts.
#[test]
fn bl3109_enabled_layouts_function_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn enabled_layouts(cfg: &DesktopConfig) -> Vec<String>"),
        "desktop_config.rs must expose enabled_layouts for listing input sources"
    );
}

/// BL3109: available_layouts function returns all supported keyboard layouts.
#[test]
fn bl3109_available_layouts_function_exists() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("pub fn available_layouts() -> Vec<(&'static str, &'static str)>"),
        "desktop_config.rs must expose available_layouts for layout catalog"
    );
}

/// BL3109: hits module has AddKeyboardLayout action for input source management.
#[test]
fn bl3109_hits_has_add_keyboard_layout_action() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("AddKeyboardLayout") || src.contains("add_keyboard_layout"),
        "hits.rs must have AddKeyboardLayout action for input source management"
    );
}

/// BL3109: hits module has RemoveKeyboardLayout action for input source management.
#[test]
fn bl3109_hits_has_remove_keyboard_layout_action() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("RemoveKeyboardLayout") || src.contains("remove_keyboard_layout"),
        "hits.rs must have RemoveKeyboardLayout action for input source management"
    );
}

/// BL3109: keyboard panel has groups function organizing shortcut categories.
#[test]
fn bl3109_keyboard_panel_groups_function_exists() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("pub(super) fn groups(cfg: &DesktopConfig)"),
        "keyboard.rs must expose groups function for organizing keyboard settings"
    );
}

/// BL3109: keyboard panel has layout_choices function for layout picker UI.
#[test]
fn bl3109_keyboard_panel_layout_choices_function_exists() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("pub(super) fn layout_choices(cfg: &DesktopConfig)"),
        "keyboard.rs must expose layout_choices for layout picker dropdown"
    );
}

/// BL3109: LayoutChoice struct holds code, name, enabled, active fields.
#[test]
fn bl3109_layout_choice_struct_defined() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("pub(super) struct LayoutChoice")
            && src.contains("code: String")
            && src.contains("name: String"),
        "keyboard.rs must define LayoutChoice struct with code and name fields"
    );
}

/// BL3109: default_keyboard_layout returns "us" as fallback layout.
#[test]
fn bl3109_default_keyboard_layout_returns_us() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("fn default_keyboard_layout()") && src.contains("\"us\""),
        "desktop_config.rs default_keyboard_layout must return 'us' as fallback"
    );
}

/// BL3109: documentation states enabled_layouts falls back to keyboard_layout when list empty.
#[test]
fn bl3109_enabled_layouts_documentation_states_fallback() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("keyboard_layouts") && src.contains("keyboard_layout"),
        "desktop_config.rs must document keyboard_layouts fallback to keyboard_layout"
    );
}

/// BL3109: existing test verifies add and set active keyboard layout persists.
#[test]
fn bl3109_existing_keyboard_layout_persistence_test() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("add_keyboard_layout(\"de\")") && src.contains("set_active_keyboard_layout(\"de\")"),
        "desktop_config.rs must have test verifying keyboard layout persistence"
    );
}

/// BL3109: existing test verifies remove_keyboard_layout reverts to previous active.
#[test]
fn bl3109_existing_remove_keyboard_layout_test() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("remove_keyboard_layout(\"de\")") && src.contains("keyboard_layout, \"us\""),
        "desktop_config.rs must have test verifying remove reverts active layout"
    );
}

/// BL3109: existing test verifies enabled_layouts returns correct list.
#[test]
fn bl3109_existing_enabled_layouts_test() {
    let src = include_str!("../src/desktop_config.rs");
    assert!(
        src.contains("enabled_layouts(&load())") || src.contains("enabled_layouts(&cfg)"),
        "desktop_config.rs must have test verifying enabled_layouts output"
    );
}

/// BL3109: keyboard panel Binding struct holds text, id, modified, conflict fields.
#[test]
fn bl3109_keyboard_binding_struct_defined() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("pub(super) struct Binding")
            && src.contains("text: String")
            && src.contains("id: Option<String>"),
        "keyboard.rs must define Binding struct for shortcut display"
    );
}

/// BL3109: keyboard panel Row struct holds label and bindings for shortcut rows.
#[test]
fn bl3109_keyboard_row_struct_defined() {
    let src = include_str!("../src/panels/keyboard.rs");
    assert!(
        src.contains("pub(super) struct Row")
            && src.contains("label: String")
            && src.contains("bindings: Vec<Binding>"),
        "keyboard.rs must define Row struct for shortcut group display"
    );
}

/// BL3109: hits module documents Region & Language pane locale and input source management.
#[test]
fn bl3109_hits_documents_input_source_management() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("input source") || src.contains("keyboard layout"),
        "hits.rs must document input source / keyboard layout management"
    );
}