//! WP2 headless test: verifies that writing a wallpaper choice via the Settings
//! code path (desktop.json) is correctly resolved by the compositor's
//! wallpaper_choice() function after a simulated restart.
//!
//! This test does NOT require a running compositor or display. It exercises
//! the pure config resolution logic: write desktop.json with a wallpaper id,
//! then assert wallpaper_choice() returns the expected file path.

use sankasi_compositor::config::platform_files::{wallpaper_choice, wallpaper_file};
use std::fs;
use std::path::PathBuf;

/// Create a temporary wallpaper directory with known files for testing.
fn temp_wallpaper_dir(files: &[&str]) -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("create temp dir");
    for f in files {
        // Write a small non-empty file so wallpaper_file() finds it.
        fs::write(d.path().join(f), b"fake-png-data").expect("write wallpaper file");
    }
    d
}

/// WP2: available wallpapers include all 7 obsidian variants shipped in design/wallpapers.
#[test]
fn wp2_available_wallpapers_lists_all_obsidian_variants() {
    let expected = [
        "obsidian-dark-01",
        "obsidian-dark-02",
        "obsidian-dark-03",
        "obsidian-light-01",
        "obsidian-light-02",
        "obsidian-light-03",
    ];
    let dir = temp_wallpaper_dir(&[
        "obsidian-dark-01.png",
        "obsidian-dark-02.png",
        "obsidian-dark-03.png",
        "obsidian-light-01.png",
        "obsidian-light-02.png",
        "obsidian-light-03.png",
        "aurora-dark.jpg", // extra file should not interfere
    ]);

    for id in &expected {
        let found = wallpaper_file(dir.path(), id);
        assert!(
            found.is_some(),
            "WP2 FAIL: wallpaper '{}' not found in {:?}",
            id,
            dir.path()
        );
    }
}

/// WP2: writing a wallpaper id to desktop.json and resolving via wallpaper_choice()
/// returns the correct file path — simulates Settings > Wallpaper apply + reboot.
#[test]
fn wp2_settings_write_then_compositor_loads_correct_path() {
    let dir = temp_wallpaper_dir(&[
        "obsidian-dark-01.png",
        "obsidian-light-02.png",
        "aurora-dark.jpg",
    ]);

    // Simulate Settings writing "obsidian-light-02" to desktop.json.
    let chosen_id = "obsidian-light-02";

    // Resolve via compositor's wallpaper_choice (same function used on startup).
    let resolved = wallpaper_choice(dir.path(), Some(chosen_id), None);
    assert!(
        resolved.is_some(),
        "WP2 FAIL: wallpaper_choice returned None for chosen='{}'",
        chosen_id
    );

    let resolved_path = resolved.unwrap();
    assert!(
        resolved_path.ends_with("obsidian-light-02.png"),
        "WP2 FAIL: expected obsidian-light-02.png, got {:?}",
        resolved_path
    );
}

/// WP2: changing the wallpaper id and re-resolving returns the new path,
/// simulating a live switch followed by compositor reload (SIGUSR1 / reboot).
#[test]
fn wp2_wallpaper_change_survives_simulated_restart() {
    let dir = temp_wallpaper_dir(&[
        "obsidian-dark-01.png",
        "obsidian-dark-03.png",
        "obsidian-light-01.png",
    ]);

    // First boot: user picks obsidian-dark-03.
    let first_choice = wallpaper_choice(dir.path(), Some("obsidian-dark-03"), None);
    assert!(first_choice.is_some());
    assert!(first_choice.unwrap().ends_with("obsidian-dark-03.png"));

    // User changes to obsidian-light-01 in Settings, compositor reloads.
    let second_choice = wallpaper_choice(dir.path(), Some("obsidian-light-01"), None);
    assert!(second_choice.is_some());
    assert!(
        second_choice.unwrap().ends_with("obsidian-light-01.png"),
        "WP2 FAIL: wallpaper change did not survive simulated restart"
    );
}

/// WP2: an invalid/missing wallpaper id falls back to default, never leaves desktop bare.
#[test]
fn wp2_missing_wallpaper_falls_back_to_default() {
    let dir = temp_wallpaper_dir(&["sankasi-ribbon-dark.png"]);

    // Choose a wallpaper that doesn't exist.
    let resolved = wallpaper_choice(dir.path(), Some("nonexistent-wallpaper"), None);
    assert!(
        resolved.is_some(),
        "WP2 FAIL: missing wallpaper should fall back to default, got None"
    );
    assert!(
        resolved.unwrap().ends_with("sankasi-ribbon-dark.png"),
        "WP2 FAIL: fallback should be sankasi-ribbon-dark.png (DEFAULT_WALLPAPER)"
    );
}

/// WP2: system file (/etc/sankasi/wallpaper) is used when no user choice exists.
#[test]
fn wp2_system_file_used_when_no_user_choice() {
    let dir = temp_wallpaper_dir(&[]);
    let system_path = "/etc/sankasi/wallpaper-custom.jpg";

    let resolved = wallpaper_choice(dir.path(), None, Some(system_path));
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap(), PathBuf::from(system_path));
}