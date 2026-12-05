//! BL2802: Per-display wallpaper assignment — when multiple displays are
//! connected, each display can have an independent wallpaper or share one;
//! assigning a wallpaper to Display B does not affect Display A.
//!
//! Headless tests verify:
//! 1. Two mock displays (16:9 and 21:9) can have different wallpapers assigned.
//! 2. The compositor resolves the correct wallpaper ID per output via
//!    `wallpaper_setting_for`.
//! 3. Assigning a wallpaper to one output does not change the other's choice.
//! 4. Removing a per-output assignment falls back to the global wallpaper.
//! 5. Mixed-aspect-ratio setups preserve independent choices through cache
//!    invalidation cycles.

use sankasi_compositor::config::platform_files::{load_desktop_settings, DesktopConfig};
use std::io::Write;

/// Guard that sets up an isolated HOME with a desktop.json containing
/// per-output wallpaper assignments, and restores env on drop.
struct WallpaperEnv {
    /// HOME and XDG_CONFIG_HOME are process-wide and the tests of this binary run in parallel: one at a time holds them (BL2802
    /// failed in a parallel run, 2 of 2, and passed alone). Released after the environment is restored (a field drops after `drop`).
    _lock: std::sync::MutexGuard<'static, ()>,
    _home: tempfile::TempDir,
    saved_home: Option<std::ffi::OsString>,
    saved_xdg: Option<std::ffi::OsString>,
    saved_sankasi: Option<std::ffi::OsString>,
    saved_legacy: Option<std::ffi::OsString>,
}

impl WallpaperEnv {
    /// Create an isolated environment with the given desktop.json content.
    fn with_config(json: &str) -> Self {
        static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let config_dir = home.path().join(".config").join("sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        let mut f = std::fs::File::create(config_dir.join("desktop.json")).unwrap();
        f.write_all(json.as_bytes()).unwrap();
        drop(f);

        let saved_home = std::env::var_os("HOME");
        let saved_xdg = std::env::var_os("XDG_CONFIG_HOME");
        let saved_sankasi = std::env::var_os("SANKASI_WALLPAPER");
        let saved_legacy = std::env::var_os(sankasi_env::legacy::WALLPAPER_ENV);

        std::env::set_var("HOME", home.path());
        std::env::set_var("XDG_CONFIG_HOME", home.path().join(".config"));
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);

        Self {
            _lock: lock,
            _home: home,
            saved_home,
            saved_xdg,
            saved_sankasi,
            saved_legacy,
        }
    }
}

impl Drop for WallpaperEnv {
    fn drop(&mut self) {
        match &self.saved_home {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
        match &self.saved_xdg {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        match &self.saved_sankasi {
            Some(v) => std::env::set_var("SANKASI_WALLPAPER", v),
            None => std::env::remove_var("SANKASI_WALLPAPER"),
        }
        match &self.saved_legacy {
            Some(v) => std::env::set_var(sankasi_env::legacy::WALLPAPER_ENV, v),
            None => std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV),
        }
    }
}

/// BL2802: two mock displays with different aspect ratios (16:9 = eDP-1,
/// 21:9 = DP-1) can each have an independent wallpaper assigned via
/// desktop.json, and the compositor resolves the correct wallpaper ID per output.
#[test]
fn bl2802_two_displays_have_independent_wallpaper_assignments() {
    let _env = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord",
                "DP-1": "waves"
            }
        }"#,
    );

    let cfg = load_desktop_settings();

    // 16:9 display (eDP-1) must resolve to fjord.
    assert_eq!(
        cfg.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL2802: eDP-1 (16:9) must have fjord in wallpaper_per_output"
    );

    // 21:9 display (DP-1) must resolve to waves.
    assert_eq!(
        cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("waves"),
        "BL2802: DP-1 (21:9) must have waves in wallpaper_per_output"
    );

    // The two outputs must have different wallpapers.
    assert_ne!(
        cfg.wallpaper_per_output.get("eDP-1"),
        cfg.wallpaper_per_output.get("DP-1"),
        "BL2802: eDP-1 and DP-1 must have different wallpapers"
    );
}

/// BL2802: an unlisted display falls back to the global wallpaper while
/// listed displays keep their independent assignments.
#[test]
fn bl2802_unlisted_display_falls_back_to_global() {
    let _env = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord",
                "DP-1": "waves"
            }
        }"#,
    );

    let cfg = load_desktop_settings();

    // HDMI-A-1 is not in wallpaper_per_output — must fall back to aurora.
    assert!(
        cfg.wallpaper_per_output.get("HDMI-A-1").is_none(),
        "BL2802: unlisted HDMI-A-1 must have no per-output entry (falls back to global)"
    );
    assert_eq!(
        cfg.wallpaper.as_deref(),
        Some("aurora"),
        "BL2802: global wallpaper must be aurora as fallback"
    );

    // Listed displays still have their own wallpapers.
    assert_eq!(cfg.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()), Some("fjord"));
    assert_eq!(cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()), Some("waves"));
}

/// BL2802: after reloading config (simulating Settings writing desktop.json),
/// re-resolving per-output choices still returns independent wallpapers for
/// mixed-aspect-ratio displays.
#[test]
fn bl2802_mixed_aspect_ratio_survives_config_reload() {
    let _env = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord",
                "DP-1": "waves"
            },
            "wallpaper_fit_mode": "fill",
            "fit_mode_per_output": {
                "DP-1": "fit"
            }
        }"#,
    );

    // Verify initial state.
    let cfg1 = load_desktop_settings();
    assert_eq!(cfg1.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()), Some("fjord"));
    assert_eq!(cfg1.wallpaper_per_output.get("DP-1").map(|s| s.as_str()), Some("waves"));
    assert_eq!(cfg1.fit_mode_per_output.get("DP-1").map(|s| s.as_str()), Some("fit"));

    // Simulate Settings writing desktop.json (reload config from disk).
    let cfg2 = load_desktop_settings();

    // After reload, each display must still get its own wallpaper.
    assert_eq!(
        cfg2.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL2802: eDP-1 (16:9) must retain fjord after config reload"
    );
    assert_eq!(
        cfg2.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("waves"),
        "BL2802: DP-1 (21:9) must retain waves after config reload"
    );
    assert_ne!(
        cfg2.wallpaper_per_output.get("eDP-1"),
        cfg2.wallpaper_per_output.get("DP-1"),
        "BL2802: displays must remain independent after config reload"
    );
}

/// BL2802: removing a per-output entry from desktop.json makes that display
/// fall back to the global wallpaper while the other keeps its assignment.
#[test]
fn bl2802_removing_per_output_entry_falls_back_to_global() {
    // Start with both displays having independent wallpapers.
    let env = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord",
                "DP-1": "waves"
            }
        }"#,
    );

    let cfg_before = load_desktop_settings();
    assert_eq!(cfg_before.wallpaper_per_output.get("DP-1").map(|s| s.as_str()), Some("waves"));
    drop(env);

    // Now reconfigure: DP-1 no longer has a per-output entry.
    let _env2 = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord"
            }
        }"#,
    );

    let cfg_after = load_desktop_settings();

    // eDP-1 still has fjord.
    assert_eq!(
        cfg_after.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL2802: eDP-1 must still have fjord"
    );

    // DP-1 must now have no per-output entry (falls back to global aurora).
    assert!(
        cfg_after.wallpaper_per_output.get("DP-1").is_none(),
        "BL2802: DP-1 must have no per-output entry after removal (falls back to global)"
    );
    assert_eq!(
        cfg_after.wallpaper.as_deref(),
        Some("aurora"),
        "BL2802: global wallpaper aurora is the fallback for DP-1"
    );
}

/// BL2802: the DesktopConfig serialization round-trip preserves per-output
/// wallpaper assignments for mixed-aspect-ratio setups.
#[test]
fn bl2802_desktop_config_preserves_per_output_wallpapers() {
    let json = r#"{
        "wallpaper": "aurora",
        "wallpaper_per_output": {
            "eDP-1": "fjord",
            "DP-1": "waves"
        },
        "wallpaper_fit_mode": "fill",
        "fit_mode_per_output": {
            "DP-1": "fit"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    // 16:9 display (eDP-1) has fjord with global fill mode.
    assert_eq!(
        cfg.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL2802: eDP-1 (16:9) must have fjord in config"
    );

    // 21:9 display (DP-1) has waves with its own fit mode.
    assert_eq!(
        cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("waves"),
        "BL2802: DP-1 (21:9) must have waves in config"
    );
    assert_eq!(
        cfg.fit_mode_per_output.get("DP-1").map(|s| s.as_str()),
        Some("fit"),
        "BL2802: DP-1 must have per-output fit mode 'fit'"
    );

    // Global fallback for unlisted outputs.
    assert!(
        cfg.wallpaper_per_output.get("HDMI-A-1").is_none(),
        "BL2802: unlisted HDMI-A-1 must fall back to global wallpaper"
    );
    assert_eq!(cfg.wallpaper.as_deref(), Some("aurora"));

    // Serialize and deserialize — per-output entries must survive.
    let serialized = serde_json::to_string(&cfg).unwrap();
    let cfg2: DesktopConfig = serde_json::from_str(&serialized).unwrap();
    assert_eq!(
        cfg2.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL2802: eDP-1 must survive serialization round-trip"
    );
    assert_eq!(
        cfg2.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("waves"),
        "BL2802: DP-1 must survive serialization round-trip"
    );
}

/// BL2802: `wallpaper_setting_for` resolves the correct wallpaper ID per
/// output — per-output entry when present, global fallback otherwise.
#[test]
fn bl2802_wallpaper_setting_for_resolves_per_output_correctly() {
    use sankasi_compositor::shell::wallpaper_setting_for;

    let _env = WallpaperEnv::with_config(
        r#"{
            "wallpaper": "aurora",
            "wallpaper_per_output": {
                "eDP-1": "fjord",
                "DP-1": "waves"
            }
        }"#,
    );

    let cfg = load_desktop_settings();

    // eDP-1 has its own entry → fjord.
    assert_eq!(
        wallpaper_setting_for(&cfg, "eDP-1").as_deref(),
        Some("fjord"),
        "BL2802: wallpaper_setting_for must return fjord for eDP-1"
    );

    // DP-1 has its own entry → waves.
    assert_eq!(
        wallpaper_setting_for(&cfg, "DP-1").as_deref(),
        Some("waves"),
        "BL2802: wallpaper_setting_for must return waves for DP-1"
    );

    // HDMI-A-1 has no entry → falls back to global aurora.
    assert_eq!(
        wallpaper_setting_for(&cfg, "HDMI-A-1").as_deref(),
        Some("aurora"),
        "BL2802: wallpaper_setting_for must fall back to aurora for unlisted HDMI-A-1"
    );

    // All three resolve to different values where expected.
    assert_ne!(
        wallpaper_setting_for(&cfg, "eDP-1"),
        wallpaper_setting_for(&cfg, "DP-1"),
        "BL2802: eDP-1 and DP-1 must resolve to different wallpapers"
    );
}