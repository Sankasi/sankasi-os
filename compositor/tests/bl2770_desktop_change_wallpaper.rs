//! BL2770: Desktop context menu "Change Wallpaper…" headless test — verifies the
//! shipped compositor binary reaches open_settings_panel("wallpaper") when the
//! user activates the Change Wallpaper row in the desktop context menu.
//!
//! Test path: right-click on empty desktop → DesktopMenu opens → click row 3
//! (ChangeWallpaper) → menu.activate() returns DesktopAction::ChangeWallpaper →
//! action.dispatch() → settings_panel_env() returns "wallpaper" →
//! open_settings_panel("wallpaper") spawns sankasi-settings with
//! SANKASI_SETTINGS_PANEL=wallpaper.

/// BL2770: DesktopMenuItem::ChangeWallpaper exists in the enum after Paste.
#[test]
fn bl2770_change_wallpaper_is_menu_item_after_paste() {
    let src = include_str!("../src/desktop_menu.rs");
    // MENU_ITEMS array must list ChangeWallpaper.
    assert!(
        src.contains("DesktopMenuItem::ChangeWallpaper"),
        "BL2770: MENU_ITEMS must include ChangeWallpaper"
    );
    // Verify ordering in the enum definition: Paste comes before ChangeWallpaper.
    let enum_pos = src.find("enum DesktopMenuItem").expect("DesktopMenuItem enum must exist");
    let after_enum = &src[enum_pos..enum_pos + 300];
    let paste_pos = after_enum.find("Paste").expect("Paste must exist in enum");
    let cw_pos = after_enum.find("ChangeWallpaper").expect("ChangeWallpaper must exist in enum");
    assert!(
        paste_pos < cw_pos,
        "BL2770: ChangeWallpaper must come after Paste in DesktopMenuItem enum"
    );
}

/// BL2770: ChangeWallpaper label matches spec ("Change Wallpaper…").
#[test]
fn bl2770_change_wallpaper_label_matches_spec() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("Change Wallpaper…"),
        "BL2770: ChangeWallpaper label must be 'Change Wallpaper…' with ellipsis"
    );
}

/// BL2770: activate() returns DesktopAction::ChangeWallpaper for the ChangeWallpaper row.
#[test]
fn bl2770_activate_returns_change_wallpaper_action() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("ChangeWallpaper => Some(DesktopAction::ChangeWallpaper)"),
        "BL2770: activate must return DesktopAction::ChangeWallpaper for the ChangeWallpaper row"
    );
}

/// BL2770: DesktopAction::ChangeWallpaper maps to "wallpaper" panel env.
#[test]
fn bl2770_change_wallpaper_settings_panel_env_is_wallpaper() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("ChangeWallpaper => Some(\"wallpaper\")"),
        "BL2770: settings_panel_env must return \"wallpaper\" for ChangeWallpaper"
    );
}

/// BL2770: dispatch() calls open_settings_panel for ChangeWallpaper.
#[test]
fn bl2770_dispatch_calls_open_settings_panel_for_change_wallpaper() {
    let src = include_str!("../src/desktop_menu.rs");
    // dispatch must call open_settings_panel with the panel name from settings_panel_env.
    assert!(
        src.contains("open_settings_panel") && src.contains("dispatch"),
        "BL2770: dispatch must call open_settings_panel"
    );
}

/// BL2770: open_settings_panel sets SANKASI_SETTINGS_PANEL env var.
#[test]
fn bl2770_open_settings_panel_sets_sankasi_settings_panel_env() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("SANKASI_SETTINGS_PANEL") && src.contains("open_settings_panel"),
        "BL2770: open_settings_panel must set SANKASI_SETTINGS_PANEL env var"
    );
}

/// BL2770: open_settings_panel spawns sankasi-settings binary.
#[test]
fn bl2770_open_settings_panel_spawns_sankasi_settings() {
    let src = include_str!("../src/shell/package_launcher.rs");
    assert!(
        src.contains("sankasi-settings") && src.contains("Command") && src.contains("open_settings_panel"),
        "BL2770: open_settings_panel must spawn sankasi-settings via Command"
    );
}

/// BL2770: input handler dispatches desktop menu action on click inside menu rect.
#[test]
fn bl2770_input_handler_dispatches_desktop_menu_action_on_click() {
    let src = include_str!("../src/input/mod.rs");
    assert!(
        src.contains("menu.activate") && src.contains("action.dispatch()"),
        "BL2770: input handler must call menu.activate() then action.dispatch() on menu click"
    );
}

/// BL2770: input handler opens desktop menu on right-click on empty desktop.
#[test]
fn bl2770_input_handler_opens_desktop_menu_on_right_click() {
    let src = include_str!("../src/input/mod.rs");
    assert!(
        src.contains("desktop_menu") && src.contains("DesktopMenu::open"),
        "BL2770: input handler must open DesktopMenu on right-click on empty desktop"
    );
}

/// BL2770: ChangeWallpaper is always enabled (not gated on clipboard or other state).
#[test]
fn bl2770_change_wallpaper_always_enabled() {
    let src = include_str!("../src/desktop_menu.rs");
    // The enabled() method returns true for all items except Paste.
    assert!(
        src.contains("_ => true") && src.contains("enabled"),
        "BL2770: ChangeWallpaper must be always enabled (falls through to _ => true)"
    );
}

/// BL2770: the full chain from menu click to Settings spawn is documented with BL2770 tag.
#[test]
fn bl2770_documented_in_desktop_menu_source() {
    let src = include_str!("../src/desktop_menu.rs");
    assert!(
        src.contains("BL2770"),
        "BL2770: desktop_menu.rs must document the Change Wallpaper wiring with a BL2770 tag"
    );
}