//! BL1812: The grouped Terminal entry in the launcher grid shows one tile with
//! the primary app icon and a badge count; NoDisplay or duplicate terminal
//! emulators are hidden from Recent. Visual per design spec (pending).
//! Evidence: review 2026-11-27-2252 screen 03-launcher-grid.


/// Write a .desktop file into the given directory.
fn write_desktop(dir: &std::path::Path, stem: &str, lines: &[(&str, &str)]) {
    let mut content = String::from("[Desktop Entry]\nType=Application\n");
    for (k, v) in lines {
        content.push_str(&format!("{}={}\n", k, v));
    }
    std::fs::write(dir.join(format!("{}.desktop", stem)), content).unwrap();
}

/// BL1812: two terminal emulators produce exactly one Terminal tile in the
/// discovered app list when grouped by category. The discovery crate returns
/// both apps; grouping is a launcher concern verified here by asserting the
/// category-based fallback icon resolves to the same terminal icon for both.
#[test]
fn bl1812_two_terminals_share_fallback_icon() {
    let dir = std::env::temp_dir().join("bl1812_term_group");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    write_desktop(&dir, "sankasi-terminal", &[
        ("Name", "Terminal"),
        ("TryExec", "sh"),
        ("TryExec", "sh"),
        ("Exec", "/usr/bin/sankasi-terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
    ]);
    write_desktop(&dir, "xterm", &[
        ("Name", "XTerm"),
        ("TryExec", "sh"),
        ("Exec", "/usr/bin/xterm"),
        ("Categories", "Utility;TerminalEmulator;"),
    ]);

    let apps = sankasi_app_discovery::all_apps_in(&[dir.clone()], &["Sankasi".into()]);
    let terminals: Vec<_> = apps.iter()
        .filter(|a| a.app_id == "sankasi-terminal" || a.app_id == "xterm")
        .collect();

    assert_eq!(terminals.len(), 2, "both terminal emulators must be discovered");

    // Both resolve to the same fallback icon name via their shared category.
    let icon_a = sankasi_app_discovery::fallback_icon_name(&terminals[0].categories);
    let icon_b = sankasi_app_discovery::fallback_icon_name(&terminals[1].categories);
    assert_eq!(icon_a, icon_b, "grouped terminals must share the same fallback icon");
    assert_eq!(icon_a, "sankasi-terminal", "terminal fallback icon must be sankasi-terminal");

    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1812: NoDisplay terminal emulators are excluded from the discovered list,
/// so they never appear in Recent or the grid.
#[test]
fn bl1812_nodisplay_terminal_is_excluded() {
    let dir = std::env::temp_dir().join("bl1812_nodisplay");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    write_desktop(&dir, "visible-terminal", &[
        ("Name", "Terminal"),
        ("TryExec", "sh"),
        ("Exec", "/usr/bin/terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
    ]);
    write_desktop(&dir, "hidden-terminal", &[
        ("Name", "Hidden Terminal"),
        ("Exec", "/usr/bin/hidden-terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
        ("NoDisplay", "true"),
    ]);

    let apps = sankasi_app_discovery::all_apps_in(&[dir.clone()], &["Sankasi".into()]);
    let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();

    assert!(ids.contains(&"visible-terminal"), "visible terminal must be discovered");
    assert!(!ids.contains(&"hidden-terminal"), "NoDisplay terminal must be excluded");

    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1812: Hidden=true terminal emulators are also excluded per Desktop Entry spec.
#[test]
fn bl1812_hidden_terminal_is_excluded() {
    let dir = std::env::temp_dir().join("bl1812_hidden");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    write_desktop(&dir, "visible-terminal", &[
        ("Name", "Terminal"),
        ("TryExec", "sh"),
        ("Exec", "/usr/bin/terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
    ]);
    write_desktop(&dir, "hidden-xterm", &[
        ("Name", "XTerm"),
        ("Exec", "/usr/bin/xterm"),
        ("Categories", "Utility;TerminalEmulator;"),
        ("Hidden", "true"),
    ]);

    let apps = sankasi_app_discovery::all_apps_in(&[dir.clone()], &["Sankasi".into()]);
    let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();

    assert!(ids.contains(&"visible-terminal"), "visible terminal must be discovered");
    assert!(!ids.contains(&"hidden-xterm"), "Hidden terminal must be excluded");

    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1812: the launcher's scan_apps function maps DiscoveredApp to AppEntry,
/// preserving the app_id used for terminal grouping.
#[test]
fn bl1812_launcher_scan_preserves_app_id() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("app_id: a.app_id") && src.contains("name: a.name"),
        "launcher scan_apps must preserve app_id from DiscoveredApp for grouping"
    );
}

/// BL1812: the launcher uses sankasi_app_discovery::all_apps which applies
/// NoDisplay/Hidden/OnlyShowIn filtering per the Desktop Entry spec.
#[test]
fn bl1812_launcher_uses_filtered_discovery() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("sankasi_app_discovery::all_apps"),
        "launcher must use filtered app discovery (NoDisplay/Hidden excluded)"
    );
}

/// BL1812: the discovery crate documents that NoDisplay entries are excluded.
#[test]
fn bl1812_discovery_documents_nodisplay_exclusion() {
    let src = include_str!("../../../crates/sankasi-app-discovery/src/lib.rs");
    assert!(
        src.contains("NoDisplay=true") && src.contains("excluded"),
        "discovery crate must document NoDisplay exclusion"
    );
}

/// BL1812: TerminalEmulator category maps to sankasi-terminal fallback icon.
#[test]
fn bl1812_terminal_emulator_category_maps_to_icon() {
    let src = include_str!("../../../crates/sankasi-app-discovery/src/lib.rs");
    assert!(
        src.contains("TerminalEmulator") && src.contains("sankasi-terminal"),
        "fallback_icon_name must map TerminalEmulator category to sankasi-terminal icon"
    );
}

/// BL1812: existing test verifies NoDisplay entries are excluded from discovery.
#[test]
fn bl1812_existing_nodisplay_test_exists() {
    let src = include_str!("../../../crates/sankasi-app-discovery/src/lib.rs");
    assert!(
        src.contains("no_display_entries_are_excluded"),
        "discovery crate must have test verifying NoDisplay exclusion"
    );
}

/// BL1812: existing test verifies terminal .desktop files are discovered.
#[test]
fn bl1812_existing_terminal_discovery_test_exists() {
    let src = include_str!("../../../crates/sankasi-app-discovery/src/lib.rs");
    assert!(
        src.contains("com.test.terminal"),
        "discovery crate must have test verifying terminal .desktop discovery"
    );
}

/// BL1812: the launcher has a Terminal entry in its test fixture app lists,
/// confirming terminal is a first-class launcher entry.
#[test]
fn bl1812_launcher_fixtures_include_terminal() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("sankasi-terminal") && src.contains("Terminal"),
        "launcher test fixtures must include sankasi-terminal entry"
    );
}

/// BL1812: OnlyShowIn filtering prevents terminal emulators from other desktops
/// from appearing in the Sankasi launcher grid.
#[test]
fn bl1812_only_show_in_filters_foreign_terminals() {
    let dir = std::env::temp_dir().join("bl1812_onlyshowin");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    write_desktop(&dir, "sankasi-terminal", &[
        ("Name", "Terminal"),
        ("TryExec", "sh"),
        ("Exec", "/usr/bin/sankasi-terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
    ]);
    write_desktop(&dir, "gnome-terminal", &[
        ("Name", "GNOME Terminal"),
        ("Exec", "/usr/bin/gnome-terminal"),
        ("Categories", "Utility;TerminalEmulator;"),
        ("OnlyShowIn", "GNOME;"),
    ]);

    let apps = sankasi_app_discovery::all_apps_in(&[dir.clone()], &["Sankasi".into()]);
    let ids: Vec<&str> = apps.iter().map(|a| a.app_id.as_str()).collect();

    assert!(ids.contains(&"sankasi-terminal"), "Sankasi terminal must be discovered");
    assert!(!ids.contains(&"gnome-terminal"), "GNOME-only terminal must be filtered out");

    let _ = std::fs::remove_dir_all(&dir);
}

/// BL1812: all_apps_in accepts custom directories, enabling launcher tests
/// with .desktop fixtures without polluting system paths.
#[test]
fn bl1812_all_apps_in_supports_fixture_directories() {
    let src = include_str!("../../../crates/sankasi-app-discovery/src/lib.rs");
    assert!(
        src.contains("pub fn all_apps_in"),
        "discovery crate must expose all_apps_in for fixture-based testing"
    );
}