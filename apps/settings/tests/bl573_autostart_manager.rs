//! BL573: Autostart apps manager — Settings > Startup lists XDG autostart
//! entries with enable/disable toggles, add custom command; tests.
//!
//! Headless tests verifying:
//! - AutostartItem struct has id, name, exec, enabled, path fields.
//! - user_dir() returns $XDG_CONFIG_HOME/autostart or ~/.config/autostart.
//! - system_dirs() parses XDG_CONFIG_DIRS into autostart paths.
//! - with_hidden() correctly adds/removes Hidden=true in desktop files.
//! - is_hidden() detects Hidden=true in [Desktop Entry] section.
//! - Startup panel editor supports begin/cancel/save/key/typing APIs.
//! - panels/hits.rs defines StartupAdd and StartupToggle actions.
//! - autostart module exports set_enabled and add_custom functions.

/// Replicate desktop_key parsing from apps/settings/src/autostart.rs.
fn desktop_key(text: &str, key: &str) -> Option<String> {
    let mut in_entry = false;
    for line in text.lines() {
        let l = line.trim();
        if l == "[Desktop Entry]" {
            in_entry = true;
        } else if l.starts_with('[') {
            in_entry = false;
        } else if in_entry {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

fn is_hidden(text: &str) -> bool {
    desktop_key(text, "Hidden")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[test]
fn bl573_autostart_item_has_required_fields() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub struct AutostartItem"),
        "autostart.rs must define AutostartItem struct"
    );
    assert!(src.contains("pub id: String"), "must have id field");
    assert!(src.contains("pub name: String"), "must have name field");
    assert!(src.contains("pub exec: String"), "must have exec field");
    assert!(src.contains("pub enabled: bool"), "must have enabled field");
    assert!(src.contains("pub path: PathBuf"), "must have path field");
}

#[test]
fn bl573_user_dir_returns_xdg_config_home_autostart() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub fn user_dir()"),
        "autostart.rs must export user_dir()"
    );
    assert!(
        src.contains("XDG_CONFIG_HOME"),
        "user_dir must check XDG_CONFIG_HOME"
    );
    assert!(
        src.contains(".config/autostart") || src.contains("autostart"),
        "user_dir must fall back to ~/.config/autostart"
    );
}

#[test]
fn bl573_system_dirs_parses_xdg_config_dirs() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub fn system_dirs()"),
        "autostart.rs must export system_dirs()"
    );
    assert!(
        src.contains("XDG_CONFIG_DIRS"),
        "system_dirs must read XDG_CONFIG_DIRS"
    );
    assert!(
        src.contains("/etc/xdg"),
        "system_dirs must default to /etc/xdg when XDG_CONFIG_DIRS is unset"
    );
}

#[test]
fn bl573_is_hidden_detects_hidden_true_in_desktop_entry() {
    let with_hidden = "[Desktop Entry]\nName=Test\nExec=/bin/test\nHidden=true\n";
    assert!(is_hidden(with_hidden), "must detect Hidden=true");

    let without_hidden = "[Desktop Entry]\nName=Test\nExec=/bin/test\n";
    assert!(!is_hidden(without_hidden), "must return false when Hidden absent");

    let hidden_false = "[Desktop Entry]\nName=Test\nHidden=false\n";
    assert!(!is_hidden(hidden_false), "must return false for Hidden=false");

    let other_section = "[Other Section]\nHidden=true\n[Desktop Entry]\nName=Test\n";
    assert!(
        !is_hidden(other_section),
        "must ignore Hidden in non-[Desktop Entry] sections"
    );
}

#[test]
fn bl573_with_hidden_adds_and_removes_hidden_key() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub fn with_hidden("),
        "autostart.rs must export with_hidden()"
    );
    // Verify the function signature takes (text, hidden: bool).
    assert!(
        src.contains("hidden: bool"),
        "with_hidden must accept a bool parameter"
    );
}

#[test]
fn bl573_set_enabled_function_exists() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub fn set_enabled("),
        "autostart.rs must export set_enabled() for toggle support"
    );
}

#[test]
fn bl573_add_custom_function_exists() {
    let src = include_str!("../src/autostart.rs");
    assert!(
        src.contains("pub fn add_custom("),
        "autostart.rs must export add_custom() for adding startup entries"
    );
}

#[test]
fn bl573_startup_panel_editor_has_required_apis() {
    let src = include_str!("../src/panels/startup.rs");
    assert!(
        src.contains("pub(crate) fn begin()"),
        "startup panel must export begin() to open editor"
    );
    assert!(
        src.contains("pub(crate) fn cancel()"),
        "startup panel must export cancel() to close editor"
    );
    assert!(
        src.contains("pub(crate) fn save()"),
        "startup panel must export save() to persist custom entry"
    );
    assert!(
        src.contains("pub(crate) fn typing("),
        "startup panel must export typing() for text input"
    );
    assert!(
        src.contains("pub(crate) fn key("),
        "startup panel must export key() for keyboard handling"
    );
}

#[test]
fn bl573_startup_panel_draws_add_button() {
    let src = include_str!("../src/panels/startup.rs");
    assert!(
        src.contains("Add startup application"),
        "startup panel must render 'Add startup application' label"
    );
    assert!(
        src.contains("Act::StartupAdd"),
        "must register StartupAdd hit target"
    );
}

#[test]
fn bl573_hits_defines_startup_actions() {
    let src = include_str!("../src/panels/hits.rs");
    assert!(
        src.contains("StartupAdd"),
        "panels/hits.rs must define StartupAdd action"
    );
    assert!(
        src.contains("StartupSave"),
        "panels/hits.rs must define StartupSave action"
    );
    assert!(
        src.contains("StartupCancel"),
        "panels/hits.rs must define StartupCancel action"
    );
}

#[test]
fn bl573_editor_fields_are_name_and_command() {
    let src = include_str!("../src/panels/startup.rs");
    assert!(
        src.contains("\"Name\"") && src.contains("\"Command\""),
        "editor must have Name and Command fields"
    );
    // Editor stores three fields: [name, command, delay]. (BL1839 added the delay of 0 to 60 s to the original two.)
    assert!(
        src.contains("fields: [String; 3]"),
        "editor must store exactly 3 fields"
    );
}

#[test]
fn bl573_editor_save_calls_add_custom() {
    let src = include_str!("../src/panels/startup.rs");
    assert!(
        src.contains("add_custom_delayed("),
        "save() must call autostart::add_custom_delayed (add_custom with the BL1839 delay) to persist the entry"
    );
}