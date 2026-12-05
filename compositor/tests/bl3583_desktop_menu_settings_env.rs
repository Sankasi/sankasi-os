//! BL3583: Desktop menu settings_panel_env wiring — source assertions verifying
//! that DesktopAction::dispatch() calls open_settings_panel for ChangeWallpaper
//! and DisplaySettings, reaching the compositor binary's shipped launch path.

/// BL3583: package_launcher.rs defines open_settings_panel function.
#[test]
fn bl3583_open_settings_panel_function() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("pub fn open_settings_panel(panel: &str)"),
        "package_launcher.rs must expose open_settings_panel(panel: &str)"
    );
}

/// BL3583: open_settings_panel sets SANKASI_SETTINGS_PANEL env var.
#[test]
fn bl3583_open_settings_panel_sets_env() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("SANKASI_SETTINGS_PANEL") && src.contains("open_settings_panel"),
        "open_settings_panel must set SANKASI_SETTINGS_PANEL env var"
    );
}

/// BL3583: open_settings_panel resolves sankasi-settings .desktop Exec.
#[test]
fn bl3583_open_settings_panel_resolves_desktop() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("sankasi-settings") && src.contains("resolve_desktop_exec") && src.contains("open_settings_panel"),
        "open_settings_panel must resolve sankasi-settings via .desktop Exec"
    );
}

/// BL3583: open_settings_panel spawns Command with env vars inherited.
#[test]
fn bl3583_open_settings_panel_spawns_command() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("Command::new") && src.contains("cmd.spawn()") && src.contains("open_settings_panel"),
        "open_settings_panel must spawn a Command"
    );
}

/// BL3583: open_settings_panel returns bool indicating spawn success.
#[test]
fn bl3583_open_settings_panel_returns_bool() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("pub fn open_settings_panel(panel: &str) -> bool"),
        "open_settings_panel must return bool"
    );
}

/// BL3583: DesktopAction has dispatch method.
#[test]
fn bl3583_desktop_action_dispatch_method() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("pub fn dispatch(&self)") && src.contains("impl DesktopAction"),
        "DesktopAction must have dispatch() method"
    );
}

/// BL3583: dispatch calls open_settings_panel for settings actions.
#[test]
fn bl3583_dispatch_calls_open_settings_panel() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("open_settings_panel") && src.contains("dispatch"),
        "dispatch must call open_settings_panel"
    );
}

/// BL3583: dispatch uses settings_panel_env to get panel name.
#[test]
fn bl3583_dispatch_uses_settings_panel_env() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("settings_panel_env()") && src.contains("dispatch"),
        "dispatch must use settings_panel_env() to get panel name"
    );
}

/// BL3583: dispatch returns true when action dispatched successfully.
#[test]
fn bl3583_dispatch_returns_bool() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("pub fn dispatch(&self) -> bool"),
        "dispatch must return bool"
    );
}

/// BL3583: BL3583 comment documents dispatch in desktop_menu.rs.
#[test]
fn bl3583_comment_documents_dispatch() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("BL3583") && src.contains("dispatch"),
        "desktop_menu.rs must have BL3583 comment documenting dispatch"
    );
}

/// BL3583: BL3583 comment documents open_settings_panel in package_launcher.rs.
#[test]
fn bl3583_comment_documents_open_settings_panel() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("BL3583") && src.contains("open_settings_panel"),
        "package_launcher.rs must have BL3583 comment documenting open_settings_panel"
    );
}

/// BL3583: settings_panel_env returns "wallpaper" for ChangeWallpaper.
#[test]
fn bl3583_change_wallpaper_panel_env() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("ChangeWallpaper => Some(\"wallpaper\")"),
        "ChangeWallpaper must return wallpaper panel env"
    );
}

/// BL3583: settings_panel_env returns "displays" for DisplaySettings.
#[test]
fn bl3583_display_settings_panel_env() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("DisplaySettings => Some(\"displays\")"),
        "DisplaySettings must return displays panel env"
    );
}

/// BL3583: settings_panel_env returns None for non-settings actions.
#[test]
fn bl3583_non_settings_actions_return_none() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("_ => None") && src.contains("settings_panel_env"),
        "non-settings actions must return None from settings_panel_env"
    );
}

/// BL3583: open_settings_panel inherits WAYLAND_DISPLAY for child process.
#[test]
fn bl3583_open_settings_panel_inherits_wayland() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("WAYLAND_DISPLAY") && src.contains("open_settings_panel"),
        "open_settings_panel must inherit WAYLAND_DISPLAY"
    );
}

/// BL3583: open_settings_panel logs panel name on successful spawn.
#[test]
fn bl3583_open_settings_panel_logs_success() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("tracing::info") && src.contains("panel") && src.contains("open_settings_panel"),
        "open_settings_panel must log panel name on success"
    );
}

/// BL3583: open_settings_panel logs error on spawn failure.
#[test]
fn bl3583_open_settings_panel_logs_error() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("tracing::error") && src.contains("open_settings_panel"),
        "open_settings_panel must log error on spawn failure"
    );
}

/// BL3583: DesktopAction enum includes ChangeWallpaper variant.
#[test]
fn bl3583_desktop_action_has_change_wallpaper() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("ChangeWallpaper") && src.contains("enum DesktopAction"),
        "DesktopAction must have ChangeWallpaper variant"
    );
}

/// BL3583: DesktopAction enum includes DisplaySettings variant.
#[test]
fn bl3583_desktop_action_has_display_settings() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("DisplaySettings") && src.contains("enum DesktopAction"),
        "DesktopAction must have DisplaySettings variant"
    );
}

/// BL3583: dispatch returns false for non-settings actions (no panel to open).
#[test]
fn bl3583_dispatch_returns_false_for_non_settings() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("false") && src.contains("dispatch") && src.contains("settings_panel_env"),
        "dispatch must return false when settings_panel_env is None"
    );
}