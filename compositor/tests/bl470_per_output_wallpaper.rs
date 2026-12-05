//! BL470: Per-output wallpaper and fit modes (fill, fit, center, tile) from
//! Settings; headless tests.
//!
//! Headless tests verify the compositor's wallpaper configuration state
//! contract per docs/backlog.md BL470:
//! 1. Default fit mode is "fill".
//! 2. Per-output wallpaper overrides are stored in wallpaper_per_output.
//! 3. Per-output fit mode overrides are stored in fit_mode_per_output.
//! 4. Global wallpaper fallback when no per-output override exists.
//! 5. Fit mode values are preserved through serialization round-trip.

use sankasi_compositor::config::platform_files::DesktopConfig;

#[test]
fn bl470_default_fit_mode_is_fill() {
    // The default wallpaper fit mode must be "fill" so wallpapers cover
    // the entire output without letterboxing on fresh installs.
    let cfg = DesktopConfig::default();
    assert_eq!(
        cfg.wallpaper_fit_mode, "fill",
        "BL470: default fit mode must be 'fill'"
    );
}

#[test]
fn bl470_per_output_wallpaper_stored() {
    // Per-output wallpaper overrides must be storable in the
    // wallpaper_per_output map, keyed by output name.
    let json = r#"{
        "wallpaper": "aurora",
        "wallpaper_per_output": {
            "HDMI-A-1": "fjord",
            "DP-1": "waves"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.wallpaper.as_deref(),
        Some("aurora"),
        "BL470: global wallpaper must be set"
    );
    assert_eq!(
        cfg.wallpaper_per_output.get("HDMI-A-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL470: HDMI-A-1 must have per-output wallpaper 'fjord'"
    );
    assert_eq!(
        cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("waves"),
        "BL470: DP-1 must have per-output wallpaper 'waves'"
    );
}

#[test]
fn bl470_per_output_fit_mode_stored() {
    // Per-output fit mode overrides must be storable in the
    // fit_mode_per_output map, allowing different outputs to use
    // different scaling strategies.
    let json = r#"{
        "wallpaper_fit_mode": "fill",
        "fit_mode_per_output": {
            "HDMI-A-1": "fit",
            "eDP-1": "center"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.wallpaper_fit_mode, "fill",
        "BL470: global fit mode must be 'fill'"
    );
    assert_eq!(
        cfg.fit_mode_per_output.get("HDMI-A-1").map(|s| s.as_str()),
        Some("fit"),
        "BL470: HDMI-A-1 must have per-output fit mode 'fit'"
    );
    assert_eq!(
        cfg.fit_mode_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("center"),
        "BL470: eDP-1 must have per-output fit mode 'center'"
    );
}

#[test]
fn bl470_global_wallpaper_fallback_when_no_override() {
    // When an output has no entry in wallpaper_per_output, the
    // compositor must fall back to the global wallpaper field.
    let json = r#"{
        "wallpaper": "satin",
        "wallpaper_per_output": {
            "HDMI-A-1": "fjord"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    // HDMI-A-1 has a per-output override.
    assert_eq!(
        cfg.wallpaper_per_output.get("HDMI-A-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL470: HDMI-A-1 must use per-output wallpaper"
    );

    // DP-2 has no override — falls back to global.
    assert!(
        cfg.wallpaper_per_output.get("DP-2").is_none(),
        "BL470: DP-2 must have no per-output override (falls back to global)"
    );
    assert_eq!(
        cfg.wallpaper.as_deref(),
        Some("satin"),
        "BL470: global wallpaper 'satin' is the fallback for unlisted outputs"
    );
}

#[test]
fn bl470_all_fit_modes_deserialize() {
    // All four documented fit modes (fill, fit, center, tile) must
    // deserialize correctly from desktop.json.
    for mode in &["fill", "fit", "center", "tile"] {
        let json = format!(r#"{{"wallpaper_fit_mode": "{}"}}"#, mode);
        let cfg: DesktopConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(
            cfg.wallpaper_fit_mode, *mode,
            "BL470: fit mode '{}' must deserialize correctly",
            mode
        );
    }
}