/// BL1774: Per-output wallpaper fitting — each output gets its own fit
/// computed from its own mode and scale, with a different wallpaper allowed
/// per output. Headless tests verify:
/// 1. Per-output fit mode overrides take precedence over global default.
/// 2. Per-output wallpaper settings apply to only that output.
/// 3. Unplug/replug semantics: removing an output's per-output entry falls
///    back to the global wallpaper.
/// 4. All four fit modes (fill, fit, center, tile) resolve correctly per output.
/// 5. Mixed per-output configurations: different outputs with different
///    wallpapers AND different fit modes simultaneously.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::decode::{resolve_wallpaper_fit, WallpaperFitMode};

#[test]
fn bl1774_per_output_fit_mode_overrides_global() {
    // Each output must get its own fit mode from fit_mode_per_output,
    // falling back to the global wallpaper_fit_mode when absent.
    let json = r#"{
        "wallpaper_fit_mode": "fill",
        "fit_mode_per_output": {
            "DP-1": "fit",
            "eDP-1": "tile"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        resolve_wallpaper_fit(&cfg, "DP-1"),
        WallpaperFitMode::Fit,
        "BL1774: DP-1 must use per-output 'fit' override"
    );
    assert_eq!(
        resolve_wallpaper_fit(&cfg, "eDP-1"),
        WallpaperFitMode::Tile,
        "BL1774: eDP-1 must use per-output 'tile' override"
    );
    assert_eq!(
        resolve_wallpaper_fit(&cfg, "HDMI-A-1"),
        WallpaperFitMode::Fill,
        "BL1774: unlisted output must fall back to global 'fill'"
    );
}

#[test]
fn bl1774_per_output_wallpaper_applies_to_only_that_output() {
    // Different outputs can have different wallpapers; an output not in
    // wallpaper_per_output uses the global wallpaper.
    let json = r#"{
        "wallpaper": "aurora",
        "wallpaper_per_output": {
            "DP-1": "fjord",
            "HDMI-A-1": "waves"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(
        cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("fjord"),
        "BL1774: DP-1 must have its own wallpaper"
    );
    assert_eq!(
        cfg.wallpaper_per_output.get("HDMI-A-1").map(|s| s.as_str()),
        Some("waves"),
        "BL1774: HDMI-A-1 must have its own wallpaper"
    );
    assert!(
        cfg.wallpaper_per_output.get("eDP-1").is_none(),
        "BL1774: eDP-1 must have no per-output wallpaper (falls back to global)"
    );
    assert_eq!(
        cfg.wallpaper.as_deref(),
        Some("aurora"),
        "BL1774: global wallpaper is the fallback"
    );
}

#[test]
fn bl1774_unplug_replug_restores_global_fallback() {
    // Simulating unplug: removing an output's per-output entry means it
    // falls back to the global wallpaper on replug.
    let json_with = r#"{
        "wallpaper": "default-bg",
        "wallpaper_per_output": {
            "DP-1": "custom-bg"
        }
    }"#;
    let cfg_with: DesktopConfig = serde_json::from_str(json_with).unwrap();
    assert_eq!(
        cfg_with.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("custom-bg"),
        "BL1774: before unplug, DP-1 has custom wallpaper"
    );

    // After "unplug" — config no longer lists DP-1.
    let json_without = r#"{
        "wallpaper": "default-bg",
        "wallpaper_per_output": {}
    }"#;
    let cfg_without: DesktopConfig = serde_json::from_str(json_without).unwrap();
    assert!(
        cfg_without.wallpaper_per_output.get("DP-1").is_none(),
        "BL1774: after unplug, DP-1 must have no per-output entry"
    );
    assert_eq!(
        cfg_without.wallpaper.as_deref(),
        Some("default-bg"),
        "BL1774: after replug, DP-1 falls back to global wallpaper"
    );
}

#[test]
fn bl1774_all_four_fit_modes_resolve_per_output() {
    // Each of the four documented fit modes must resolve correctly when
    // set as a per-output override, proving the per-output path handles
    // all modes independently.
    let json = r#"{
        "wallpaper_fit_mode": "fill",
        "fit_mode_per_output": {
            "DP-1": "fill",
            "DP-2": "fit",
            "HDMI-A-1": "center",
            "eDP-1": "tile"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(resolve_wallpaper_fit(&cfg, "DP-1"), WallpaperFitMode::Fill);
    assert_eq!(resolve_wallpaper_fit(&cfg, "DP-2"), WallpaperFitMode::Fit);
    assert_eq!(resolve_wallpaper_fit(&cfg, "HDMI-A-1"), WallpaperFitMode::Center);
    assert_eq!(resolve_wallpaper_fit(&cfg, "eDP-1"), WallpaperFitMode::Tile);
}

#[test]
fn bl1774_mixed_per_output_wallpaper_and_fit_mode() {
    // A realistic multi-monitor setup: each output has both its own
    // wallpaper AND its own fit mode, proving they are independent
    // per-output settings that survive serialization.
    let json = r#"{
        "wallpaper": "default-satin",
        "wallpaper_fit_mode": "fill",
        "wallpaper_per_output": {
            "DP-1": "fjord-4k",
            "eDP-1": "laptop-gradient"
        },
        "fit_mode_per_output": {
            "DP-1": "fill",
            "eDP-1": "fit"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    // DP-1: 4K external monitor with fill mode
    assert_eq!(
        cfg.wallpaper_per_output.get("DP-1").map(|s| s.as_str()),
        Some("fjord-4k"),
        "BL1774: DP-1 wallpaper"
    );
    assert_eq!(
        resolve_wallpaper_fit(&cfg, "DP-1"),
        WallpaperFitMode::Fill,
        "BL1774: DP-1 fit mode"
    );

    // eDP-1: laptop panel with fit mode (letterbox)
    assert_eq!(
        cfg.wallpaper_per_output.get("eDP-1").map(|s| s.as_str()),
        Some("laptop-gradient"),
        "BL1774: eDP-1 wallpaper"
    );
    assert_eq!(
        resolve_wallpaper_fit(&cfg, "eDP-1"),
        WallpaperFitMode::Fit,
        "BL1774: eDP-1 fit mode"
    );

    // HDMI-A-1: no per-output settings, falls back to global
    assert!(cfg.wallpaper_per_output.get("HDMI-A-1").is_none());
    assert_eq!(
        resolve_wallpaper_fit(&cfg, "HDMI-A-1"),
        WallpaperFitMode::Fill,
        "BL1774: unlisted output uses global fit mode"
    );
    assert_eq!(
        cfg.wallpaper.as_deref(),
        Some("default-satin"),
        "BL1774: global wallpaper fallback"
    );
}

#[test]
fn bl1774_per_output_fit_mode_case_insensitive() {
    // Fit mode strings from desktop.json are case-insensitive per
    // WallpaperFitMode::from_str. Per-output overrides must honour this.
    let json = r#"{
        "wallpaper_fit_mode": "FILL",
        "fit_mode_per_output": {
            "DP-1": "Fit",
            "eDP-1": "CENTER"
        }
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    assert_eq!(resolve_wallpaper_fit(&cfg, "DP-1"), WallpaperFitMode::Fit);
    assert_eq!(resolve_wallpaper_fit(&cfg, "eDP-1"), WallpaperFitMode::Center);
    assert_eq!(resolve_wallpaper_fit(&cfg, "HDMI-A-1"), WallpaperFitMode::Fill);
}

#[test]
fn bl1774_empty_per_output_maps_use_global_defaults() {
    // When both per-output maps are empty, every output falls back to
    // the global wallpaper and fit mode — no crash, no None.
    let json = r#"{
        "wallpaper": "aurora",
        "wallpaper_fit_mode": "tile",
        "wallpaper_per_output": {},
        "fit_mode_per_output": {}
    }"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();

    for output in &["DP-1", "eDP-1", "HDMI-A-1", "Virtual-1"] {
        assert!(
            cfg.wallpaper_per_output.get(*output).is_none(),
            "BL1774: {} must have no per-output wallpaper",
            output
        );
        assert_eq!(
            resolve_wallpaper_fit(&cfg, output),
            WallpaperFitMode::Tile,
            "BL1774: {} must use global fit mode 'tile'",
            output
        );
    }
}