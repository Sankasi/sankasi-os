//! BL395: Appearance pane live theme — desktop.json theme_mode changes
//! propagate to compositor chrome tokens (bar_top, border_active) without
//! restart. The compositor's load_active_theme() reads theme_mode from
//! ~/.config/sankasi/desktop.json when no platform theme cache exists,
//! switching between dark and light variants.
//!
//! This test writes a minimal desktop.json into a temp HOME, calls
//! load_active_theme(), and asserts that the returned Theme variant and
//! surface colours match the requested mode. It then flips the mode and
//! re-loads, asserting the variant changed.
//!
//! NOTE: Tests run serially (via #[serial] or by using unique HOME dirs)
//! because load_active_theme() reads HOME at call time.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

// Serialise tests that mutate HOME so parallel test runners don't interfere.
static HOME_LOCK: Mutex<()> = Mutex::new(());

/// Write a minimal desktop.json with the given theme_mode into
/// $home/.config/sankasi/desktop.json.
fn write_desktop_json(home: &PathBuf, theme_mode: &str) {
    let dir = home.join(".config").join("sankasi");
    fs::create_dir_all(&dir).expect("create .config/sankasi");
    let content = format!(
        r#"{{"theme_mode":"{}","keyboard_layout":"us","font_size":13}}"#,
        theme_mode
    );
    fs::write(dir.join("desktop.json"), content).expect("write desktop.json");
}

/// Load the active theme with HOME set to the given directory.
/// Ensures no platform theme cache interferes by checking the path doesn't exist.
fn load_theme_with_home(home: &PathBuf) -> sankasi_compositor::theme::Theme {
    // Verify the platform cache path doesn't exist (it's hardcoded to /run/sankasi/theme.json).
    assert!(
        !std::path::Path::new("/run/sankasi/theme.json").exists(),
        "platform theme cache must not exist for this test"
    );

    let original = env::var("HOME").ok();
    env::set_var("HOME", home);
    let theme = sankasi_compositor::theme::load_active_theme();
    match original {
        Some(v) => env::set_var("HOME", v),
        None => env::remove_var("HOME"),
    }
    theme
}

#[test]
fn desktop_json_theme_mode_dark_sets_dark_variant() {
    let _lock = HOME_LOCK.lock().unwrap();
    let dir = env::temp_dir().join(format!("bl395-dark-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    write_desktop_json(&dir, "dark");
    let theme = load_theme_with_home(&dir);
    assert_eq!(
        theme.variant, "dark",
        "theme_mode=dark must produce dark variant"
    );
    // Dark variant should have a dark surface colour.
    let surface = theme.colours.surface.to_uppercase();
    assert!(
        surface.starts_with("#1") || surface.starts_with("#2") || surface.starts_with("#0"),
        "dark variant surface should be dark, got {}",
        surface
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn desktop_json_theme_mode_light_sets_light_variant() {
    let _lock = HOME_LOCK.lock().unwrap();
    let dir = env::temp_dir().join(format!("bl395-light-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    write_desktop_json(&dir, "light");
    let theme = load_theme_with_home(&dir);
    assert_eq!(
        theme.variant, "light",
        "theme_mode=light must produce light variant, got {} (from_platform={})",
        theme.variant, theme.from_platform
    );
    // Light variant should have a light surface colour.
    let surface = theme.colours.surface.to_uppercase();
    assert!(
        surface.starts_with("#F") || surface.starts_with("#E") || surface.starts_with("#D"),
        "light variant surface should be light, got {}",
        surface
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn desktop_json_theme_mode_switch_changes_variant_and_colours() {
    let _lock = HOME_LOCK.lock().unwrap();
    let dir = env::temp_dir().join(format!("bl395-switch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // Start with dark mode.
    write_desktop_json(&dir, "dark");
    let dark_theme = load_theme_with_home(&dir);
    assert_eq!(dark_theme.variant, "dark", "initial dark theme");
    let dark_surface = dark_theme.colours.surface.to_uppercase();

    // Switch to light mode.
    write_desktop_json(&dir, "light");
    let light_theme = load_theme_with_home(&dir);
    assert_eq!(
        light_theme.variant, "light",
        "switched to light theme (from_platform={})",
        light_theme.from_platform
    );
    let light_surface = light_theme.colours.surface.to_uppercase();

    // Variant and surface colours must differ between dark and light.
    assert_ne!(
        dark_theme.variant, light_theme.variant,
        "variant must change between dark and light"
    );
    assert_ne!(
        dark_surface, light_surface,
        "surface colour must change between dark and light (dark={}, light={})",
        dark_surface, light_surface
    );
    // Dark surface should be darker than light surface (compare first hex digit).
    assert!(
        dark_surface < light_surface,
        "dark surface ({}) should sort before light surface ({})",
        dark_surface,
        light_surface
    );

    let _ = fs::remove_dir_all(&dir);
}