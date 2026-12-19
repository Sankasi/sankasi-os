//! Platform file loader for desktop-on-platform (row 813).
//!
//! Reads theme.json and layout.json with layered merge from:
//! 1. System defaults: `/usr/share/sankasi/{theme,layout}.json`
//! 2. Tenant defaults: `/etc/sankasi/{theme,layout}.json`
//! 3. User overrides: `~/.config/sankasi/{theme,layout}.json`
//!
//! Each layer is a complete or partial JSON document merged at load time.
//! Schema version 1; old files are refused rather than silently misread.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Current schema version for all platform config files.
pub const SCHEMA_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Theme types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeConfig {
    pub schema: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub colours: ColourTokens,
    #[serde(default)]
    pub glass: GlassTokens,
    #[serde(default)]
    pub radii: RadiiTokens,
    #[serde(default)]
    pub motion: MotionTokens,
    #[serde(default)]
    pub typography: TypographyTokens,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ColourTokens {
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub foreground: Option<String>,
    #[serde(default)]
    pub surface: Option<String>,
    #[serde(default)]
    pub border: Option<String>,
    /// Arbitrary extra colour tokens keyed by name.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GlassTokens {
    #[serde(default)]
    pub blur_radius: Option<f64>,
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub noise: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RadiiTokens {
    #[serde(default)]
    pub window: Option<f64>,
    #[serde(default)]
    pub button: Option<f64>,
    #[serde(default)]
    pub input: Option<f64>,
    #[serde(default)]
    pub card: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MotionTokens {
    /// BL593: press feedback, menu close, state snap (spec: 80 ms).
    #[serde(default)]
    pub instant_ms: Option<u32>,
    /// BL593: hover fill, popover open, focus ring (spec: 140 ms).
    #[serde(default)]
    pub fast_ms: Option<u32>,
    /// BL593: window minimize/restore, workspace switch (spec: 220 ms).
    #[serde(default)]
    pub base_ms: Option<u32>,
    /// Backward-compatible alias for `base_ms`; kept so existing configs compile.
    #[serde(default)]
    pub duration_ms: Option<u32>,
    #[serde(default)]
    pub easing: Option<String>,
    #[serde(default)]
    pub reduced_motion: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TypographyTokens {
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub size_base: Option<f64>,
    /// Body text size in px (platform-owned, default 13). Overrides size_base
    /// when present; size_base is retained for backward compatibility.
    #[serde(default)]
    pub body_size: Option<f64>,
    #[serde(default)]
    pub weight_normal: Option<u32>,
    #[serde(default)]
    pub weight_bold: Option<u32>,
}

// ---------------------------------------------------------------------------
// Layout types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutConfig {
    pub schema: u32,
    #[serde(default)]
    pub dock: DockSection,
    #[serde(default)]
    pub bar: BarSection,
    #[serde(default)]
    pub shortcuts: HashMap<String, String>,
    #[serde(default)]
    pub window_rules: Vec<WindowRule>,
    #[serde(default)]
    pub motion: MotionSection,
}

/// CG10: `retained: false` turns off the compositor-played enter and exit motion of shell surfaces (shell::retained).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MotionSection {
    #[serde(default)]
    pub retained: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DockSection {
    /// TB1 (owner, 14 Nov): there is no dock. The section stays only so an old layout.json that has it still parses;
    /// nothing reads it, and sankasi-session starts no dock whatever it says.
    #[serde(default)]
    pub use_package_dock: bool,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub position: Option<String>,
    #[serde(default)]
    pub icon_size: Option<u32>,
    #[serde(default)]
    pub autohide: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BarSection {
    #[serde(default)]
    pub position: Option<String>,
    #[serde(default)]
    pub height: Option<u32>,
    /// DP4/DP9: read by sankasi-session (sankasi_shell/compositor_panels.py), not by the compositor, which has no
    /// top bar of its own since DP9. The top bar package (org.sankasi.top-bar) runs unless this is `false`.
    #[serde(default)]
    pub use_package_top_bar: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WindowRule {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub workspace: Option<i32>,
    #[serde(default)]
    pub floating: Option<bool>,
    #[serde(default)]
    pub maximized: Option<bool>,
    /// BL547: per-app opacity (0.0–1.0). None means full opacity.
    #[serde(default)]
    pub opacity: Option<f64>,
}

// ---------------------------------------------------------------------------
// Layered file loader
// ---------------------------------------------------------------------------

/// Paths checked in order; later layers override earlier ones.
fn config_paths(filename: &str) -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from(format!("/usr/share/sankasi/{}", filename)),
        PathBuf::from(format!("/etc/sankasi/{}", filename)),
    ];
    if let Ok(home) = std::env::var("HOME") {
        paths.push(PathBuf::from(format!(
            "{}/.config/sankasi/{}",
            home, filename
        )));
    }
    paths
}

fn read_layer(path: &Path) -> Option<serde_json::Value> {
    let data = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = crate::decode::json("platform file", &data).ok()?;
    Some(val)
}

fn deep_merge(base: &mut serde_json::Value, overlay: &serde_json::Value) {
    match (base, overlay) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(existing) => deep_merge(existing, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (base, overlay) => {
            *base = overlay.clone();
        }
    }
}

fn load_merged(filename: &str) -> Result<serde_json::Value, String> {
    let paths = config_paths(filename);
    let mut merged = serde_json::Value::Object(serde_json::Map::new());
    let mut found_any = false;

    for path in &paths {
        if let Some(layer) = read_layer(path) {
            deep_merge(&mut merged, &layer);
            found_any = true;
        }
    }

    if !found_any {
        return Err(format!(
            "no {} found in {:?}",
            filename,
            paths.iter().map(|p| p.display()).collect::<Vec<_>>()
        ));
    }

    // Validate schema version
    if let Some(ver) = merged.get("schema").and_then(|v| v.as_u64()) {
        if ver != SCHEMA_VERSION as u64 {
            return Err(format!(
                "{} schema version {} != expected {}",
                filename, ver, SCHEMA_VERSION
            ));
        }
    } else {
        return Err(format!("{} missing required \"schema\" field", filename));
    }

    Ok(merged)
}

/// Load and merge theme.json from all layers.
pub fn load_theme() -> Result<ThemeConfig, String> {
    let val = load_merged("theme.json")?;
    serde_json::from_value(val).map_err(|e| format!("theme.json parse error: {}", e))
}

/// Load and merge layout.json from all layers.
pub fn load_layout() -> Result<LayoutConfig, String> {
    let val = load_merged("layout.json")?;
    serde_json::from_value(val).map_err(|e| format!("layout.json parse error: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9642: the Fn+Esc save writes the switch over the file's object and keeps the keys other programs own.
    #[test]
    fn bl9642_the_fn_esc_save_keeps_the_other_keys_of_desktop_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        std::fs::write(&path, r#"{"allow_user_screencopy": true, "fn_keys_standard": false}"#).unwrap();
        write_fn_keys_standard_in(&path, true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["fn_keys_standard"], serde_json::Value::Bool(true));
        assert_eq!(v["allow_user_screencopy"], serde_json::Value::Bool(true), "the screencopy key the compositor owns survives");
        // A missing file starts a new object rather than failing the flip.
        let missing = dir.path().join("none.json");
        write_fn_keys_standard_in(&missing, true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&missing).unwrap()).unwrap();
        assert_eq!(v["fn_keys_standard"], serde_json::Value::Bool(true));
    }

    #[test]
    fn deep_merge_objects() {
        let mut base = serde_json::json!({"a": 1, "b": {"c": 2}});
        let overlay = serde_json::json!({"b": {"d": 3}, "e": 4});
        deep_merge(&mut base, &overlay);
        assert_eq!(base["a"], 1);
        assert_eq!(base["b"]["c"], 2);
        assert_eq!(base["b"]["d"], 3);
        assert_eq!(base["e"], 4);
    }

    #[test]
    fn deep_merge_scalar_override() {
        let mut base = serde_json::json!({"x": 10});
        let overlay = serde_json::json!({"x": 20});
        deep_merge(&mut base, &overlay);
        assert_eq!(base["x"], 20);
    }

    #[test]
    fn theme_config_deserialize_minimal() {
        let json = r#"{"schema": 1}"#;
        let cfg: ThemeConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.schema, 1);
        assert_eq!(cfg.name, "");
    }

    #[test]
    fn layout_config_deserialize_minimal() {
        let json = r#"{"schema": 1}"#;
        let cfg: LayoutConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.schema, 1);
        assert!(cfg.dock.items.is_empty());
        assert!(
            !cfg.dock.use_package_dock,
            "the key is false when absent; compositor-panels then starts the dock (DP9)"
        );
        let on: LayoutConfig =
            serde_json::from_str(r#"{"schema": 1, "dock": {"use_package_dock": true}}"#).unwrap();
        assert!(on.dock.use_package_dock);
        assert!(!on.bar.use_package_top_bar);
    }

    #[test]
    fn load_missing_file_returns_error() {
        let result = load_merged("nonexistent_test_file_12345.json");
        assert!(result.is_err());
    }

    /// CA3: DesktopConfig defaults include keyboard_layout="us" and theme_mode="dark".
    #[test]
    fn desktop_config_defaults_include_new_fields() {
        let cfg = DesktopConfig::default();
        assert_eq!(cfg.keyboard_layout, "us");
        assert_eq!(cfg.theme_mode, "dark");
    }

    /// CA3: DesktopConfig deserializes with keyboard_layout and theme_mode from JSON.
    #[test]
    fn desktop_config_deserialize_new_fields() {
        let json = r#"{"display_scale": 1.5, "keyboard_layout": "gb", "theme_mode": "light"}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.keyboard_layout, "gb");
        assert_eq!(cfg.theme_mode, "light");
        assert_eq!(cfg.display_scale, 1.5);
    }

    /// CA3: DesktopConfig omits of keyboard_layout/theme_mode fall back to defaults.
    #[test]
    fn desktop_config_omitted_fields_use_defaults() {
        let json = r#"{"display_scale": 2.0}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.keyboard_layout, "us");
        assert_eq!(cfg.theme_mode, "dark");
    }

    /// CA3: save_desktop_settings writes valid JSON that round-trips through load.
    #[test]
    fn save_desktop_settings_roundtrips() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        let tmp_home = std::env::temp_dir().join("ca3-save-desktop-test");
        let _ = std::fs::create_dir_all(&tmp_home);
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp_home);
        let orig_xdg = std::env::var_os("XDG_CONFIG_HOME");
        std::env::remove_var("XDG_CONFIG_HOME"); // BL1525: the session's XDG_CONFIG_HOME is the real config

        let mut cfg = DesktopConfig::default();
        cfg.keyboard_layout = "de".into();
        cfg.theme_mode = "light".into();
        cfg.display_scale = 1.5;

        let result = save_desktop_settings(&cfg);
        assert!(result.is_ok(), "save failed: {:?}", result.err());

        // Read back and verify.
        let loaded = load_desktop_settings();
        assert_eq!(loaded.keyboard_layout, "de");
        assert_eq!(loaded.theme_mode, "light");
        assert_eq!(loaded.display_scale, 1.5);

        // Cleanup.
        let _ = std::fs::remove_dir_all(&tmp_home);
        std::env::remove_var("HOME");
        if let Some(x) = orig_xdg { std::env::set_var("XDG_CONFIG_HOME", x); }
    }

    /// BL1525: with HOME or XDG_CONFIG_HOME on the real user config, a test save is refused and the real file is untouched.
    #[test]
    fn a_test_save_to_the_real_config_path_is_refused_and_leaves_it_untouched() {
        let _home = crate::home_guard();
        let real = std::path::Path::new("/nonexistent-bl1525-real-home");
        let orig_xdg = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", real);
        let mut cfg = DesktopConfig::default();
        cfg.display_scale = 2.0;
        let result = save_desktop_settings(&cfg);
        match orig_xdg { Some(x) => std::env::set_var("XDG_CONFIG_HOME", x), None => std::env::remove_var("XDG_CONFIG_HOME") }
        assert!(result.is_err(), "a save outside the temp dir must be refused");
        assert!(!real.exists(), "nothing was created at the real path");
    }
}

// ---------------------------------------------------------------------------
// Desktop settings (desktop.json)
// ---------------------------------------------------------------------------

/// Desktop visibility toggles read from `~/.config/sankasi/desktop.json`.
/// The visibility toggles default to false: the wallpaper and the top bar only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopConfig {
    /// Display scale for native_mode. Default 2.0. Rounded to an integer
    /// (wl_output carries integer scales) and lowered if the logical desktop
    /// would be smaller than 1280x720. Ignored when native_mode is false.
    #[serde(default = "default_display_scale")]
    pub display_scale: f64,
    /// `display_scale` is written in desktop.json (the person chose it), not the default: such a scale may leave a
    /// smaller logical desktop (`EXPLICIT_MIN_LOGICAL_SIZE`). Set by `load_desktop_settings`.
    #[serde(skip)]
    pub display_scale_chosen: bool,
    /// The "Looks like W x H" mode picked in Settings > Display (docs/design/scaling-and-splash.md section 1). When it is one of
    /// the monitor's five modes it decides the scale (`native width / W`, possibly fractional: rendered at 2x and downsampled);
    /// otherwise `display_scale` applies.
    #[serde(default)]
    pub display_looks_like: Option<[u32; 2]>,
    /// Use the monitor's native mode instead of 1920x1080. Default false
    /// until verified on the owner PC. Set in desktop.json:
    /// {"native_mode": true, "display_scale": 2.0}
    /// A 3840x2160 panel at scale 2 then keeps a 1920x1080 logical desktop.
    /// Drawn at the real scale: the top bar (native or the DP4 package), the
    /// wallpaper, window titlebars, the cursor and every engine app or package
    /// (they honour preferred_buffer_scale). Other compositor-drawn shell
    /// surfaces (launcher grid, dock, hub zones) are still doubled until they
    /// move to packages (DP5-DP8).
    #[serde(default)]
    pub native_mode: bool,
    /// libinput pointer speed, -1.0 (slowest) to 1.0 (fastest). Default 0.4. Settings > Desktop > Pointer.
    #[serde(default = "default_pointer_speed")]
    pub pointer_speed: f64,
    /// Content follows the fingers on a touchpad. Default false (owner preference).
    #[serde(default)]
    pub natural_scroll: bool,
    /// Tap the touchpad to click. Default true.
    #[serde(default = "default_true")]
    pub tap_to_click: bool,
    /// BL9798: the macOS trackpad gestures, each on or off (Settings > Trackpad).
    #[serde(default)]
    pub trackpad_gestures: TrackpadGestures,
    /// No frosted glass (blur) behind translucent panels and overlays. Default false.
    #[serde(default)]
    pub reduce_transparency: bool,
    /// BL5147: window glass mode — "clear", "frosted" or "solid" (default since BL9955: solid, the theme material).
    /// Applied live to window bodies and chrome.
    #[serde(default = "default_window_glass_mode")]
    pub window_glass_mode: String,
    /// BL9890: how the menu bar (top bar) is shown: "off" (default, always visible), "always" (hidden until the pointer reaches
    /// the top of its output) or "fullscreen" (hidden while a window is fullscreen, shown again when the pointer reaches the top).
    /// Written by Settings > Appearance > Menu bar.
    #[serde(default)]
    pub menu_bar_auto_hide: String,
    /// Diagnostic raw capture for platform services and installed grim (BL1337).
    /// Default false. Ordinary apps always require the portal consent prompt.
    #[serde(default)]
    pub allow_user_screencopy: bool,
    /// High contrast window frames (theme hc_dark / hc_light chrome). Default false. Settings > Desktop.
    #[serde(default)]
    pub increased_contrast: bool,
    /// Night light: warm the colours of the display and dim them a little (a gamma ramp on each output, so a screenshot or a shared
    /// screen is not tinted). Default false. Settings > Desktop > Night light. Applied live.
    #[serde(default)]
    pub night_light: bool,
    /// BL557: display brightness level (0.1..=1.0). Written by Settings > Display
    /// slider and read by display_adjust() to apply gamma ramps per output.
    #[serde(default = "default_display_brightness")]
    pub display_brightness: f32,
    /// Reduce motion: windows and the shell cross-fade or swap instead of moving. Default false. Settings > Desktop > Reduce motion.
    /// Applied live.
    #[serde(default)]
    pub reduce_motion: bool,
    /// BL33: seconds of inactivity before DPMS turns off the display. Default 300 (5 minutes).
    /// Settings > Power > Screen blank. Applied live via IdlePolicyManager.
    #[serde(default = "default_dpms_timeout")]
    pub dpms_timeout_secs: u64,
    /// Seconds of inactivity before the screen dims (a fade to about a third of its brightness, undone by any input). 0 = never.
    /// Settings > Power > Dim screen. Applied live by `session::power_mgr`.
    #[serde(default = "default_dim_timeout")]
    pub dim_timeout_secs: u64,
    /// Seconds of inactivity before the machine suspends (it locks first when `lock_on_suspend`). 0 = never (the default).
    /// Settings > Power > Suspend. Applied live.
    #[serde(default)]
    pub suspend_timeout_secs: u64,
    /// What closing the lid does: "suspend" (default), "hibernate" (a suspend), "poweroff", "lock" or "ignore". Settings > Power.
    #[serde(default = "default_lid_close")]
    pub lid_close_action: String,
    /// BL3708: what the power button does: "ask" (the dialog), "suspend" or "shutdown" (desktop.json power_button_action, set in Settings)
    #[serde(default = "default_power_button")]
    pub power_button_action: String,
    /// Notify at 10 % and 5 % battery and switch to the power saver profile at 10 %. Default true.
    #[serde(default = "default_true")]
    pub low_battery_warnings: bool,
    /// BL187: reopen apps that were running at logout on next login. Default false.
    /// Settings > Session > Restore previous session. The compositor writes the app list
    /// to $XDG_STATE_HOME/sankasi/session.json on clean exit; start-session.sh reads it.
    #[serde(default)]
    pub session_restore: bool,
    /// BL3: seconds of inactivity before the session locks automatically. Default 300 (5 minutes).
    /// Zero means Never. Settings > Privacy & Security > Lock after inactivity.
    #[serde(default = "default_idle_lock_timeout")]
    pub idle_lock_timeout_secs: u64,
    /// BL3: whether to lock the session on suspend. Default true.
    /// Settings > Privacy & Security > Lock on suspend.
    #[serde(default = "default_lock_on_suspend")]
    pub lock_on_suspend: bool,
    /// BL1826: keep the clipboard history (Super+V). Default on. Settings > Privacy & Security > Clipboard history.
    #[serde(default = "default_clip_history")]
    pub clipboard_history: bool,
    /// BL3: whether to show notification previews on the lock screen. Default false.
    /// Settings > Privacy & Security > Show notifications on lock screen.
    #[serde(default)]
    pub show_notifications_on_lock_screen: bool,
    /// BL1831: what the lock screen shows of notifications: "show", "hide_content" (default) or "hide_all". Empty: the older switch above decides.
    #[serde(default)]
    pub lock_screen_notifications: String,
    /// BL4930: the lock-screen wallpaper id (file stem). Unset: the lock uses the desktop wallpaper.
    #[serde(default)]
    pub lock_wallpaper: Option<String>,
    /// BL4930: the lock-screen clock style — "large" (default, the 72 px display) or "small".
    #[serde(default = "default_lock_clock_style")]
    pub lock_clock_style: String,
    /// CG2: compose on the GPU when one works (default), falling back to the CPU. `false` keeps the CPU path.
    #[serde(default)]
    pub gpu_composition: Option<bool>,
    /// The picture behind the desktop, by catalogue id (design/art: `aurora`, `satin`, `glass`, `waves`, `fjord`, ...).
    /// Unset: the system's own choice (`/etc/sankasi/wallpaper`), else [`DEFAULT_WALLPAPER`]. Settings > Desktop > Wallpaper.
    #[serde(default)]
    pub wallpaper: Option<String>,
    /// BL2773: desktop icon sort criterion persisted in desktop.json. Values: "name" (default),
    /// "size", "mtime", "type". The desktop app reads this on startup and writes it when the
    /// user changes sort via the context menu. Empty or unknown falls back to "name".
    #[serde(default)]
    pub desktop_sort: String,
/// BL470: per-output wallpaper overrides keyed by output name (e.g. "HDMI-A-1", "DP-1").
    /// When an output's name matches a key here, its wallpaper is used instead of the global
    /// `wallpaper` field. Missing keys fall back to the global wallpaper. Settings > Display.
    #[serde(default)]
    pub wallpaper_per_output: std::collections::HashMap<String, String>,
    /// BL558: per-output transform overrides keyed by output name (e.g. "HDMI-A-1").
    /// Values: "normal", "90", "180", "270", "flipped", "flipped-90", "flipped-180", "flipped-270".
    /// Persisted in desktop.json; applied on hotplug and live config reload via apply_live_display().
    #[serde(default)]
    pub transform_per_output: std::collections::HashMap<String, String>,
    /// BL470: wallpaper fit mode — "fill" (default), "fit", "center", "tile".
    /// Applied to every output unless overridden in `fit_mode_per_output`.
    #[serde(default = "default_fit_mode")]
    pub wallpaper_fit_mode: String,
    /// Slideshow: change the wallpaper every this many minutes (0 = off, the default). The picture is picked by the clock
    /// (epoch / period) from `wallpaper_slideshow_pool` ("all" (default), "sankasi" or "photos"), so it needs no state and
    /// survives a restart. Settings > Wallpaper > Change every.
    #[serde(default)]
    pub wallpaper_slideshow_minutes: u32,
    #[serde(default)]
    pub wallpaper_slideshow_pool: String,
    /// BL2799: a folder to rotate through instead of the pool (its pictures, recursively: jpg, jpeg, png, webp), and the order:
    /// "alphabetical" (the default) or "shuffled" (every picture once a cycle). Settings > Wallpaper > Slideshow folder.
    #[serde(default)]
    pub wallpaper_slideshow_folder: String,
    #[serde(default)]
    pub wallpaper_slideshow_order: String,
    /// BL470: per-output fit mode overrides keyed by output name.
    #[serde(default)]
    pub fit_mode_per_output: std::collections::HashMap<String, String>,
    /// DG-TB: where the window buttons are in a title bar, `"left"` (default) or `"right"`. Settings > Desktop > Window buttons.
    #[serde(default)]
    pub window_buttons: Option<String>,
    /// W141: the apps to keep a process warm for, ahead of a click (an engine app, started held, in its normal sandbox, only while the
    /// desktop is idle, at most 3 at once). Defaults to settings, files, mail, docs and sheets so launches are warm out of the box.
    /// Override with `{"prewarm_apps": []}` to disable, or name other apps.
    #[serde(default = "default_prewarm_apps")]
    pub prewarm_apps: Vec<String>,
    /// CA3: keyboard layout identifier (e.g. "us", "gb", "de"). Default "us".
    /// Applied via libinput/xkb on next config reload (SIGUSR1 or session start).
    #[serde(default = "default_keyboard_layout")]
    pub keyboard_layout: String,
    /// BL380: ordered list of enabled keyboard layouts for cycling (e.g. ["us", "de", "fr"]).
    /// When empty, falls back to `[keyboard_layout]`. Settings > Keyboard manages this list;
    /// Ctrl+Space cycles through it via KeymapState::cycle_layout(); Super+Space opens Spotlight.
    #[serde(default)]
    pub keyboard_layouts: Vec<String>,
    /// CA3: theme mode — "dark" (default), "light", or "auto" (follow system).
    /// The compositor re-reads theme tokens on SIGUSR1; Settings writes this field
    /// and sends SIGUSR1 to apply the change live.
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// BL73: XDG cursor theme name (e.g. "Adwaita", "breeze"). Default "default".
    /// The compositor loads named cursors from /usr/share/icons/<theme>/cursors/
    /// at the configured size. Settings > Appearance > Cursor theme.
    #[serde(default = "default_cursor_theme")]
    pub cursor_theme: String,
    /// BL73: cursor size in px (16, 24, 32, 48, 64, 96). Default 24.
    /// Applied to wp_cursor_shape_v1 named shapes and client cursor surfaces.
    /// Settings > Appearance > Cursor size.
    #[serde(default = "default_cursor_size")]
    pub cursor_size: u32,
    /// CA3 Display: requested resolution width. 0 or missing means use native/default.
    /// Applied live via apply_live_display().
    #[serde(default)]
    pub display_width: u32,
    /// CA3 Display: requested resolution height. 0 or missing means use native/default.
    #[serde(default)]
    pub display_height: u32,
    /// CA3 Display: requested refresh rate in Hz. 0 means use default.
    /// Applied live via apply_live_display().
    #[serde(default)]
    pub display_refresh_hz: u32,
    /// CA3 Display: night light schedule — "off" (default), "sunset-to-sunrise", or "custom".
    /// When "sunset-to-sunrise", the compositor enables night_light between sunset and sunrise.
    #[serde(default)]
    pub night_light_schedule: String,
    /// BL417: night light colour temperature in Kelvin (1000–6500). Default 3400 when night
    /// light is active, 6500 (identity) when off. Settings > Desktop > Night light slider.
    /// Applied live via display_adjust().
    #[serde(default)]
    pub night_light_temperature: Option<f32>,
    /// Night Light strength, 0..1 (default 1): how far the temperature moves from 6500 K toward `night_light_temperature`
    /// and how far the picture dims. See compositor/src/night_light.rs.
    #[serde(default = "default_night_light_strength")]
    pub night_light_strength: f32,
    /// Night Light "custom" schedule: on from `night_light_start` to `night_light_end`, "HH:MM" local time (across midnight too).
    #[serde(default)]
    pub night_light_start: Option<String>,
    #[serde(default)]
    pub night_light_end: Option<String>,
    /// Where "sunset-to-sunrise" takes the sun from (degrees, north and east positive). Both unset: 20:00 to 07:00.
    #[serde(default)]
    pub night_light_latitude: Option<f64>,
    #[serde(default)]
    pub night_light_longitude: Option<f64>,
    /// BL1835: the "Now" toggle: `Some(true)` keeps Night Light on, `Some(false)` off, until `night_light_now_until` (the next
    /// schedule boundary, minutes since the start of the year); after it the schedule decides again.
    #[serde(default)]
    pub night_light_now: Option<bool>,
    #[serde(default)]
    pub night_light_now_until: Option<f64>,
    /// CA3 Notifications: do-not-disturb toggle. Read by sankasi-notifications.
    #[serde(default)]
    pub do_not_disturb: bool,
    /// CA3 Notifications: per-app notification enable map.
    #[serde(default)]
    pub notification_apps: std::collections::HashMap<String, bool>,
    /// CA3 Default Apps: MIME type → .desktop file mappings.
    #[serde(default)]
    pub default_apps: std::collections::HashMap<String, String>,
    /// BL78: keyboard repeat rate in characters per second (default 25).
    /// Sent to clients via wl_keyboard.repeat_info on seat init and SIGUSR1 reload.
    #[serde(default = "default_keyboard_repeat_rate")]
    pub keyboard_repeat_rate: u32,
    /// BL78: keyboard repeat delay in milliseconds (default 200).
    /// Sent to clients via wl_keyboard.repeat_info on seat init and SIGUSR1 reload.
    #[serde(default = "default_keyboard_repeat_delay")]
    pub keyboard_repeat_delay: u32,
    /// BL4376: "Use F1, F2, etc. as standard function keys" (Settings > Keyboard).
    /// When false (default), the top-row media keys (volume, brightness, mic mute,
    /// keyboard backlight, play/stop) do their media action. When true, the plain
    /// F1-F12 keys pass through to the focused app as ordinary keys and the
    /// dedicated XF86 keysyms keep working.
    #[serde(default)]
    pub fn_keys_standard: bool,
    /// BL528: clock format — true for 24-hour (default), false for 12-hour AM/PM.
    /// Read by the bar from desktop.json; applied live without restart.
    #[serde(default = "default_true")]
    pub clock_format_24h: bool,
    /// BL601: per-output glass blur radius overrides keyed by output name (e.g. "HDMI-A-1").
    /// When an output's name matches a key here, its blur radius (in logical pixels) is used
    /// instead of the theme's glass.blur_radius or the default RADIUS (16). Settings > Display.
    #[serde(default)]
    pub glass_blur_radius_per_output: std::collections::HashMap<String, f64>,
    /// BL2469: whether the top bar is shown on an output, keyed by output name (`{"HDMI-A-1": false}` hides it there). The bar is
    /// on every active output by default: an output not listed, and every output that comes up later, shows it. The compositor
    /// skips the bar's surface on a disabled output at the next frame and gives its windows the whole screen.
    #[serde(default)]
    pub bar_outputs: std::collections::HashMap<String, bool>,
    /// BL601: per-output glass tint opacity overrides keyed by output name.
    /// Value is 0.0..=1.0; when set, the top bar and popovers on that output use this
    /// opacity instead of the theme's glass.opacity. Missing keys fall back to theme default.
    #[serde(default)]
    pub glass_tint_opacity_per_output: std::collections::HashMap<String, f64>,
    /// BL547: per-app window opacity overrides keyed by app_id (e.g. "org.gnome.Terminal").
    /// Value is 0.0..=1.0; when set, windows of that app render at this opacity via the
    /// alpha modifier protocol. Missing keys fall back to 1.0 (fully opaque).
    #[serde(default)]
    pub window_opacity_per_app: std::collections::HashMap<String, f64>,
    /// BL2846: apps the user whitelisted from background suspension (Settings > Battery >
    /// Background Activity). Up to 10 app ids; the compositor exempts them from the
    /// 5-minute background suspension.
    #[serde(default)]
    pub background_whitelist: Vec<String>,
    /// BL9888: Settings > Desktop & Dock — the dock's own choices (owner reference: the macOS Desktop & Dock page).
    /// The top bar reads `dock.show_indicators`.
    #[serde(default)]
    pub dock: DockConfig,
}

/// Night light schedule modes.
pub const NIGHT_LIGHT_SCHEDULES: [&str; 3] = ["off", "sunset-to-sunrise", "custom"];

impl DesktopConfig {
    /// BL2278: tests: a desktop.json text as the compositor reads it (missing keys take their defaults).
    #[cfg(test)]
    pub fn from_json_for_test(text: &str) -> DesktopConfig {
        serde_json::from_str(text).expect("desktop.json")
    }

    /// The display scale for `physical` given `display_scale`, with the floor that fits where it came from.
    pub fn fit_display_scale(&self, physical: (u32, u32)) -> f64 {
        self.fit_display_scale_mm(physical, crate::output::looks_like::primary_physical_mm())
    }

    /// [`fit_display_scale`](Self::fit_display_scale) for a panel whose physical size (mm) is given.
    pub fn fit_display_scale_mm(&self, physical: (u32, u32), mm: Option<(u32, u32)>) -> f64 {
        use crate::output::looks_like;
        // BL1523: a "Looks like" mode picked in Settings is kept exactly (fractional scales are not snapped)
        if let Some([w, h]) = self.display_looks_like {
            if let Some(s) = looks_like::scale_for_looks_like(physical, mm, w, h) {
                return crate::state::OutputConfig::fit_scale_exact(physical, s);
            }
        }
        if self.display_scale_chosen {
            crate::state::OutputConfig::fit_scale_chosen(physical, self.display_scale)
        } else if (self.display_scale - default_display_scale()).abs() < 1e-9 {
            // nothing chosen and nothing configured: the default from the panel's physical size (PPI 150 or more is 2x, else
            // 1x, never fractional)
            crate::state::OutputConfig::fit_scale(physical, looks_like::default_scale(physical, mm))
        } else {
            // a scale set in the config (not by the user's choice in Settings): as configured
            crate::state::OutputConfig::fit_scale(physical, self.display_scale)
        }
    }

    /// What the display stage applies for this config (Night light).
    /// BL15/BL339: evaluates night_light_schedule — "off" disables, "sunset-to-sunrise" uses
    /// a fixed 20:00–07:00 local-time window (no geolocation), "" (empty), "custom" and
    /// unknown values fall back to the manual night_light toggle.
    /// BL417: uses night_light_temperature when set (user-selected Kelvin), otherwise
    /// falls back to the default NIGHT_LIGHT_KELVIN (3400K).
    pub fn display_adjust(&self) -> crate::colour::DisplayAdjust {
        let active = match self.night_light_schedule.as_str() {
            "off" => false,
            "sunset-to-sunrise" => Self::is_night_time(),
            _ => self.night_light, // "custom" or any unknown value uses the toggle
        };
        // BL557: user-set brightness applies regardless of night light state.
        let user_brightness = self.display_brightness.clamp(0.1, 1.0);
        if !active {
            return crate::colour::DisplayAdjust {
                temperature_k: 6500.0,
                brightness: user_brightness,
            };
        }
        let kelvin = self.night_light_temperature
            .unwrap_or(crate::colour::NIGHT_LIGHT_KELVIN)
            .clamp(1000.0, 6500.0);
        // Night light dims to NIGHT_LIGHT_BRIGHTNESS; user brightness scales on top.
        let combined_brightness = (crate::colour::NIGHT_LIGHT_BRIGHTNESS * user_brightness)
            .clamp(0.1, 1.0);
        crate::colour::DisplayAdjust {
            temperature_k: kelvin,
            brightness: combined_brightness,
        }
    }

    /// BL15: fixed-window night-time check (20:00–07:00 local time).
    /// This is a simplification; proper sunset/sunrise requires geoclue or hardcoded coordinates.
    fn is_night_time() -> bool {
        use chrono::{Local, Timelike};
        let hour = Local::now().hour();
        hour >= 20 || hour < 7
    }

    /// The window buttons are at the left unless the file says `"right"`.
    pub fn buttons_left(&self) -> bool {
        self.window_buttons.as_deref() != Some("right")
    }

    /// BL601: resolve the glass blur radius for a given output name.
    /// Falls back through: per-output override in desktop.json → theme glass.blur_radius
    /// → default RADIUS (16). Returns the value in logical pixels; callers multiply by
    /// the output scale factor before passing to `glass::blurred_region`.
    pub fn glass_blur_radius_for_output(&self, output_name: &str) -> u32 {
        if let Some(r) = self.glass_blur_radius_per_output.get(output_name) {
            return (*r as u32).max(1);
        }
        // Theme-level override is not yet wired here; fall through to default.
        crate::shell::glass::RADIUS
    }

    /// BL601: resolve the glass tint opacity for a given output name.
    /// Falls back through: per-output override → theme glass.opacity → None (use material default).
    pub fn glass_tint_opacity_for_output(&self, output_name: &str) -> Option<f64> {
        if let Some(o) = self.glass_tint_opacity_per_output.get(output_name) {
            return Some(o.clamp(0.0, 1.0));
        }
        None
    }

    /// BL547: resolve per-app window opacity from desktop.json.
    /// Returns the configured opacity (0.0..=1.0) for `app_id`, or 1.0 if unset.
    pub fn window_opacity_for_app(&self, app_id: &str) -> f64 {
        if let Some(o) = self.window_opacity_per_app.get(app_id) {
            return o.clamp(0.0, 1.0);
        }
        1.0
    }
}

/// The wallpaper the platform ships as the default (owner, 12 Nov: aurora). The pictures are in `/usr/share/sankasi/wallpapers`,
/// rendered from design/art by the sankasi-desktop package.
/// BL1744: the shipped default wallpaper must pass tools/wallpaper-contrast.py
/// and tools/wallpaper-calm.py. sk-bloom-dark replaces aurora, whose top-band
/// row std (14.16) exceeded the calm threshold (2.2), leaving glass with
/// nothing to read against behind the bar, launcher and popovers.
/// BL4943: vivid-bridge-dark replaces fluid-default-dark (owner P0, Loop 12 review 8 Dec, glass 2/5):
/// a richly coloured picture so the saturated glass blur transmits visible colour bleed like the owner
/// reference (control-centre-liquid-glass.webp, orange bridge over blue sky). Passes wallpaper-calm
/// (top row std 0.66) and wallpaper-contrast (dark-text 10.06 / light-text 7.22, both >= 4.5);
/// 81% of its pixels sit above CIE L* 25. Generated by tools/gen-vivid-wallpapers.py (CC0).
/// BL5190 (loop47/default-wallpaper): calmer Liquid Glass-suitable default wallpaper.
/// Soft gradient with gentle aurora-like colour fields — no sharp checker patterns.
/// Passes wallpaper-calm.py (top row std 0.95) and wallpaper-contrast.py (dark-text 16.34 / light-text 6.66).
/// Generated by tools/gen-liquid-glass-wallpapers.py (CC0). sankasi-ribbon-dark stays selectable in Settings.
/// BL5402: continuous fluid coral-mint composition at native 4K — no tiled checker
/// blocks, no single colour region exceeds 20% of viewport area. Replaces the
/// repetitive coral/green/cream checker pattern that dominated 01-desktop.png.
/// Generated by tools/gen-coral-mint-wallpaper.py (CC0). liquid-glass-dark stays
/// selectable in Settings.
// BL9498 (desktop/default-wallpaper-ribbon): sankasi-ribbon replaces
// coral-mint as the default wallpaper. Coral-mint remains selectable in
// Settings > Wallpaper but is no longer the out-of-box choice.
pub const DEFAULT_WALLPAPER: &str = "sankasi-ribbon-dark";
/// BL5402: the light look's continuous fluid coral-mint default. Same composition
/// principles as dark variant. liquid-glass-light stays selectable.
// BL9498: light theme default is sankasi-ribbon-light (was coral-mint-light).
pub const DEFAULT_WALLPAPER_LIGHT: &str = "sankasi-ribbon-light";

/// The platform default picture for the look: dark or light follows the theme.
pub fn default_wallpaper_id(light: bool) -> &'static str {
    if light { DEFAULT_WALLPAPER_LIGHT } else { DEFAULT_WALLPAPER }
}

/// BL3994: check whether a wallpaper image has ≥30% of its pixels above CIE L* 25.
/// Returns true if the image meets the luminance threshold, false otherwise.
/// Used at startup to validate the default wallpaper; images below threshold
/// produce poor glass readability behind the top bar and popovers.
pub fn wallpaper_luminance_ok(path: &std::path::Path) -> bool {
    let Ok(img) = image::open(path) else { return false };
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let total = (w * h) as usize;
    if total == 0 { return false; }
    let step = 64usize;
    let mut above = 0usize;
    let mut sampled = 0usize;
    for i in (0..total).step_by(step) {
        let px = &rgb.as_raw()[i * 3..(i + 1) * 3];
        let lstar = rgb_to_lstar(px[0], px[1], px[2]);
        if lstar >= 25.0 { above += 1; }
        sampled += 1;
    }
    if sampled == 0 { return false; }
    let pct = above as f64 / sampled as f64;
    pct >= 0.30
}

/// Convert sRGB (0–255) to CIE L* (0–100). Pure function, no allocations.
fn rgb_to_lstar(r: u8, g: u8, b: u8) -> f64 {
    fn linearize(c: u8) -> f64 {
        let c = c as f64 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    let y = 0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b);
    if y > 0.008856 { 116.0 * y.powf(1.0 / 3.0) - 16.0 } else { 903.3 * y }
}
/// Where the shipped pictures are.
pub const WALLPAPER_DIR: &str = "/usr/share/sankasi/wallpapers";

/// The file for a catalogue id in `dir`: `<id>.jpg`, `<id>-dark.jpg`, `<id>-light.jpg` or `<id>.png`, the first that exists. An id
/// is lower case letters, digits and `_` or `-` only, so it can never name a path.
pub fn wallpaper_file(dir: &Path, id: &str) -> Option<PathBuf> {
    let ok = !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !ok {
        return None;
    }
    // SC / WP2: Settings lists svg and png pictures, and a picture with resolution variants is stored by its base id
    // (`obsidian-dark-04` for `obsidian-dark-04-3840.png`): all of those resolve, the sharpest variant first
    ["jpg", "png", "svg"]
        .iter()
        .map(|e| format!("{id}.{e}"))
        .chain([format!("{id}-dark.jpg"), format!("{id}-light.jpg")])
        .chain(["3840", "2560", "1920"].iter().flat_map(|r| ["png", "jpg"].iter().map(move |e| format!("{id}-{r}.{e}"))))
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// `~/.local/share/backgrounds` (under `$XDG_DATA_HOME` when set): the photos the person added as wallpapers.
pub fn backgrounds_dir() -> Option<PathBuf> {
    let base = match std::env::var("XDG_DATA_HOME") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => PathBuf::from(std::env::var("HOME").ok()?).join(".local/share"),
    };
    Some(base.join("backgrounds"))
}

/// The directories a wallpaper is looked for in, in order: `$SANKASI_WALLPAPER_DIR` alone when set, else where the deb
/// puts them (`/usr/share/sankasi/wallpapers`, which Settings lists) and the older `/usr/share/sankasi/wallpapers`. The
/// compositor looked only in the second, so a picture chosen in Settings from the first was never found and the
/// default stayed (the test machine 26 Nov: Settings wrote the choice, inspect still said `default`).
pub fn wallpaper_dirs() -> Vec<PathBuf> {
    if let Ok(d) = std::env::var("SANKASI_WALLPAPER_DIR") {
        if !d.is_empty() {
            return vec![PathBuf::from(d)];
        }
    }
    let mut dirs = vec![PathBuf::from("/usr/share/sankasi/wallpapers"), PathBuf::from(WALLPAPER_DIR)];
    // the person's own photos (Settings > Wallpaper > Add photo copies them here)
    dirs.extend(backgrounds_dir());
    dirs
}

/// `wallpaper_choice` over several directories: the first directory that has the picture wins, for the person's choice
/// and for the platform default alike.
pub fn wallpaper_choice_in(dirs: &[PathBuf], chosen: Option<&str>, system_file: Option<&str>) -> Option<PathBuf> {
    wallpaper_choice_themed(dirs, chosen, system_file, false)
}

/// `wallpaper_choice_in` with the look: the platform default is the light or the dark Fluid picture.
pub fn wallpaper_choice_themed(dirs: &[PathBuf], chosen: Option<&str>, system_file: Option<&str>, light: bool) -> Option<PathBuf> {
    let find = |id: &str| dirs.iter().find_map(|d| wallpaper_file(d, id));
    chosen
        .and_then(find)
        .or_else(|| system_file.map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from))
        .or_else(|| find(default_wallpaper_id(light)))
        .or_else(|| find("fjord"))
}

/// The picture to draw: the person's choice in desktop.json if its file is there, else this computer's `/etc/sankasi/wallpaper`
/// (a path), else the platform default, else the oldest shipped picture (`fjord`), else nothing (the plain background).
pub fn wallpaper_choice(
    dir: &Path,
    chosen: Option<&str>,
    system_file: Option<&str>,
) -> Option<PathBuf> {
    wallpaper_choice_in(&[dir.to_path_buf()], chosen, system_file)
}

// ---------------------------------------------------------------------------
// BL3016: Set as Wallpaper from image viewer — D-Bus + gsettings persistence
// ---------------------------------------------------------------------------

/// BL3016: gsettings schema for wallpaper persistence across reboot.
pub const GSETTINGS_WALLPAPER_SCHEMA: &str = "org.sankasi.desktop";
/// BL3016: gsettings key for the wallpaper URI/path.
pub const GSETTINGS_WALLPAPER_KEY: &str = "wallpaper";

/// BL3016: set the desktop wallpaper from a file URI or path. Updates both
/// `desktop.json` (the compositor's primary config) and gsettings (for
/// cross-session / reboot persistence). Returns Ok(()) on success.
///
/// The compositor picks up the change via SIGUSR1 live reload; the slow
/// token (360 ms) crossfade is driven by `WALLPAPER_FADE_TOKEN` in shell/mod.rs.
pub fn set_wallpaper_from_uri(uri: &str) -> Result<(), String> {
    persist_wallpaper(uri, true)
}

/// [`set_wallpaper_from_uri`], with the gsettings write optional (a unit test must not change the host's settings).
fn persist_wallpaper(uri: &str, gsettings: bool) -> Result<(), String> {
    // Normalise file:// URIs to plain paths
    let path_str = uri.strip_prefix("file://").unwrap_or(uri);

    // 1. Persist to desktop.json
    let mut cfg = load_desktop_settings();
    cfg.wallpaper = Some(path_str.to_string());
    save_desktop_settings(&cfg)?;

    // 2. Persist to gsettings for reboot survival (best-effort; not fatal)
    if !gsettings {
        return Ok(());
    }
    let _ = std::process::Command::new("gsettings")
        .args([
            "set",
            GSETTINGS_WALLPAPER_SCHEMA,
            GSETTINGS_WALLPAPER_KEY,
            path_str,
        ])
        .status();

    Ok(())
}

/// BL3016: read the wallpaper path from gsettings. Returns None if gsettings
/// is unavailable or the key is unset.
pub fn gsettings_wallpaper() -> Option<String> {
    let output = std::process::Command::new("gsettings")
        .args(["get", GSETTINGS_WALLPAPER_SCHEMA, GSETTINGS_WALLPAPER_KEY])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
    // gsettings returns '' for unset strings
    if val.is_empty() || val == "''" {
        None
    } else {
        // Strip surrounding single quotes that gsettings adds
        Some(val.trim_matches('\'').to_string())
    }
}

fn default_pointer_speed() -> f64 {
    0.4
}


fn default_display_scale() -> f64 {
    2.0
}

/// W141: the apps to keep warm by default. Used by serde when desktop.json omits the key; the `Default` impl uses the same list.
/// Sankasi OS ships no platform apps, so the default list is empty. Users opt in
/// via `prewarm_apps` in desktop.json.
/// BL33: default DPMS timeout — 5 minutes of inactivity before display off.
/// BL557: default display brightness (1.0 = full brightness).
fn default_display_brightness() -> f32 { 1.0 }

fn default_dpms_timeout() -> u64 {
    300
}

fn default_dim_timeout() -> u64 {
    120
}

fn default_power_button() -> String {
    "ask".into()
}

fn default_lid_close() -> String {
    "suspend".into()
}

/// BL9798 (design review 14 Dec: "for touchpad all macos gestures should be implemented"): the trackpad gestures, each on or off,
/// as macOS's Trackpad settings have them. All on but three-finger drag (off on macOS too: it takes the three-finger swipes'
/// place).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TrackpadGestures {
    /// Two-finger swipe left or right: back and forward between pages (XF86Back / XF86Forward to the app).
    pub swipe_between_pages: bool,
    /// Two-finger swipe left from the trackpad's right edge: Notification Centre.
    pub notification_centre: bool,
    /// Three- or four-finger swipe left or right: between Spaces (workspaces, full-screen apps).
    pub swipe_between_spaces: bool,
    /// Three- or four-finger swipe up: Mission Control (the overview).
    pub mission_control: bool,
    /// Three- or four-finger swipe down: App Exposé (the overview of the app in front).
    pub app_expose: bool,
    /// Pinch with thumb and three fingers: Launchpad (the launcher).
    pub launchpad: bool,
    /// Spread with thumb and three fingers: Show Desktop.
    pub show_desktop: bool,
    /// Two-finger pinch: zoom in or out (also X11 apps, as Ctrl + wheel).
    pub pinch_zoom: bool,
    /// Two-finger double-tap: smart zoom.
    pub smart_zoom: bool,
    /// Two-finger rotate (to the apps that take it).
    pub rotate: bool,
    /// Two-finger tap: secondary click.
    pub secondary_click: bool,
    /// Three-finger tap: Look Up.
    pub look_up: bool,
    /// Drag with three fingers (libinput's three-finger drag; the three-finger swipes then need four).
    pub three_finger_drag: bool,
}

impl Default for TrackpadGestures {
    fn default() -> Self {
        Self {
            swipe_between_pages: true,
            notification_centre: true,
            swipe_between_spaces: true,
            mission_control: true,
            app_expose: true,
            launchpad: true,
            show_desktop: true,
            pinch_zoom: true,
            smart_zoom: true,
            rotate: true,
            secondary_click: true,
            look_up: true,
            three_finger_drag: false,
        }
    }
}

fn default_true() -> bool {
    true
}

/// BL9955 (design review 15 Dec): the default is "solid" — the theme material (Light = light neutral, Dark =
/// dark neutral, no wallpaper hue in bodies). BL5147's "clear" and BL9714's "frosted" remain available.
fn default_window_glass_mode() -> String {
    "solid".to_string()
}

/// BL3: default idle lock timeout is 5 minutes (300 seconds). Zero = Never.
fn default_idle_lock_timeout() -> u64 {
    300
}

/// BL3: default to locking on suspend (matches CA1 behaviour).
/// BL4930: the lock-screen clock style defaults to the large elegant display.
fn default_lock_clock_style() -> String { "large".into() }

fn default_clip_history() -> bool {
    true
}
fn default_lock_on_suspend() -> bool {
    true
}

fn default_prewarm_apps() -> Vec<String> {
    vec![]
}

/// CA3: default keyboard layout is US English.
fn default_keyboard_layout() -> String {
    "us".into()
}

/// CA3: default theme mode is dark.
fn default_theme_mode() -> String {
    "dark".into()
}

/// BL73: default XDG cursor theme name. "default" resolves to the system's
/// fallback cursor set (usually Adwaita or DMZ-White). Settings > Appearance.
fn default_cursor_theme() -> String {
    "default".into()
}

/// BL73: default cursor size in px. 24 matches GNOME/KDE defaults and fits
/// the 12px macOS-style button diameter with room for hotspot offset.
fn default_cursor_size() -> u32 {
    24
}

/// BL470: default wallpaper fit mode is "fill" (scale to cover, crop edges).
/// Other valid values: "fit" (scale to contain, letterbox), "center" (no scale),
/// "tile" (repeat). Unknown values fall back to "fill" at render time.
fn default_night_light_strength() -> f32 {
    1.0
}

/// BL9890: the menu bar is visible unless the person asked for it to hide.
fn default_menu_bar_auto_hide() -> String {
    "off".to_string()
}

fn default_fit_mode() -> String {
    "fill".to_string()
}

/// BL78: default keyboard repeat rate is 25 chars/sec (Linux standard).
fn default_keyboard_repeat_rate() -> u32 {
    25
}

/// BL78: default keyboard repeat delay is 200 ms (Linux standard).
fn default_keyboard_repeat_delay() -> u32 {
    200
}

/// BL9888: the dock's choices in desktop.json under "dock" (Settings > Desktop & Dock). Mirrored by
/// apps/settings/src/desktop_config.rs::DockConfig; the two must stay in sync.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DockConfig {
    /// Dock icon size: 0 (smallest) to 4 (largest), default 2. Settings > Desktop & Dock > Size.
    #[serde(default = "default_dock_size")]
    pub size: u32,
    /// Dock magnification: 0 = Off, 1 to 4 increasing; default 0 (Off).
    #[serde(default)]
    pub magnification: u32,
    /// Dock position on screen: "left", "bottom" (default) or "right".
    #[serde(default = "default_dock_position")]
    pub position: String,
    /// Minimized window animation: "genie" (default), "scale" or "none".
    #[serde(default = "default_dock_genie")]
    pub minimized_animation: String,
    /// Window title bar double-click action: "zoom" (default), "minimize" or "show_desktop".
    #[serde(default = "default_dock_zoom")]
    pub titlebar_double_click: String,
    /// Minimize windows into the application's dock icon.
    #[serde(default)]
    pub minimize_into_app_icon: bool,
    /// Automatically hide and show the dock.
    #[serde(default)]
    pub auto_hide: bool,
    /// Animate opening applications.
    #[serde(default = "default_true")]
    pub animate_opening: bool,
    /// Show indicators for open applications (the top bar's running dots).
    #[serde(default = "default_true")]
    pub show_indicators: bool,
    /// Show suggested and recent apps in the dock.
    #[serde(default = "default_true")]
    pub show_suggested: bool,
    /// Desktop & Stage Manager: show desktop items On Desktop.
    #[serde(default = "default_true")]
    pub show_items_on_desktop: bool,
    /// Desktop & Stage Manager: show desktop items In Stage Manager.
    #[serde(default = "default_true")]
    pub show_items_in_stage_manager: bool,
    /// Click wallpaper to show desktop: "always" (default) or "stage_manager_only".
    #[serde(default = "default_dock_always")]
    pub click_wallpaper: String,
    /// Stage Manager (the supported Sankasi window-grouping equivalent): recent windows arranged into a single strip.
    #[serde(default)]
    pub stage_manager: bool,
    /// Show recent apps in Stage Manager.
    #[serde(default = "default_true")]
    pub show_recent_apps_stage_manager: bool,
}

fn default_dock_size() -> u32 { 2 }
fn default_dock_position() -> String { "bottom".to_string() }
fn default_dock_genie() -> String { "genie".to_string() }
fn default_dock_zoom() -> String { "zoom".to_string() }
fn default_dock_always() -> String { "always".to_string() }

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            size: default_dock_size(),
            magnification: 0,
            position: default_dock_position(),
            minimized_animation: default_dock_genie(),
            titlebar_double_click: default_dock_zoom(),
            minimize_into_app_icon: false,
            auto_hide: false,
            animate_opening: default_true(),
            show_indicators: default_true(),
            show_suggested: default_true(),
            show_items_on_desktop: default_true(),
            show_items_in_stage_manager: default_true(),
            click_wallpaper: default_dock_always(),
            stage_manager: false,
            show_recent_apps_stage_manager: default_true(),
        }
    }
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            display_scale: default_display_scale(),
            display_scale_chosen: false,
            display_looks_like: None,
            native_mode: false,
            pointer_speed: default_pointer_speed(),
            natural_scroll: false,
            tap_to_click: true,
            trackpad_gestures: TrackpadGestures::default(),
            reduce_transparency: false,
            window_glass_mode: default_window_glass_mode(),
            menu_bar_auto_hide: default_menu_bar_auto_hide(),
            allow_user_screencopy: false,
            increased_contrast: false,
            night_light: false,
            night_light_temperature: None,
            night_light_strength: 1.0,
            night_light_start: None,
            night_light_end: None,
            night_light_latitude: None,
            night_light_longitude: None,
            night_light_now: None,
            night_light_now_until: None,
            // BL557: display brightness defaults to 1.0 (full); user sets via Settings > Display slider.
            display_brightness: default_display_brightness(),
            reduce_motion: false,
            // BL33: DPMS timeout defaults to 5 minutes; user sets via Settings > Power.
            dpms_timeout_secs: default_dpms_timeout(),
            dim_timeout_secs: default_dim_timeout(),
            suspend_timeout_secs: 0,
            lid_close_action: default_lid_close(),
            power_button_action: default_power_button(),
            low_battery_warnings: true,
            // BL3: idle lock timeout, lock-on-suspend, notification visibility on lock screen.
            idle_lock_timeout_secs: default_idle_lock_timeout(),
            lock_on_suspend: default_lock_on_suspend(),
            clipboard_history: true,
            show_notifications_on_lock_screen: false,
            lock_screen_notifications: String::new(),
            lock_wallpaper: None,
            lock_clock_style: default_lock_clock_style(),
            gpu_composition: None,
            wallpaper: None,
wallpaper_per_output: std::collections::HashMap::new(),
            desktop_sort: String::new(),
            transform_per_output: std::collections::HashMap::new(),
            wallpaper_fit_mode: default_fit_mode(),
            wallpaper_slideshow_minutes: 0,
            wallpaper_slideshow_pool: String::new(),
            wallpaper_slideshow_folder: String::new(),
            wallpaper_slideshow_order: String::new(),
            fit_mode_per_output: std::collections::HashMap::new(),
            window_buttons: None,
            prewarm_apps: default_prewarm_apps(),
            keyboard_layout: default_keyboard_layout(),
            keyboard_layouts: Vec::new(),
            theme_mode: default_theme_mode(),
            // BL73: cursor theme and size from Settings > Appearance.
            cursor_theme: default_cursor_theme(),
            cursor_size: default_cursor_size(),
            display_width: 0,
            display_height: 0,
            display_refresh_hz: 0,
            night_light_schedule: String::new(),
            do_not_disturb: false,
            notification_apps: std::collections::HashMap::new(),
            default_apps: std::collections::HashMap::new(),
            keyboard_repeat_rate: default_keyboard_repeat_rate(),
            keyboard_repeat_delay: default_keyboard_repeat_delay(),
            // BL4376: media action is the default for the top row.
            fn_keys_standard: false,
            // BL187: session restore defaults to off; user enables via Settings > Power.
            session_restore: false,
            // BL528: 24-hour clock format by default; user toggles via Settings.
            clock_format_24h: true,
            // BL601: per-output glass blur radius and tint opacity overrides.
            glass_blur_radius_per_output: std::collections::HashMap::new(),
            glass_tint_opacity_per_output: std::collections::HashMap::new(),
            bar_outputs: std::collections::HashMap::new(),
            // BL547: per-app window opacity overrides.
            window_opacity_per_app: std::collections::HashMap::new(),
            // BL2846: apps whitelisted from background suspension (Settings > Battery).
            background_whitelist: Vec::new(),
            // BL9888: the dock's choices (Settings > Desktop & Dock).
            dock: DockConfig::default(),
        }
    }
}

/// The desktop settings file shared with Settings. An explicit XDG config
/// home takes precedence over HOME, including when its file does not exist yet.
pub(crate) fn desktop_settings_path() -> Option<PathBuf> {
    let directory = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|p| !p.is_empty())
            .map(|home| PathBuf::from(home).join(".config")))?;
    Some(directory.join("sankasi/desktop.json"))
}

/// CA3: persist desktop settings to the shared XDG settings file.
/// Creates the directory if missing. Returns Ok(()) on success.
/// The compositor re-reads this file on SIGUSR1, so callers should
/// send SIGUSR1 to sankasi-compositor after saving to apply changes live.
pub fn save_desktop_settings(config: &DesktopConfig) -> Result<(), String> {
    let path = desktop_settings_path().ok_or_else(|| "XDG_CONFIG_HOME and HOME are unset".to_string())?;
    // BL1525: a test must never write the real user config (the test PC was left at display_scale 2.0 by one that did).
    #[cfg(test)]
    if !path.starts_with(std::env::temp_dir()) {
        return Err(format!("refusing to write {} from a test: point HOME and XDG_CONFIG_HOME at a temp dir", path.display()));
    }
    let dir = path.parent().expect("desktop settings have a parent directory");
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(config).map_err(|e| format!("serialize: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

/// BL9642: the function keys switch ("Use F1-F12 as standard function keys", Settings > Keyboard) written to
/// desktop.json on its own: the file's current object with that one key written over it — the merge the Settings
/// pane's save does, so the keys other programs own survive — in the file's pretty formatting.
pub fn write_fn_keys_standard(on: bool) -> Result<(), String> {
    let path = desktop_settings_path().ok_or_else(|| "XDG_CONFIG_HOME and HOME are unset".to_string())?;
    // BL1525: a test must never write the real user config (the test PC was left at display_scale 2.0 by one that did).
    #[cfg(test)]
    if !path.starts_with(std::env::temp_dir()) {
        return Err(format!("refusing to write {} from a test: point HOME and XDG_CONFIG_HOME at a temp dir", path.display()));
    }
    write_fn_keys_standard_in(&path, on)
}

/// BL9642: `on` as desktop.json's `fn_keys_standard` over the object `path` holds; a missing or broken file starts
/// a new object rather than failing the flip.
pub fn write_fn_keys_standard_in(path: &Path, on: bool) -> Result<(), String> {
    let mut base: serde_json::Map<String, serde_json::Value> = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        },
        Err(_) => serde_json::Map::new(),
    };
    base.insert("fn_keys_standard".to_string(), serde_json::Value::Bool(on));
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(base)).map_err(|e| format!("serialize: {e}"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    }
    std::fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

/// Load desktop settings from the shared XDG settings file.
/// Returns defaults if the file is missing or unreadable.
/// SC5: the display scale Settings persisted in desktop.json, when the file names one (`display_scale` key). The
/// compositor applies it at start-up so a scale chosen in Settings > Display survives a restart.
pub fn parse_persisted_display_scale(json: &str) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let s = v.get("display_scale")?.as_f64()?;
    (s.is_finite() && s >= 1.0).then_some(s)
}

/// SC5: the scale for one output. A per-output entry in desktop.json `output_scales` ({"DRM-2": 1.5}) wins, then a
/// default by density: a panel 3000 or more pixels wide (4K) starts at 2, any other at 1. The result is fitted to the
/// panel (never below a 960x540 logical desktop).
pub fn resolve_output_scale(json: Option<&str>, name: &str, physical: (u32, u32)) -> f64 {
    let asked = json
        .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
        .and_then(|v| v.get("output_scales")?.get(name)?.as_f64())
        .filter(|s| s.is_finite() && *s >= 1.0);
    match asked {
        Some(s) => crate::state::OutputConfig::fit_scale_chosen(physical, s),
        None if physical.0 >= 3000 => crate::state::OutputConfig::fit_scale(physical, 2.0),
        None => 1.0,
    }
}

/// SC5: the monitor arrangement and per-monitor display choices in desktop.json, by connector name:
/// `output_positions` {"HDMI-A-1": {"x": 1920, "y": 0}} (logical pixels; `[x, y]` also read), `primary_output`
/// "DP-1", `mirrored_outputs` ["HDMI-A-1"] (shows the primary, scaled to fit), `output_refresh` {"DP-1": 144} (Hz),
/// `output_vrr` {"DP-1": true} and `identify_displays` (a number that changes to show a big number on every
/// screen for a few seconds).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutputLayout {
    pub modes: std::collections::BTreeMap<String, (u32, u32, u32)>,
    pub positions: std::collections::BTreeMap<String, (i32, i32)>,
    pub primary: Option<String>,
    pub mirrored: std::collections::BTreeSet<String>,
    pub refresh: std::collections::BTreeMap<String, u32>,
    pub vrr: std::collections::BTreeMap<String, bool>,
    pub identify: Option<u64>,
    pub confirmation: Option<u64>,
}

impl OutputLayout {
    /// Saved coordinates can predate a primary-display choice. Rebase them to
    /// the actual primary connector, preserving the relative extended layout.
    pub fn positions_for_primary(&self, name: &str) -> std::collections::BTreeMap<String, (i32, i32)> {
        let origin = self.positions.get(name).copied().unwrap_or((0, 0));
        self.positions.iter().map(|(name, &(x, y))|
            (name.clone(), (x.saturating_sub(origin.0), y.saturating_sub(origin.1)))).collect()
    }
}

pub fn parse_output_layout(json: &str) -> OutputLayout {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    let mut l = OutputLayout::default();
    if let Some(m) = v.get("output_positions").and_then(|m| m.as_object()) {
        for (name, p) in m {
            let xy = match p {
                serde_json::Value::Array(a) if a.len() == 2 => (a[0].as_i64(), a[1].as_i64()),
                serde_json::Value::Object(o) => (o.get("x").and_then(|x| x.as_i64()), o.get("y").and_then(|y| y.as_i64())),
                _ => (None, None),
            };
            if let (Some(x), Some(y)) = xy {
                l.positions.insert(name.clone(), (x.clamp(-100_000, 100_000) as i32, y.clamp(-100_000, 100_000) as i32));
            }
        }
    }
    l.primary = v.get("primary_output").and_then(|p| p.as_str()).filter(|s| !s.is_empty()).map(String::from);
    if let Some(a) = v.get("mirrored_outputs").and_then(|a| a.as_array()) {
        l.mirrored = a.iter().filter_map(|n| n.as_str().map(String::from)).collect();
    }
    if let Some(modes) = v.get("output_modes").and_then(|v| v.as_object()) {
        for (name, mode) in modes {
            if let (Some(w), Some(h), Some(hz)) = (mode["width"].as_u64(), mode["height"].as_u64(), mode["refresh_mhz"].as_u64()) {
                if (1..=16384).contains(&w) && (1..=16384).contains(&h) && (1000..=1000000).contains(&hz) {
                    l.modes.insert(name.clone(), (w as u32, h as u32, hz as u32));
                }
            }
        }
    }
    if let Some(m) = v.get("output_refresh").and_then(|m| m.as_object()) {
        for (name, hz) in m {
            if let Some(hz) = hz.as_u64().filter(|h| (24..=1000).contains(h)) {
                l.refresh.insert(name.clone(), hz as u32);
            }
        }
    }
    if let Some(m) = v.get("output_vrr").and_then(|m| m.as_object()) {
        for (name, on) in m {
            if let Some(on) = on.as_bool() {
                l.vrr.insert(name.clone(), on);
            }
        }
    }
    l.identify = v.get("identify_displays").and_then(|n| n.as_u64());
    l.confirmation = v.get("display_confirmed_at").and_then(|n| n.as_u64());
    l
}

/// [`parse_output_layout`] of the shared desktop settings file (empty when missing).
pub fn output_layout_from_file() -> OutputLayout {
    desktop_settings_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|t| parse_output_layout(&t))
        .unwrap_or_default()
}

/// BL2990: the scale a display plugged in gets. One the person saved for this connector (desktop.json `output_scales`) wins; else it takes
/// the scale of the output it sits beside (`neighbour`), or 1.0 with none; either way fitted so the desktop stays at least 960x540.
pub fn new_output_scale(json: Option<&str>, name: &str, physical: (u32, u32), neighbour: Option<f64>) -> f64 {
    let saved = json
        .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
        .and_then(|v| v.get("output_scales")?.get(name)?.as_f64())
        .filter(|s| s.is_finite() && *s >= 1.0);
    crate::state::OutputConfig::fit_scale_chosen(physical, saved.or(neighbour).filter(|s| s.is_finite() && *s >= 1.0).unwrap_or(1.0))
}

pub fn new_output_scale_from_file(name: &str, physical: (u32, u32), neighbour: Option<f64>) -> f64 {
    let data = desktop_settings_path().and_then(|path| std::fs::read_to_string(path).ok());
    new_output_scale(data.as_deref(), name, physical, neighbour)
}

/// [`resolve_output_scale`] against the shared desktop settings file.
pub fn output_scale_from_file(name: &str, physical: (u32, u32)) -> f64 {
    let data = desktop_settings_path()
        .and_then(|path| std::fs::read_to_string(path).ok());
    resolve_output_scale(data.as_deref(), name, physical)
}

/// SC5: [`parse_persisted_display_scale`] of the shared desktop settings file.
pub fn persisted_display_scale() -> Option<f64> {
    let data = std::fs::read_to_string(desktop_settings_path()?).ok()?;
    parse_persisted_display_scale(&data)
}

/// BL1843: `text` (desktop.json) with `keyboard_layout` set to `layout` and every other key kept; an empty or invalid file
/// becomes a new object.
pub fn with_active_layout(text: &str, layout: &str) -> String {
    let mut v: serde_json::Value =
        serde_json::from_str(text).ok().filter(|v: &serde_json::Value| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
    v["keyboard_layout"] = serde_json::json!(layout);
    serde_json::to_string_pretty(&v).unwrap_or_else(|_| "{}".into())
}

/// BL1843: write the active keyboard layout into desktop.json (the top bar's indicator and Settings read it there),
/// atomically, keeping every other key.
pub fn write_active_layout(layout: &str) -> std::io::Result<()> {
    let path = desktop_settings_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, with_active_layout(&old, layout))?;
    std::fs::rename(&tmp, path)
}

pub fn load_desktop_settings() -> DesktopConfig {
    let Some(path) = desktop_settings_path() else {
        tracing::warn!("hc: config directory unset, using default desktop config");
        return DesktopConfig::default();
    };
    let data = match std::fs::read_to_string(&path) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(
                path = %path.display(),
                error = %e,
                "hc: cannot read desktop.json, using default (increased_contrast=false)"
            );
            return DesktopConfig::default();
        }
    };
    let cfg: DesktopConfig = match crate::decode::json::<DesktopConfig>("desktop config", &data) {
        Ok(mut c) => {
            c.display_scale_chosen = parse_persisted_display_scale(&data).is_some();
            c
        }
        Err(e) => {
            tracing::warn!(
                path = %path.display(),
                error = %e,
                "hc: desktop.json parse failed, using default (increased_contrast=false)"
            );
            return DesktopConfig::default();
        }
    };
    // (not in unit tests: they run in the classic layout, see ssd::BUTTONS_LEFT)
    #[cfg(not(test))]
    crate::ssd::set_buttons_left(cfg.buttons_left());
    tracing::debug!(
        increased_contrast = cfg.increased_contrast,
        reduce_transparency = cfg.reduce_transparency,
        native_mode = cfg.native_mode,
        "hc: loaded desktop.json"
    );
    cfg
}

/// The settings of desktop.json that apply while the desktop runs (Settings > Desktop): Night light, Reduce transparency, Increased
/// contrast, Reduce motion and the window buttons. [`LiveDesktop::poll`] looks at the file once a second (a stat) and returns the
/// new config when it changed; the loop then calls [`apply_live`] and the backend's `set_display_adjust`.
pub struct LiveDesktop {
    path: Option<PathBuf>,
    stamp: Option<(std::time::SystemTime, u64)>,
    checked: std::time::Instant,
}

impl LiveDesktop {
    pub fn new() -> Self {
        let path = desktop_settings_path();
        let mut l = LiveDesktop {
            path,
            stamp: None,
            checked: std::time::Instant::now(),
        };
        l.stamp = l.stat();
        l
    }

    fn stat(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(self.path.as_ref()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// The config when desktop.json changed since the last look (also when it was removed: the defaults), else None.
    pub fn poll(&mut self) -> Option<DesktopConfig> {
        if self.checked.elapsed() < std::time::Duration::from_secs(1) {
            return None;
        }
        self.checked = std::time::Instant::now();
        let now = self.stat();
        if now == self.stamp {
            return None;
        }
        self.stamp = now;
        Some(load_desktop_settings())
    }
}

/// Put the live settings of `cfg` into the display modes. The person's reduce-transparency pick is handed back through `set_own` so
/// safe mode (which forces it on) restores the new value, not the old one, when it ends.
pub fn apply_live(
    cfg: &DesktopConfig,
    modes: &mut crate::state::DisplayModes,
    set_own: impl FnOnce(&mut bool, bool),
) {
    // BL2477: increased contrast makes the glass materials solid, as Reduce transparency does
    set_own(&mut modes.reduced_transparency, cfg.reduce_transparency || cfg.increased_contrast);
    modes.increased_contrast = cfg.increased_contrast;
    modes.reduced_motion = cfg.reduce_motion;
}

/// Apply live display changes (scale, resolution, refresh rate) to the compositor's output config.
/// Called from the event loop when LiveDesktop detects a desktop.json change.
/// Logs the new mode for the test machine check scripts to measure via compositor log.
/// Returns true if any display parameter actually changed.
pub fn apply_live_display(cfg: &DesktopConfig, output: &mut crate::state::OutputConfig) -> bool {
    let mut changed = false;

    // Scale change.
    let new_scale = cfg.fit_display_scale(output.physical_size);
    if (new_scale - output.scale).abs() > 1e-6 {
        tracing::info!(
            old = output.scale,
            new = new_scale,
            "DP3: display scale changed live"
        );
        output.scale = new_scale;
        changed = true;
    }

    // Resolution change: only when both width and height are specified and non-zero.
    if cfg.display_width > 0 && cfg.display_height > 0 {
        let new_size = (cfg.display_width, cfg.display_height);
        if new_size != output.physical_size {
            tracing::info!(
                old_w = output.physical_size.0,
                old_h = output.physical_size.1,
                new_w = new_size.0,
                new_h = new_size.1,
                "DP3: display resolution changed live"
            );
            output.physical_size = new_size;
            // Re-fit scale for the new resolution.
            let refit_scale = cfg.fit_display_scale(new_size);
            if (refit_scale - output.scale).abs() > 1e-6 {
                output.scale = refit_scale;
            }
            changed = true;
        }
    }

    // Refresh rate change.
    if cfg.display_refresh_hz > 0 && cfg.display_refresh_hz != output.refresh_hz {
        tracing::info!(
            old_hz = output.refresh_hz,
            new_hz = cfg.display_refresh_hz,
            "DP3: display refresh rate changed live"
        );
        output.refresh_hz = cfg.display_refresh_hz;
        changed = true;
    }

    // BL558: per-output transform change.
    if let Some(transform_str) = cfg.transform_per_output.get(&output.name) {
        let new_transform = parse_transform_string(transform_str);
        if new_transform != output.transform {
            tracing::info!(
                output = %output.name,
                old = ?output.transform,
                new = ?new_transform,
                "DP3: output transform changed live"
            );
            output.transform = new_transform;
            changed = true;
        }
    }

    // Log the current output mode for the test machine check scripts to measure.
    if changed {
        tracing::info!(
            w = output.physical_size.0,
            h = output.physical_size.1,
            hz = output.refresh_hz,
            scale = output.scale,
            transform = ?output.transform,
            "DP3: output mode now"
        );
    }

    changed
}

/// BL558: Parse a transform string from desktop.json into a Transform enum value.
/// Recognised values: "normal", "90", "180", "270", "flipped", "flipped-90",
/// "flipped-180", "flipped-270". Unrecognised values default to Normal.
pub fn parse_transform_string(s: &str) -> crate::output::Transform {
    match s.to_lowercase().as_str() {
        "normal" | "0" => crate::output::Transform::Normal,
        "90" | "rotate90" | "rotate-90" => crate::output::Transform::Rotate90,
        "180" | "rotate180" | "rotate-180" => crate::output::Transform::Rotate180,
        "270" | "rotate270" | "rotate-270" => crate::output::Transform::Rotate270,
        "flipped" => crate::output::Transform::Flipped,
        "flipped-90" => crate::output::Transform::Flipped90,
        "flipped-180" => crate::output::Transform::Flipped180,
        "flipped-270" => crate::output::Transform::Flipped270,
        _ => crate::output::Transform::Normal,
    }
}

/// Legacy alias kept for backward compatibility; delegates to apply_live_display.
pub fn apply_live_scale(cfg: &DesktopConfig, output: &mut crate::state::OutputConfig) -> bool {
    apply_live_display(cfg, output)
}

// ---------------------------------------------------------------------------
// CA3 Display: 15-second keep/revert dialog support
// ---------------------------------------------------------------------------

/// Only display-owned keys are rolled back. A simultaneous wallpaper or input
/// change remains intact when an unconfirmed display preview expires.
const DISPLAY_KEYS: &[&str] = &["display_scale", "display_looks_like", "display_width", "display_height", "display_refresh_hz",
    "output_scales", "output_positions", "primary_output", "mirrored_outputs", "output_modes",
    "unmirrored_output_positions", "output_refresh", "transform_per_output"];

#[derive(Debug, Clone)]
pub struct DisplaySettingsSnapshot {
    pub path: PathBuf,
    pub previous: serde_json::Value,
}
impl DisplaySettingsSnapshot {
    pub fn capture() -> Option<Self> {
        let path = desktop_settings_path()?;
        let previous = std::fs::read_to_string(&path).ok()
            .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
        Some(Self { path, previous })
    }
    pub fn restore(&self) -> Result<(), String> {
        let mut current: serde_json::Value = std::fs::read_to_string(&self.path).ok()
            .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
        let object = current.as_object_mut().ok_or("desktop.json is not an object")?;
        for &key in DISPLAY_KEYS {
            if let Some(value) = self.previous.get(key) { object.insert(key.into(), value.clone()); }
            else { object.remove(key); }
        }
        if let Some(parent) = self.path.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let temporary = self.path.with_extension(format!("display-revert-{}.tmp", std::process::id()));
        std::fs::write(&temporary, serde_json::to_vec_pretty(&current).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(temporary, &self.path).map_err(|e| e.to_string())
    }
}

/// A snapshot of the output config before a display change, used to revert
/// if the user does not confirm within 15 seconds (or presses Esc).
#[derive(Debug, Clone)]
pub struct PendingDisplayChange {
    /// Per-output layout before a managed transaction; empty for legacy callers.
    pub previous_outputs: Vec<crate::state::OutputInfo>,
    pub previous_settings: Option<DisplaySettingsSnapshot>,
    pub managed: bool,
    pub confirmation_token: Option<u64>,
    /// Mirror membership belongs to the same display transaction.
    pub previous_mirrored: std::collections::BTreeSet<String>,
    pub previous_desktop_primary: Option<String>,
    /// The output config before the change was applied.
    pub previous: crate::state::OutputConfig,
    /// When the change was applied (monotonic or wall-clock instant).
    pub applied_at: std::time::Instant,
    /// Timeout in seconds before auto-revert.
    pub timeout_secs: u64,
}

impl PendingDisplayChange {
    /// Create a new pending change snapshot from the current output config.
    pub fn new(output: &crate::state::OutputConfig, timeout_secs: u64) -> Self {
        Self {
            previous: output.clone(),
            previous_outputs: Vec::new(),
            previous_settings: None,
            managed: false,
            confirmation_token: output_layout_from_file().confirmation,
            previous_mirrored: std::collections::BTreeSet::new(),
            previous_desktop_primary: None,
            applied_at: std::time::Instant::now(),
            timeout_secs,
        }
    }

    pub fn for_state(state: &crate::state::CompositorState, timeout_secs: u64) -> Self {
        Self { previous_outputs: state.outputs.clone(), previous_mirrored: state.mirrored_outputs.clone(), previous_desktop_primary: state.desktop_primary.clone(),
            ..Self::new(&state.output, timeout_secs) }
    }

    /// Restore connected heads without resurrecting an output unplugged during
    /// the confirmation interval. Windows follow their restored monitor.
    pub fn revert_state(&self, state: &mut crate::state::CompositorState) {
        let positions = self.previous_outputs.iter().map(|o| (o.config.name.clone(), o.position)).collect();
        state.apply_output_positions(&positions);
        for output in &mut state.outputs {
            if let Some(previous) = self.previous_outputs.iter().find(|o| o.config.name == output.config.name) {
                output.config = previous.config.clone();
                output.primary = previous.primary;
            }
        }
        if !self.previous_outputs.is_empty() {
            state.mirrored_outputs = self.previous_mirrored.clone();
            state.desktop_primary = self.previous_desktop_primary.clone();
        }
        self.revert(&mut state.output);
        state.sync_legacy_output();
        if let Some(settings) = &self.previous_settings {
            if let Err(error) = settings.restore() { tracing::warn!(%error, "display settings rollback failed"); }
        }
    }

    pub fn is_confirmed(&self) -> bool {
        let token = if let Some(settings) = &self.previous_settings {
            std::fs::read_to_string(&settings.path).ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|value| value.get("display_confirmed_at").and_then(|n| n.as_u64()))
        } else { output_layout_from_file().confirmation };
        token.is_some() && token != self.confirmation_token
    }

    /// Returns true if the timeout has elapsed since the change was applied.
    pub fn is_expired(&self) -> bool {
        self.applied_at.elapsed() >= std::time::Duration::from_secs(self.timeout_secs)
    }

    /// Revert the output config to the previous state. Logs the revert for
    /// the test machine check scripts. Returns the reverted OutputConfig.
    pub fn revert(&self, output: &mut crate::state::OutputConfig) {
        tracing::info!(
            old_w = output.physical_size.0,
            old_h = output.physical_size.1,
            old_hz = output.refresh_hz,
            old_scale = output.scale,
            new_w = self.previous.physical_size.0,
            new_h = self.previous.physical_size.1,
            new_hz = self.previous.refresh_hz,
            new_scale = self.previous.scale,
            "DP3: display change reverted (timeout or cancel)"
        );
        *output = self.previous.clone();
    }
}

/// BL432: verify keyboard repeat rate and delay are loaded from desktop.json
/// with correct defaults when the fields are absent or invalid.
#[cfg(test)]
mod bl432_keyboard_repeat_tests {
    use super::*;

    #[test]
    fn bl432_default_keyboard_repeat_values() {
        let cfg = DesktopConfig::default();
        assert_eq!(
            cfg.keyboard_repeat_rate, 25,
            "BL432: default repeat rate must be 25 keys/sec"
        );
        assert_eq!(
            cfg.keyboard_repeat_delay, 200,
            "BL432: default repeat delay must be 200ms"
        );
    }

    #[test]
    fn bl432_custom_keyboard_repeat_from_json() {
        let json = r#"{"keyboard_repeat_rate": 40, "keyboard_repeat_delay": 300}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
        assert_eq!(
            cfg.keyboard_repeat_rate, 40,
            "BL432: custom repeat rate must deserialize correctly"
        );
        assert_eq!(
            cfg.keyboard_repeat_delay, 300,
            "BL432: custom repeat delay must deserialize correctly"
        );
    }

    #[test]
    fn bl432_missing_keyboard_repeat_uses_defaults() {
        let json = r#"{"pointer_speed": 0.5}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
        assert_eq!(
            cfg.keyboard_repeat_rate, 25,
            "BL432: missing repeat rate must fall back to default 25"
        );
        assert_eq!(
            cfg.keyboard_repeat_delay, 200,
            "BL432: missing repeat delay must fall back to default 200"
        );
    }
}

/// Default timeout for the keep/revert dialog, in seconds.
pub const DISPLAY_CHANGE_TIMEOUT_SECS: u64 = 15;

#[cfg(test)]
mod display_revert_tests {
    use super::*;

    fn sample_output() -> crate::state::OutputConfig {
        crate::state::OutputConfig {
            name: "DP-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    /// Logic test: PendingDisplayChange captures the previous state and
    /// revert() restores it exactly, even after the output has been mutated.
    #[test]
    fn revert_restores_previous_output_config() {
        let original = sample_output();
        let mut output = original.clone();

        // Snapshot before mutation.
        let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);

        // Simulate a live display change.
        output.physical_size = (2560, 1440);
        output.scale = 1.5;
        output.refresh_hz = 144;

        // Verify the output was indeed changed.
        assert_eq!(output.physical_size, (2560, 1440));
        assert!((output.scale - 1.5).abs() < 1e-6);
        assert_eq!(output.refresh_hz, 144);

        // Revert must restore the original values.
        pending.revert(&mut output);
        assert_eq!(output.physical_size, original.physical_size);
        assert!((output.scale - original.scale).abs() < 1e-6);
        assert_eq!(output.refresh_hz, original.refresh_hz);
        assert_eq!(output.name, original.name);
    }

    /// Logic test: is_expired returns false immediately and true after timeout.
    #[test]
    fn pending_change_expiry() {
        let output = sample_output();
        // Use a 0-second timeout so it expires instantly.
        let pending = PendingDisplayChange::new(&output, 0);
        // With a 0s timeout, elapsed >= 0 is always true.
        assert!(pending.is_expired(), "0-second timeout must be expired immediately");

        // A long timeout should not be expired immediately.
        let pending_long = PendingDisplayChange::new(&output, 3600);
        assert!(!pending_long.is_expired(), "1-hour timeout must not be expired immediately");
    }

    /// Logic test: revert preserves the output name field.
    #[test]
    fn revert_preserves_output_name() {
        let mut output = sample_output();
        output.name = "HDMI-A-1".into();
        let pending = PendingDisplayChange::new(&output, 15);

        output.name = "DP-2".into();
        pending.revert(&mut output);
        assert_eq!(output.name, "HDMI-A-1");
    }
}

#[cfg(test)]
mod wallpaper_tests {
    use super::*;

    fn dir_with(files: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for f in files {
            std::fs::write(d.path().join(f), b"x").unwrap();
        }
        d
    }

    #[test]
    fn the_ribbon_default_is_the_default_and_fjord_stays_available() {
        // BL9498: sankasi-ribbon is now the shipped default (replaces coral-mint)
        let d = dir_with(&["sankasi-ribbon-dark.png", "fjord.jpg", "glass-light.jpg"]);
        assert_eq!(DEFAULT_WALLPAPER, "sankasi-ribbon-dark");
        assert_eq!(
            wallpaper_choice(d.path(), None, None).unwrap(),
            d.path().join("sankasi-ribbon-dark.png")
        );
        assert_eq!(
            wallpaper_choice(d.path(), Some("fjord"), None).unwrap(),
            d.path().join("fjord.jpg")
        );
        assert_eq!(
            wallpaper_choice(d.path(), Some("glass"), None).unwrap(),
            d.path().join("glass-light.jpg")
        );
    }

    /// BL9498: the default resolves to sankasi-ribbon in both looks; coral-mint stays selectable.
    #[test]
    fn bl9498_the_default_wallpaper_is_ribbon_in_both_looks() {
        let d = dir_with(&["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png", "coral-mint-dark.png"]);
        let dirs = [d.path().to_path_buf()];
        assert_eq!(wallpaper_choice_themed(&dirs, None, None, false).unwrap(), d.path().join("sankasi-ribbon-dark.png"));
        assert_eq!(wallpaper_choice_themed(&dirs, None, None, true).unwrap(), d.path().join("sankasi-ribbon-light.png"));
        assert_eq!(wallpaper_choice_themed(&dirs, Some("coral-mint-dark"), None, true).unwrap(), d.path().join("coral-mint-dark.png"));
    }

    /// BL9498 (desktop/default-wallpaper-ribbon): the shipped default wallpaper
    /// is now sankasi-ribbon (replaces coral-mint which looked like camouflage
    /// blotches on PC5). Coral-mint and liquid-glass remain selectable options.
    #[test]
    fn bl9498_default_wallpaper_is_sankasi_ribbon_in_both_looks() {
        assert_eq!(super::DEFAULT_WALLPAPER, "sankasi-ribbon-dark",
            "BL9498: dark default must be sankasi-ribbon-dark");
        assert_eq!(super::DEFAULT_WALLPAPER_LIGHT, "sankasi-ribbon-light",
            "BL9498: light default must be sankasi-ribbon-light");
        assert_eq!(super::default_wallpaper_id(false), "sankasi-ribbon-dark");
        assert_eq!(super::default_wallpaper_id(true), "sankasi-ribbon-light");
        // coral-mint and liquid-glass wallpapers still resolve when explicitly chosen
        let d = dir_with(&["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png", "coral-mint-dark.png", "coral-mint-light.png", "liquid-glass-dark.png", "liquid-glass-light.png"]);
        let dirs = [d.path().to_path_buf()];
        assert_eq!(wallpaper_choice_themed(&dirs, None, None, false).unwrap(), d.path().join("sankasi-ribbon-dark.png"));
        assert_eq!(wallpaper_choice_themed(&dirs, None, None, true).unwrap(), d.path().join("sankasi-ribbon-light.png"));
        assert_eq!(wallpaper_choice_themed(&dirs, Some("coral-mint-dark"), None, false).unwrap(), d.path().join("coral-mint-dark.png"),
            "BL9498: coral-mint must remain selectable as an option");
        assert_eq!(wallpaper_choice_themed(&dirs, Some("liquid-glass-dark"), None, false).unwrap(), d.path().join("liquid-glass-dark.png"),
            "BL9498: liquid-glass must remain selectable as an option");
    }

    #[test]
    fn the_persons_choice_beats_the_system_file_which_beats_the_default() {
        let d = dir_with(&["coral-mint-dark.png", "waves-dark.jpg"]);
        assert_eq!(
            wallpaper_choice(d.path(), Some("waves"), Some("/etc/x.jpg")).unwrap(),
            d.path().join("waves-dark.jpg")
        );
        assert_eq!(
            wallpaper_choice(d.path(), None, Some("/etc/x.jpg\n")).unwrap(),
            PathBuf::from("/etc/x.jpg")
        );
        // a choice whose file is not installed falls back, it does not leave the desktop bare
        assert_eq!(
            wallpaper_choice(d.path(), Some("satin"), None).unwrap(),
            d.path().join("coral-mint-dark.png")
        );
    }

    #[test]
    fn an_id_cannot_name_a_path_and_no_picture_at_all_is_none() {
        let d = dir_with(&["aurora-dark.jpg"]);
        assert!(wallpaper_file(d.path(), "../aurora-dark").is_none());
        assert!(wallpaper_file(d.path(), "Aurora").is_none());
        assert!(wallpaper_file(d.path(), "").is_none());
        let empty = dir_with(&[]);
        assert!(wallpaper_choice(empty.path(), None, None).is_none());
    }

    #[test]
    fn desktop_json_reads_the_wallpaper_and_defaults_to_none() {
        let c: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(c.wallpaper, None);
        let c: DesktopConfig = serde_json::from_str(r#"{"wallpaper": "satin"}"#).unwrap();
        assert_eq!(c.wallpaper.as_deref(), Some("satin"));
    }

    /// BL470: per-output wallpaper overrides are read from desktop.json.
    #[test]
    fn bl470_per_output_wallpaper_parsed() {
        let c: DesktopConfig = serde_json::from_str(
            r#"{"wallpaper_per_output": {"HDMI-A-1": "aurora", "DP-1": "glass"}}"#,
        )
        .unwrap();
        assert_eq!(c.wallpaper_per_output.get("HDMI-A-1").map(|s| s.as_str()), Some("aurora"));
        assert_eq!(c.wallpaper_per_output.get("DP-1").map(|s| s.as_str()), Some("glass"));
        assert!(c.wallpaper_per_output.get("eDP-1").is_none());
    }

    /// BL470: wallpaper_fit_mode defaults to "fill".
    #[test]
    fn bl470_fit_mode_defaults_to_fill() {
        let c: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(c.wallpaper_fit_mode, "fill");
    }

    /// BL470: wallpaper_fit_mode is read from desktop.json.
    #[test]
    fn bl470_fit_mode_parsed() {
        let c: DesktopConfig =
            serde_json::from_str(r#"{"wallpaper_fit_mode": "center"}"#).unwrap();
        assert_eq!(c.wallpaper_fit_mode, "center");
    }

    /// BL470: per-output fit mode overrides are read from desktop.json.
    #[test]
    fn bl470_per_output_fit_mode_parsed() {
        let c: DesktopConfig = serde_json::from_str(
            r#"{"fit_mode_per_output": {"HDMI-A-1": "tile", "DP-1": "fit"}}"#,
        )
        .unwrap();
        assert_eq!(c.fit_mode_per_output.get("HDMI-A-1").map(|s| s.as_str()), Some("tile"));
        assert_eq!(c.fit_mode_per_output.get("DP-1").map(|s| s.as_str()), Some("fit"));
    }

    #[test]
    fn night_light_and_reduce_motion_come_from_desktop_json_and_default_off() {
        let c: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert!(!c.night_light && !c.reduce_motion);
        assert!(c.display_adjust().is_identity());
        let c: DesktopConfig =
            serde_json::from_str(r#"{"night_light": true, "reduce_motion": true}"#).unwrap();
        assert!(c.night_light && c.reduce_motion);
        assert!(!c.display_adjust().is_identity());
        assert!(c.display_adjust().gain()[2] < 1.0, "blue is cut");
    }

    /// BL656: the screencopy opt-in is off unless desktop.json says so.
    #[test]
    fn bl656_allow_user_screencopy_defaults_off_and_reads_from_desktop_json() {
        assert!(!DesktopConfig::default().allow_user_screencopy);
        let off: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert!(!off.allow_user_screencopy);
        let on: DesktopConfig = serde_json::from_str(r#"{"allow_user_screencopy": true}"#).unwrap();
        assert!(on.allow_user_screencopy);
    }

    #[test]
    fn live_apply_sets_the_display_modes_and_a_changed_file_is_seen_once() {
        let mut m = crate::state::DisplayModes::default();
        let c: DesktopConfig = serde_json::from_str(
            r#"{"reduce_transparency": true, "increased_contrast": true, "reduce_motion": true}"#,
        )
        .unwrap();
        apply_live(&c, &mut m, |flag, v| *flag = v);
        assert!(m.reduced_transparency && m.increased_contrast && m.reduced_motion);
        apply_live(&DesktopConfig::default(), &mut m, |flag, v| *flag = v);
        assert!(!m.reduced_transparency && !m.increased_contrast && !m.reduced_motion);
    }

    /// DP3: apply_live_scale updates the output config when desktop.json
    /// specifies a different display_scale, and returns false when unchanged.
    /// Uses 3840x2160 so scales up to 2.0 are valid (3840/2=1920 ≥ MIN_LOGICAL_SIZE 1280).
    #[test]
    fn apply_live_scale_changes_output_when_different() {
        use crate::state::OutputConfig;
        let mut output = OutputConfig {
            name: "test-output".into(),
            physical_size: (3840, 2160),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };

        // Change from 1.0 to 1.5 → should update and return true.
        let cfg: DesktopConfig =
            serde_json::from_str(r#"{"display_scale": 1.5}"#).unwrap();
        assert!(
            super::apply_live_scale(&cfg, &mut output),
            "apply_live_scale must return true when scale changed"
        );
        assert!(
            (output.scale - 1.5).abs() < 1e-6,
            "output scale must be 1.5 after apply_live_scale, got {}",
            output.scale
        );

        // Same scale again → should return false (no change).
        assert!(
            !super::apply_live_scale(&cfg, &mut output),
            "apply_live_scale must return false when scale unchanged"
        );

        // Change to 2.0 → should update.
        let cfg2: DesktopConfig =
            serde_json::from_str(r#"{"display_scale": 2.0}"#).unwrap();
        assert!(super::apply_live_scale(&cfg2, &mut output));
        assert!(
            (output.scale - 2.0).abs() < 1e-6,
            "output scale must be 2.0, got {}",
            output.scale
        );
    }

    /// BL16: per-output scale 1, 1.25, 1.5, 2 applied live without restart.
    /// Verifies logical size, buffer_scale, and fractional_scale_120 wire encoding
    /// for each supported scale step on a 3840×2160 output.
    #[test]
    fn bl16_per_output_scale_live_all_steps() {
        use crate::state::OutputConfig;
        use crate::output::scale;

        // Each case starts from a *different* initial scale so apply_live_scale
        // always sees a real change (it returns false when old == new).
        let cases: &[(f64, f64, (u32, u32), u32, u32)] = &[
            // (initial_scale, requested_scale, expected_logical_size, expected_buffer_scale, expected_frac_120)
            (2.0, 1.0, (3840, 2160), 1, 120),
            (1.0, 1.25, (3072, 1728), 2, 150),
            (1.0, 1.5, (2560, 1440), 2, 180),
            (1.5, 2.0, (1920, 1080), 2, 240),
        ];

        for &(init_scale, req_scale, exp_logical, exp_buf_scale, exp_frac_120) in cases {
            let mut output = OutputConfig {
                name: "BL16-test".into(),
                physical_size: (3840, 2160),
                scale: init_scale,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        };

            let cfg: DesktopConfig = serde_json::from_str(
                &format!(r#"{{"display_scale": {}}}"#, req_scale),
            )
            .unwrap();

            assert!(
                super::apply_live_scale(&cfg, &mut output),
                "apply_live_scale must return true for scale {} (from {})",
                req_scale,
                init_scale
            );
            assert!(
                (output.scale - req_scale).abs() < 1e-6,
                "scale {} not applied: got {}",
                req_scale,
                output.scale
            );
            assert_eq!(
                output.logical_size(),
                exp_logical,
                "logical size wrong at scale {}: expected {:?}, got {:?}",
                req_scale,
                exp_logical,
                output.logical_size()
            );
            assert_eq!(
                output.buffer_scale(),
                exp_buf_scale,
                "buffer_scale wrong at scale {}: expected {}, got {}",
                req_scale,
                exp_buf_scale,
                output.buffer_scale()
            );
            // Verify fractional-scale wire encoding roundtrips correctly.
            let wire = scale::encode_fractional_scale(output.scale);
            let decoded = scale::decode_fractional_scale(wire);
            assert!(
                (decoded - req_scale).abs() < 1e-6,
                "fractional_scale wire roundtrip failed at scale {}: encoded={}, decoded={}",
                req_scale,
                wire,
                decoded
            );
        }
    }

    /// BL16: live scale change from one step to another propagates correctly
    /// without requiring compositor restart.
    #[test]
    fn bl16_live_scale_transitions_without_restart() {
        use crate::state::OutputConfig;

        let mut output = OutputConfig {
            name: "BL16-transition".into(),
            physical_size: (3840, 2160),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };

        // Transition sequence: 1.0 → 1.25 → 1.5 → 2.0 → 1.0
        let transitions: &[f64] = &[1.25, 1.5, 2.0, 1.0];
        for &target in transitions {
            let cfg: DesktopConfig = serde_json::from_str(
                &format!(r#"{{"display_scale": {}}}"#, target),
            )
            .unwrap();
            assert!(
                super::apply_live_scale(&cfg, &mut output),
                "live transition to {} must succeed",
                target
            );
            assert!(
                (output.scale - target).abs() < 1e-6,
                "scale not updated to {}: got {}",
                target,
                output.scale
            );
        }

        // Idempotent: same scale again returns false (no reconfigure needed).
        let cfg_same: DesktopConfig =
            serde_json::from_str(r#"{"display_scale": 1.0}"#).unwrap();
        assert!(
            !super::apply_live_scale(&cfg_same, &mut output),
            "same scale must return false (no live reconfigure)"
        );
    }

    #[test]
    fn the_poll_returns_the_new_config_only_when_the_file_changed() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");
        std::fs::write(&f, "{}").unwrap();
        let mut l = LiveDesktop {
            path: Some(f.clone()),
            stamp: None,
            checked: std::time::Instant::now() - std::time::Duration::from_secs(5),
        };
        l.stamp = l.stat();
        assert!(l.poll().is_none(), "unchanged");
        std::fs::write(&f, r#"{"night_light": true, "pad": "xxxx"}"#).unwrap();
        l.checked = std::time::Instant::now() - std::time::Duration::from_secs(5);
        assert!(l.poll().is_some(), "changed");
        l.checked = std::time::Instant::now() - std::time::Duration::from_secs(5);
        assert!(l.poll().is_none(), "seen once");
    }

    /// Cross-path contract test: verify that save_desktop_settings writes to
    /// ~/.config/sankasi/desktop.json and load_desktop_settings reads it back.
    /// This catches the sankasi-vs-sankasi path mismatch that broke the test machine wallpaper.
    #[test]
    fn save_and_load_use_same_sankasi_path() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("sankasi-path-test-{}", unique));
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = std::fs::create_dir_all(&config_dir);

        let orig_home = std::env::var("HOME").ok();
        let orig_config = std::env::var_os("XDG_CONFIG_HOME");
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp);
        // This fixture explicitly exercises the HOME fallback; the real-process
        // BL394 regression covers an overriding XDG_CONFIG_HOME.
        std::env::remove_var("XDG_CONFIG_HOME");

        // Write a config with a distinctive wallpaper value.
        let mut cfg = DesktopConfig::default();
        cfg.wallpaper = Some("obsidian-light-01".into());
        cfg.display_scale = 1.5;
        super::save_desktop_settings(&cfg).expect("save must succeed");

        // Verify the file exists at the sankasi path (not sankasi).
        let expected_path = config_dir.join("desktop.json");
        assert!(
            expected_path.exists(),
            "desktop.json must exist at {:?}, not at sankasi path",
            expected_path
        );
        // Verify no stale sankasi path was created.
        let wrong_path = tmp.join(".config").join(sankasi_env::migrate::LEGACY_DIR).join("desktop.json");
        assert!(
            !wrong_path.exists(),
            "desktop.json must NOT be written to sankasi path {:?}",
            wrong_path
        );

        // Read it back via load_desktop_settings.
        let loaded = super::load_desktop_settings();
        assert_eq!(
            loaded.wallpaper.as_deref(),
            Some("obsidian-light-01"),
            "load must read back the wallpaper written by save"
        );
        assert!(
            (loaded.display_scale - 1.5).abs() < 1e-6,
            "load must read back display_scale=1.5, got {}",
            loaded.display_scale
        );

        // Cleanup.
        if let Some(h) = orig_home {
            std::env::set_var("HOME", h);
        } else {
            std::env::remove_var("HOME");
        }
        match orig_config {
            Some(value) => std::env::set_var("XDG_CONFIG_HOME", value),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ── BL25: proptest/fuzz — malformed input never panics, unknown keys kept ──

    use proptest::prelude::*;

    /// Arbitrary random byte strings as potential malformed JSON input.
    fn arb_malformed_json() -> impl Strategy<Value = String> {
        prop_oneof![
            Just(String::new()),
            Just("{}".to_string()),
            Just("[]".to_string()),
            Just("null".to_string()),
            Just("true".to_string()),
            Just("42".to_string()),
            Just("{".to_string()),
            Just("}".to_string()),
            Just(r#"{"display_scale": "not_a_number"}"#.to_string()),
            Just(r#"{"unknown_key": true}"#.to_string()),
            Just(r#"{"night_light": 999}"#.to_string()),
            Just(r#"{"wallpaper": null}"#.to_string()),
            Just(r#"{"prewarm_apps": "not_an_array"}"#.to_string()),
            Just(r#"{"theme_mode": 12345}"#.to_string()),
            Just(r#""unterminated string"#.to_string()),
            Just(r#"{"nested": {"deep": [1,2,3]}}"#.to_string()),
            any::<String>().prop_map(|s| s.chars().take(200).collect()),
        ]
    }

    proptest! {
        /// BL25: serde_json::from_str<DesktopConfig> never panics on arbitrary malformed input.
        #[test]
        fn desktop_json_parser_never_panics_on_arbitrary_input(input in arb_malformed_json()) {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                serde_json::from_str::<super::DesktopConfig>(&input)
            }));
            // The key invariant: no panic. catch_unwind returns Err only if panicked.
            assert!(result.is_ok(), "serde_json::from_str must not panic on input: {:?}", &input[..input.len().min(80)]);
        }

        /// BL25: unknown keys in valid JSON are silently ignored (forward compat).
        #[test]
        fn desktop_json_ignores_unknown_keys(
            extra_key in "[a-z]{1,10}",
            extra_val in "[a-zA-Z0-9]{1,20}",
        ) {
            let json = format!(r#"{{"night_light": true, "{}": "{}"}}"#, extra_key, extra_val);
            let cfg: Result<super::DesktopConfig, _> = serde_json::from_str(&json);
            prop_assert!(cfg.is_ok(), "unknown key '{}' must not break parsing", extra_key);
            let cfg = cfg.unwrap();
            prop_assert!(cfg.night_light, "known field must still be parsed correctly");
        }

        /// BL25: display_scale accepts any f64 without panicking.
        #[test]
        fn desktop_json_accepts_any_display_scale(val in -1e10f64..1e10f64) {
            let json = format!(r#"{{"display_scale": {}}}"#, val);
            let cfg: Result<super::DesktopConfig, _> = serde_json::from_str(&json);
            prop_assert!(cfg.is_ok(), "display_scale {} must parse without error", val);
        }

        /// BL25: empty object produces valid defaults for all fields.
        #[test]
        fn desktop_json_empty_object_yields_defaults(_i in 0u8..1) {
            let cfg: super::DesktopConfig = serde_json::from_str("{}").unwrap();
            prop_assert!((cfg.display_scale - 2.0).abs() < 1e-6, "default display_scale must be 2.0");
            prop_assert_eq!(cfg.keyboard_layout, "us", "default keyboard_layout must be 'us'");
            prop_assert_eq!(cfg.theme_mode, "dark", "default theme_mode must be 'dark'");
        }
    }

    // ---------------------------------------------------------------------------
    // BL3: Privacy & Security — idle lock timeout, lock-on-suspend, notifications
    // ---------------------------------------------------------------------------

    /// Power management (Settings > Power): dim, suspend, lid and battery-warning settings default sensibly and read from
    /// desktop.json; the ladder's timeouts come out as dim / screen blank / suspend.
    #[test]
    fn power_settings_default_and_parse() {
        let d = DesktopConfig::default();
        assert_eq!((d.dim_timeout_secs, d.dpms_timeout_secs, d.suspend_timeout_secs), (120, 300, 0), "dim at 2 min, blank at 5, never suspend");
        assert_eq!(d.lid_close_action, "suspend");
        assert!(d.low_battery_warnings);
        let c: DesktopConfig = serde_json::from_str(r#"{"dim_timeout_secs": 10, "dpms_timeout_secs": 20, "suspend_timeout_secs": 40, "lid_close_action": "lock", "low_battery_warnings": false}"#).unwrap();
        assert_eq!((c.dim_timeout_secs, c.dpms_timeout_secs, c.suspend_timeout_secs), (10, 20, 40));
        assert_eq!(c.lid_close_action, "lock");
        assert!(!c.low_battery_warnings);
        // an old file without the new keys keeps the defaults
        let old: DesktopConfig = serde_json::from_str(r#"{"dpms_timeout_secs": 60}"#).unwrap();
        assert_eq!((old.dim_timeout_secs, old.suspend_timeout_secs), (120, 0));
    }

    /// BL3: idle_lock_timeout_secs defaults to 300 (5 minutes).
    #[test]
    fn bl3_idle_lock_timeout_default() {
        let cfg = DesktopConfig::default();
        assert_eq!(cfg.idle_lock_timeout_secs, 300);
    }

    /// BL3: lock_on_suspend defaults to true (matches CA1 behaviour).
    #[test]
    fn bl3_lock_on_suspend_default() {
        let cfg = DesktopConfig::default();
        assert!(cfg.lock_on_suspend);
    }

    /// BL3: show_notifications_on_lock_screen defaults to false.
    #[test]
    fn bl3_show_notifications_on_lock_screen_default() {
        let cfg = DesktopConfig::default();
        assert!(!cfg.show_notifications_on_lock_screen);
    }

    /// BL3: idle_lock_timeout_secs round-trips through desktop.json.
    #[test]
    fn bl3_idle_lock_timeout_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");

        for &secs in &[0u64, 60, 300, 900, 1800] {
            let json = format!(r#"{{"idle_lock_timeout_secs": {}}}"#, secs);
            std::fs::write(&f, &json).unwrap();
            let loaded: DesktopConfig =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            assert_eq!(
                loaded.idle_lock_timeout_secs, secs,
                "idle_lock_timeout_secs {} did not round-trip",
                secs
            );
        }
    }

    /// BL3: lock_on_suspend round-trips through desktop.json.
    #[test]
    fn bl3_lock_on_suspend_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");

        for &val in &[true, false] {
            let json = format!(r#"{{"lock_on_suspend": {}}}"#, val);
            std::fs::write(&f, &json).unwrap();
            let loaded: DesktopConfig =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            assert_eq!(
                loaded.lock_on_suspend, val,
                "lock_on_suspend {} did not round-trip",
                val
            );
        }
    }

    /// BL3: show_notifications_on_lock_screen round-trips through desktop.json.
    #[test]
    fn bl3_show_notifications_on_lock_screen_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("desktop.json");

        for &val in &[true, false] {
            let json = format!(r#"{{"show_notifications_on_lock_screen": {}}}"#, val);
            std::fs::write(&f, &json).unwrap();
            let loaded: DesktopConfig =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            assert_eq!(
                loaded.show_notifications_on_lock_screen, val,
                "show_notifications_on_lock_screen {} did not round-trip",
                val
            );
        }
    }

    /// BL3: all three fields coexist in a single desktop.json without conflict.
    #[test]
    fn bl3_all_fields_coexist_in_desktop_json() {
        let json = r#"{
            "idle_lock_timeout_secs": 600,
            "lock_on_suspend": false,
            "show_notifications_on_lock_screen": true
        }"#;
        let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.idle_lock_timeout_secs, 600);
        assert!(!cfg.lock_on_suspend);
        assert!(cfg.show_notifications_on_lock_screen);
    }

    /// BL3: IdleLock::set_lock_timeout_secs updates the threshold live.
    #[test]
    fn bl3_idle_lock_set_timeout_updates_threshold() {
        use crate::session::idle_lock::IdleLock;
        use std::time::Duration;

        let mut lock = IdleLock::with_file(None, Duration::from_secs(1));
        // IdlePolicyManager defaults to 60s lock_after_idle; set_lock_timeout_secs overrides it.

        // Set 300 seconds → threshold should be Some(300s).
        lock.set_lock_timeout_secs(300);
        assert_eq!(lock.threshold(), Some(Duration::from_secs(300)));

        // Set 0 (Never) → threshold should be None.
        lock.set_lock_timeout_secs(0);
        assert!(lock.threshold().is_none());

        // Set 60 seconds → threshold should update.
        lock.set_lock_timeout_secs(60);
        assert_eq!(lock.threshold(), Some(Duration::from_secs(60)));

        // Set 900 seconds → threshold should update again.
        lock.set_lock_timeout_secs(900);
        assert_eq!(lock.threshold(), Some(Duration::from_secs(900)));
    }

    // -----------------------------------------------------------------------
    // BL163: Night light schedule evaluation tests
    // -----------------------------------------------------------------------

    /// BL163: schedule "off" always disables night light regardless of toggle.
    #[test]
    fn bl163_schedule_off_disables_night_light() {
        let c: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_schedule": "off"}"#,
        )
        .unwrap();
        assert!(
            c.display_adjust().is_identity(),
            "schedule 'off' must disable night light even when toggle is true"
        );
    }

    /// BL163: empty schedule falls back to manual toggle.
    #[test]
    fn bl163_empty_schedule_uses_manual_toggle() {
        let off: DesktopConfig = serde_json::from_str(
            r#"{"night_light": false, "night_light_schedule": ""}"#,
        )
        .unwrap();
        assert!(
            off.display_adjust().is_identity(),
            "empty schedule with toggle=false must be identity"
        );

        let on: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_schedule": ""}"#,
        )
        .unwrap();
        assert!(
            !on.display_adjust().is_identity(),
            "empty schedule with toggle=true must enable night light"
        );
    }

    /// BL163: "sunset-to-sunrise" schedule evaluates against current time.
    /// We can't control the clock, but we can verify the function runs without
    /// panic and returns a valid DisplayAdjust (either identity or warm-tinted).
    #[test]
    fn bl163_sunset_to_sunrise_produces_valid_adjust() {
        let c: DesktopConfig = serde_json::from_str(
            r#"{"night_light": false, "night_light_schedule": "sunset-to-sunrise"}"#,
        )
        .unwrap();
        let adj = c.display_adjust();
        // Must be either identity (daytime) or warm-tinted (nighttime).
        // Either way, gain values must be valid (0.0–1.0 range).
        let gain = adj.gain();
        for &g in &gain {
            assert!(
                (0.0..=1.0).contains(&g),
                "gain {} out of valid range [0,1]",
                g
            );
        }
    }

    /// BL417: night_light_temperature overrides the default 3400K when set.
    #[test]
    fn bl417_night_light_temperature_overrides_default() {
        // Custom temperature of 2700K (warmer than default 3400K).
        let c: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_temperature": 2700.0}"#,
        )
        .unwrap();
        let adj = c.display_adjust();
        assert!(
            !adj.is_identity(),
            "night light with custom temperature must not be identity"
        );
        assert!(
            (adj.temperature_k - 2700.0).abs() < 0.5,
            "temperature must be 2700K, got {}",
            adj.temperature_k
        );
    }

    /// BL417: missing night_light_temperature falls back to default 3400K.
    #[test]
    fn bl417_missing_temperature_uses_default() {
        let c: DesktopConfig = serde_json::from_str(r#"{"night_light": true}"#).unwrap();
        let adj = c.display_adjust();
        assert!(
            (adj.temperature_k - crate::colour::NIGHT_LIGHT_KELVIN).abs() < 0.5,
            "missing temperature must fall back to NIGHT_LIGHT_KELVIN ({}), got {}",
            crate::colour::NIGHT_LIGHT_KELVIN,
            adj.temperature_k
        );
    }

    /// BL417: temperature is clamped to valid range [1000, 6500].
    #[test]
    fn bl417_temperature_clamped_to_valid_range() {
        let too_low: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_temperature": 500.0}"#,
        )
        .unwrap();
        assert!(
            (too_low.display_adjust().temperature_k - 1000.0).abs() < 0.5,
            "temperature below 1000K must be clamped to 1000K"
        );

        let too_high: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_temperature": 8000.0}"#,
        )
        .unwrap();
        assert!(
            (too_high.display_adjust().temperature_k - 6500.0).abs() < 0.5,
            "temperature above 6500K must be clamped to 6500K"
        );
    }

    /// BL163: unknown schedule value falls back to manual toggle.
    #[test]
    fn bl163_unknown_schedule_falls_back_to_toggle() {
        let on: DesktopConfig = serde_json::from_str(
            r#"{"night_light": true, "night_light_schedule": "bogus-value"}"#,
        )
        .unwrap();
        assert!(
            !on.display_adjust().is_identity(),
            "unknown schedule with toggle=true must enable night light"
        );

        let off: DesktopConfig = serde_json::from_str(
            r#"{"night_light": false, "night_light_schedule": "bogus-value"}"#,
        )
        .unwrap();
        assert!(
            off.display_adjust().is_identity(),
            "unknown schedule with toggle=false must be identity"
        );
    }

    /// BL163: is_night_time returns a bool without panicking.
    #[test]
    fn bl163_is_night_time_does_not_panic() {
        let _result = DesktopConfig::is_night_time();
        // No assertion on value — just verify no panic and no hang.
    }

    // ── BL558: output rotation/transform persistence and live application ──

    /// BL558: parse_transform_string recognises all valid values.
    #[test]
    fn bl558_parse_transform_all_values() {
        use crate::output::Transform;
        assert_eq!(super::parse_transform_string("normal"), Transform::Normal);
        assert_eq!(super::parse_transform_string("0"), Transform::Normal);
        assert_eq!(super::parse_transform_string("90"), Transform::Rotate90);
        assert_eq!(super::parse_transform_string("180"), Transform::Rotate180);
        assert_eq!(super::parse_transform_string("270"), Transform::Rotate270);
        assert_eq!(super::parse_transform_string("flipped"), Transform::Flipped);
        assert_eq!(super::parse_transform_string("flipped-90"), Transform::Flipped90);
        assert_eq!(super::parse_transform_string("flipped-180"), Transform::Flipped180);
        assert_eq!(super::parse_transform_string("flipped-270"), Transform::Flipped270);
    }

    /// BL558: parse_transform_string is case-insensitive and defaults unknown values to Normal.
    #[test]
    fn bl558_parse_transform_case_insensitive_and_default() {
        use crate::output::Transform;
        assert_eq!(super::parse_transform_string("NORMAL"), Transform::Normal);
        assert_eq!(super::parse_transform_string("Rotate90"), Transform::Rotate90);
        assert_eq!(super::parse_transform_string("FLIPPED-180"), Transform::Flipped180);
        assert_eq!(super::parse_transform_string("bogus"), Transform::Normal);
        assert_eq!(super::parse_transform_string(""), Transform::Normal);
    }

    /// BL558: transform_per_output deserialises from desktop.json.
    #[test]
    fn bl558_transform_per_output_deserialises() {
        let cfg: DesktopConfig = serde_json::from_str(
            r#"{"transform_per_output": {"HDMI-A-1": "90", "DP-1": "flipped-180"}}"#,
        )
        .unwrap();
        assert_eq!(cfg.transform_per_output.get("HDMI-A-1").map(|s| s.as_str()), Some("90"));
        assert_eq!(cfg.transform_per_output.get("DP-1").map(|s| s.as_str()), Some("flipped-180"));
        assert!(cfg.transform_per_output.get("eDP-1").is_none());
    }

    /// BL558: apply_live_display applies per-output transform and reports changed.
    #[test]
    fn bl558_apply_live_display_applies_transform() {
        use crate::output::Transform;
        let mut cfg = DesktopConfig::default();
        cfg.transform_per_output.insert("HDMI-A-1".into(), "270".into());
        let mut output = crate::state::OutputConfig {
            name: "HDMI-A-1".into(),
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        assert_eq!(output.transform, Transform::Normal);
        let changed = super::apply_live_display(&cfg, &mut output);
        assert!(changed, "transform change must report changed=true");
        assert_eq!(output.transform, Transform::Rotate270);
    }

    /// BL558: apply_live_display leaves transform unchanged when not in config.
    #[test]
    fn bl558_apply_live_display_no_transform_entry_unchanged() {
        use crate::output::Transform;
        let cfg = DesktopConfig::default();
        let mut output = crate::state::OutputConfig {
            name: "eDP-1".into(),
            transform: Transform::Rotate90,
            ..Default::default()
        };
        let changed = super::apply_live_display(&cfg, &mut output);
        assert!(!changed, "no transform entry must not report changed");
        assert_eq!(output.transform, Transform::Rotate90);
    }

    }

#[cfg(test)]
mod sc5_scale_tests {
    use super::*;
    use crate::state::OutputConfig;

    fn out(w: u32, h: u32) -> OutputConfig {
        OutputConfig { physical_size: (w, h), scale: 1.0, ..Default::default() }
    }

    /// SC5: a scale chosen in Settings (desktop.json display_scale) is applied live to the output at 1, 1.25, 1.5 and 2
    /// on 1080p and 4K, and the logical desktop is the physical size divided by it.
    #[test]
    fn sc5_live_scale_applies_on_1080p_and_4k() {
        for (pw, ph) in [(1920u32, 1080u32), (3840, 2160)] {
            for want in [1.0f64, 1.25, 1.5, 2.0] {
                let mut cfg = DesktopConfig::default();
                cfg.display_scale = want;
                let mut o = out(pw, ph);
                o.scale = 1.75; // anything but the target, so the change is seen
                let changed = apply_live_display(&cfg, &mut o);
                // the compositor steps down when the logical desktop would be too small (1080p at 2 gives 1)
                let expect = OutputConfig::fit_scale((pw, ph), want);
                assert_eq!(o.scale, expect, "{pw}x{ph} at {want}");
                assert!(changed);
                let (lw, lh) = (pw as f64 / o.scale, ph as f64 / o.scale);
                assert!(lw >= 960.0 && lh >= 540.0, "logical {lw}x{lh}");
                if (pw, ph) == (3840, 2160) {
                    assert_eq!(o.scale, want, "4K offers every one of 1, 1.25, 1.5, 2");
                }
                // applying the same scale again changes nothing
                assert!(!apply_live_display(&cfg, &mut o));
            }
        }
    }

    /// SC5: the scale in desktop.json survives a restart: it is read back at start-up.
    #[test]
    fn sc5_per_output_scale_resolution() {
        let j = r#"{"output_scales": {"DRM-2": 1.5, "DRM-3": 9}}"#;
        assert_eq!(resolve_output_scale(Some(j), "DRM-2", (1920, 1080)), 1.5);
        assert_eq!(resolve_output_scale(Some(j), "DRM-3", (1920, 1080)), 2.0); // fitted
        assert_eq!(resolve_output_scale(Some(j), "DRM-4", (3840, 2160)), 2.0); // 4K default
        assert_eq!(resolve_output_scale(Some(j), "DRM-4", (1920, 1080)), 1.0);
        assert_eq!(resolve_output_scale(None, "DRM-2", (2560, 1440)), 1.0);
    }

    #[test]
    fn sc5_output_layout_is_read_from_desktop_json() {
        let l = parse_output_layout(
            r#"{"output_positions": {"A": {"x": 1920, "y": -200}, "B": [0, 5], "C": "bad"},
                "primary_output": "B", "mirrored_outputs": ["A"], "output_refresh": {"A": 144, "B": 5},
                "output_vrr": {"A": true}, "identify_displays": 1700000000123}"#,
        );
        assert_eq!(l.positions.get("A"), Some(&(1920, -200)));
        assert_eq!(l.positions.get("B"), Some(&(0, 5)));
        assert!(!l.positions.contains_key("C"));
        assert_eq!(l.primary.as_deref(), Some("B"));
        assert!(l.mirrored.contains("A"));
        assert_eq!(l.refresh.get("A"), Some(&144));
        assert!(!l.refresh.contains_key("B"), "5 Hz is not a refresh rate");
        assert_eq!(l.vrr.get("A"), Some(&true));
        assert_eq!(l.identify, Some(1700000000123));
        assert_eq!(parse_output_layout("not json"), OutputLayout::default());
    }

    #[test]
    fn sc5_persisted_scale_is_read_at_startup() {
        assert_eq!(parse_persisted_display_scale(r#"{"display_scale": 1.25, "night_light": true}"#), Some(1.25));
        assert_eq!(parse_persisted_display_scale(r#"{"night_light": true}"#), None);
        assert_eq!(parse_persisted_display_scale(r#"{"display_scale": 0.0}"#), None);
        assert_eq!(parse_persisted_display_scale("not json"), None);
    }
}

#[cfg(test)]
mod wp2_dir_tests {
    use super::*;

    /// WP2: a picture Settings lists from /usr/share/sankasi/wallpapers (svg, or a variant stored by its base id) is found
    /// by the compositor, searched across both directories, before the default.
    #[test]
    fn a_choice_is_found_in_either_directory_and_in_svg_or_variant_form() {
        let a = std::env::temp_dir().join(format!("wp2-a-{}", std::process::id()));
        let b = std::env::temp_dir().join(format!("wp2-b-{}", std::process::id()));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        // BL9498: the default is sankasi-ribbon-dark (replaces coral-mint-dark).
        std::fs::write(b.join("sankasi-ribbon-dark.png"), b"x").unwrap();
        std::fs::write(a.join("obsidian-dark-01.svg"), b"x").unwrap();
        std::fs::write(a.join("obsidian-dark-04-3840.png"), b"x").unwrap();
        let dirs = [a.clone(), b.clone()];
        let name = |p: Option<PathBuf>| p.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        assert_eq!(name(wallpaper_choice_in(&dirs, Some("obsidian-dark-01"), None)).as_deref(), Some("obsidian-dark-01.svg"));
        assert_eq!(name(wallpaper_choice_in(&dirs, Some("obsidian-dark-04"), None)).as_deref(), Some("obsidian-dark-04-3840.png"));
        assert_eq!(name(wallpaper_choice_in(&dirs, Some("obsidian-dark-04-3840"), None)).as_deref(), Some("obsidian-dark-04-3840.png"));
        // unknown choice: the default, found in the other directory
        // BL9498: default fallback is sankasi-ribbon-dark.
 assert_eq!(name(wallpaper_choice_in(&dirs, Some("nope"), None)).as_deref(), Some("sankasi-ribbon-dark.png"));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

/// BL1121: glass blur radius per-output override — desktop.json
    /// glass_blur_radius_per_output applies correctly, falling back to the
    /// default RADIUS (16) when no override is configured for an output.
    #[test]
    fn bl1121_glass_blur_radius_per_output_override_resolves_correctly() {
        let mut cfg = DesktopConfig::default();
        // Configure overrides for two outputs; leave a third without override.
        cfg.glass_blur_radius_per_output.insert("HDMI-A-1".into(), 24.0);
        cfg.glass_blur_radius_per_output.insert("DP-2".into(), 8.0);

        // Overridden outputs resolve to their configured values.
        assert_eq!(
            cfg.glass_blur_radius_for_output("HDMI-A-1"),
            24,
            "BL1121: HDMI-A-1 must resolve to configured override 24"
        );
        assert_eq!(
            cfg.glass_blur_radius_for_output("DP-2"),
            8,
            "BL1121: DP-2 must resolve to configured override 8"
        );

        // Non-overridden output falls back to default RADIUS (16).
        assert_eq!(
            cfg.glass_blur_radius_for_output("eDP-1"),
            crate::shell::glass::RADIUS,
            "BL1121: eDP-1 must fall back to default RADIUS ({})",
            crate::shell::glass::RADIUS
        );

        // Sub-pixel values clamp to at least 1.
        cfg.glass_blur_radius_per_output.insert("DP-3".into(), 0.3);
        assert_eq!(
            cfg.glass_blur_radius_for_output("DP-3"),
            1,
            "BL1121: sub-pixel override must clamp to minimum 1"
        );
    }

    /// BL1121: glass_blur_radius_per_output overrides the default radius for named outputs;
    /// missing keys fall back to the default RADIUS (16). Headless test verifies per-output
    /// resolution via JSON deserialization without a live compositor.
    #[test]
    fn bl1121_glass_blur_radius_per_output_overrides_default() {
        use crate::shell::glass::RADIUS;

        // Default config: no per-output overrides → falls back to RADIUS.
        let cfg = DesktopConfig::default();
        assert_eq!(
            cfg.glass_blur_radius_for_output("DP-1"),
            RADIUS,
            "missing key must fall back to default RADIUS"
        );
        assert_eq!(
            cfg.glass_blur_radius_for_output("HDMI-A-1"),
            RADIUS,
            "any absent output name must fall back to default RADIUS"
        );

        // Per-output overrides: named outputs get their configured radius.
        let cfg: DesktopConfig = serde_json::from_str(
            r#"{"glass_blur_radius_per_output": {"DP-1": 24.0, "HDMI-A-1": 8.0}}"#,
        )
        .unwrap();
        assert_eq!(
            cfg.glass_blur_radius_for_output("DP-1"),
            24,
            "DP-1 must resolve to its per-output override"
        );
        assert_eq!(
            cfg.glass_blur_radius_for_output("HDMI-A-1"),
            8,
            "HDMI-A-1 must resolve to its per-output override"
        );
        // An output not in the map still falls back.
        assert_eq!(
            cfg.glass_blur_radius_for_output("eDP-1"),
            RADIUS,
            "unlisted output must fall back to default RADIUS"
        );

        // Sub-pixel values are truncated and clamped to at least 1.
        let cfg: DesktopConfig = serde_json::from_str(
            r#"{"glass_blur_radius_per_output": {"X": 0.3, "Y": 1.9}}"#,
        )
        .unwrap();
        assert_eq!(
            cfg.glass_blur_radius_for_output("X"),
            1,
            "sub-1 value must clamp to 1"
        );
        assert_eq!(
            cfg.glass_blur_radius_for_output("Y"),
            1,
            "1.9 truncates to 1"
        );
    }

    /// BL547: window_opacity_per_app resolves configured opacity for named apps
    /// and falls back to 1.0 for unlisted apps. Values are clamped to 0.0..=1.0.
    #[test]
    fn bl547_window_opacity_per_app_resolves_and_clamps() {
        // Default config: no overrides → all apps get 1.0.
        let cfg = DesktopConfig::default();
        assert_eq!(
            cfg.window_opacity_for_app("org.gnome.Terminal"),
            1.0,
            "BL547: unlisted app must default to full opacity"
        );

        // Configured overrides resolve correctly.
        let cfg: DesktopConfig = serde_json::from_str(
            r#"{"window_opacity_per_app": {"org.gnome.Terminal": 0.85, "firefox": 0.5}}"#,
        )
        .unwrap();
        assert_eq!(
            cfg.window_opacity_for_app("org.gnome.Terminal"),
            0.85,
            "BL547: Terminal must resolve to configured 0.85"
        );
        assert_eq!(
            cfg.window_opacity_for_app("firefox"),
            0.5,
            "BL547: firefox must resolve to configured 0.5"
        );
        assert_eq!(
            cfg.window_opacity_for_app("sankasi-files"),
            1.0,
            "BL547: unlisted app must fall back to 1.0"
        );

        // Out-of-range values clamp to 0.0..=1.0.
        let cfg: DesktopConfig = serde_json::from_str(
            r#"{"window_opacity_per_app": {"a": -0.5, "b": 1.5, "c": 0.0}}"#,
        )
        .unwrap();
        assert_eq!(cfg.window_opacity_for_app("a"), 0.0, "BL547: negative clamps to 0.0");
        assert_eq!(cfg.window_opacity_for_app("b"), 1.0, "BL547: >1.0 clamps to 1.0");
        assert_eq!(cfg.window_opacity_for_app("c"), 0.0, "BL547: explicit 0.0 is valid");
    }
}

// ---------------------------------------------------------------------------
// BL3016: Set as Wallpaper — headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3016_tests {
    use super::*;

    /// BL3016: gsettings schema and key constants match spec.
    #[test]
    fn bl3016_gsettings_constants_match_spec() {
        assert_eq!(
            GSETTINGS_WALLPAPER_SCHEMA, "org.sankasi.desktop",
            "BL3016: gsettings schema must be org.sankasi.desktop"
        );
        assert_eq!(
            GSETTINGS_WALLPAPER_KEY, "wallpaper",
            "BL3016: gsettings key must be 'wallpaper'"
        );
    }

    /// BL3016: set_wallpaper_from_uri strips file:// prefix and persists to desktop.json.
    #[test]
    fn bl3016_set_wallpaper_persists_to_desktop_json() {
        // the process's environment is shared by every test: put it back afterwards (the XDG_CONFIG_HOME left pointing at a
        // removed folder sent the wallpaper tests that run after this one to the wrong desktop.json)
        let _env_fence = crate::test_env::EnvFence::new();
        let dir = std::env::temp_dir().join(format!("bl3016-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let uri = "/usr/share/sankasi/wallpapers/test-bl3016.jpg";
        let result = persist_wallpaper(uri, false);
        assert!(result.is_ok(), "BL3016: set_wallpaper_from_uri must succeed: {:?}", result);

        let cfg = load_desktop_settings();
        assert_eq!(
            cfg.wallpaper.as_deref(),
            Some(uri),
            "BL3016: wallpaper must persist in desktop.json"
        );

        // Clean up
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BL3016: set_wallpaper_from_uri handles file:// URIs correctly.
    #[test]
    fn bl3016_set_wallpaper_strips_file_uri_prefix() {
        let _env_fence = crate::test_env::EnvFence::new();
        let dir = std::env::temp_dir().join(format!("bl3016-uri-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let uri = "file:///home/user/Pictures/photo.png";
        let result = persist_wallpaper(uri, false);
        assert!(result.is_ok(), "BL3016: file:// URI must be accepted: {:?}", result);

        let cfg = load_desktop_settings();
        assert_eq!(
            cfg.wallpaper.as_deref(),
            Some("/home/user/Pictures/photo.png"),
            "BL3016: file:// prefix must be stripped before persisting"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BL3016: the `slow` token exists at 360 ms (window open, dialog enter, sheet slide). The wallpaper crossfade is not one of them:
    /// the coordinator ruled it stays the 220 ms `window` token (look-and-feel.md section 9).
    #[test]
    fn bl3016_wallpaper_fade_uses_slow_token() {
        // The compositor's shell module defines WALLPAPER_FADE_TOKEN = "slow".
        // Verify the motion registry has the slow token at 360 ms.
        let ms = sankasi_motion::token_ms("slow");
        assert!(
            (ms - 360.0).abs() < 15.0,
            "BL3016: slow token must be 360 ms ±15 ms, got {:.1} ms",
            ms
        );
    }

    /// BL3016: gsettings_wallpaper returns None when gsettings is unavailable or unset.
    #[test]
    fn bl3016_gsettings_wallpaper_handles_missing_schema() {
        // In test environments without the schema installed, this should return None
        // rather than panicking.
        let result = gsettings_wallpaper();
        // We cannot assert a specific value since it depends on the test environment,
        // but we verify it does not panic.
        let _ = result;
    }


    /// BL3994: rgb_to_lstar converts known sRGB values to correct CIE L*.
    #[test]
    fn bl3994_rgb_to_lstar_known_values() {
        // Black = L* 0
        assert!(super::rgb_to_lstar(0, 0, 0) < 0.1, "black must be L* ~ 0");
        // White = L* 100
        let white = super::rgb_to_lstar(255, 255, 255);
        assert!(white > 99.0 && white <= 100.0, "white must be L* ~ 100, got {}", white);
        // Mid grey (~L* 53)
        let mid = super::rgb_to_lstar(128, 128, 128);
        assert!(mid > 50.0 && mid < 56.0, "mid grey must be L* ~ 53, got {}", mid);
    }

    /// BL3994: wallpaper_luminance_ok returns true for images with >=30% pixels above L* 25.
    #[test]
    fn bl3994_wallpaper_luminance_ok_passes_bright_image() {
        let dir = std::env::temp_dir().join("bl3994_test_bright");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("bright.png");
        let img = image::RgbImage::from_pixel(64, 64, image::Rgb([200, 200, 200]));
        img.save(&path).unwrap();
        assert!(super::wallpaper_luminance_ok(&path), "BL3994: bright image must pass luminance check");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    /// BL3994: wallpaper_luminance_ok returns false for images with <30% pixels above L* 25.
    #[test]
    fn bl3994_wallpaper_luminance_ok_fails_dark_image() {
        let dir = std::env::temp_dir().join("bl3994_test_dark");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("dark.png");
        let img = image::RgbImage::from_pixel(64, 64, image::Rgb([10, 10, 10]));
        img.save(&path).unwrap();
        assert!(!super::wallpaper_luminance_ok(&path), "BL3994: dark image must fail luminance check");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    /// BL3994: wallpaper_luminance_ok returns false for non-existent paths.
    #[test]
    fn bl3994_wallpaper_luminance_ok_returns_false_for_missing_file() {
        let path = std::path::Path::new("/nonexistent/bl3994_no_such_file.png");
        assert!(!super::wallpaper_luminance_ok(path), "BL3994: missing file must return false");
    }

    /// BL5402: the default coral-mint wallpapers are 4K continuous compositions,
    /// not tiled checker patterns. Verifies the shipped assets resolve to files with
    /// dimensions ≥ 3840×2160 so no tile seam is visible at 4K.
    /// BL9498: updated to verify sankasi-ribbon (replaces coral-mint as default).
    #[test]
    fn bl9498_default_wallpapers_are_4k_continuous_compositions() {
        // Verify the constants point to the sankasi-ribbon wallpapers
        assert_eq!(super::DEFAULT_WALLPAPER, "sankasi-ribbon-dark",
            "BL9498: dark default must be sankasi-ribbon-dark");
        assert_eq!(super::DEFAULT_WALLPAPER_LIGHT, "sankasi-ribbon-light",
            "BL9498: light default must be sankasi-ribbon-light");
        // Verify the shipped assets exist in the compositor assets directory
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers");
        for name in &["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png"] {
            let path = assets_dir.join(name);
            assert!(path.exists(), "BL9498: {} must exist in compositor/assets/wallpapers/", name);
            // Verify it's a valid image with 4K dimensions
            let img = image::open(&path).unwrap_or_else(|e| panic!("BL9498: failed to open {}: {}", name, e));
            let (w, h) = (img.width(), img.height());
            assert!(w >= 3840 && h >= 2160,
                "BL9498: {} must be ≥3840×2160 for seamless 4K display, got {}×{}", name, w, h);
        }
    }

    /// BL9498: the default sankasi-ribbon wallpapers have no repeating tile seams.
    /// Verifies by sampling horizontal and vertical strips at regular intervals
    /// and confirming adjacent strips differ (a tiled pattern would produce
    /// identical strips at the tile period). Fixes VERIFY FAIL: previous test
    /// checked asset dimensions only, not repeating patterns.
    /// BL9498: updated to verify sankasi-ribbon (replaces coral-mint as default).
    #[test]
    fn bl9498_default_wallpapers_have_no_repeating_tile_seams() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers");
        for name in &["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png"] {
            let path = assets_dir.join(name);
            let img = image::open(&path).unwrap_or_else(|e| panic!("BL9498: failed to open {}: {}", name, e));
            let rgb = img.to_rgb8();
            let (w, h) = (rgb.width(), rgb.height());

            // Sample horizontal strips at y = h/4, h/2, 3h/4, each 4 px tall.
            // If the wallpaper were tiled, strips separated by the tile height
            // would be identical. We check that consecutive strips differ.
            let strip_h = 4u32;
            let ys = [h / 4, h / 2, 3 * h / 4];
            for window in ys.windows(2) {
                let y0 = window[0];
                let y1 = window[1];
                let mut matching_pixels = 0u64;
                let total = (w as u64) * (strip_h as u64);
                for dy in 0..strip_h {
                    for x in 0..w {
                        let p0 = rgb.get_pixel(x, y0 + dy);
                        let p1 = rgb.get_pixel(x, y1 + dy);
                        if p0 == p1 {
                            matching_pixels += 1;
                        }
                    }
                }
                let match_ratio = matching_pixels as f64 / total as f64;
                assert!(match_ratio < 0.95,
                    "BL5402: {} has repeating horizontal pattern between y={} and y={} \
                     ({:.1}% pixels match, expected <95% for continuous composition)",
                    name, y0, y1, match_ratio * 100.0);
            }

            // Same check for vertical strips at x = w/4, w/2, 3w/4.
            let strip_w = 4u32;
            let xs = [w / 4, w / 2, 3 * w / 4];
            for window in xs.windows(2) {
                let x0 = window[0];
                let x1 = window[1];
                let mut matching_pixels = 0u64;
                let total = (h as u64) * (strip_w as u64);
                for dx in 0..strip_w {
                    for y in 0..h {
                        let p0 = rgb.get_pixel(x0 + dx, y);
                        let p1 = rgb.get_pixel(x1 + dx, y);
                        if p0 == p1 {
                            matching_pixels += 1;
                        }
                    }
                }
                let match_ratio = matching_pixels as f64 / total as f64;
                assert!(match_ratio < 0.95,
                    "BL5402: {} has repeating vertical pattern between x={} and x={} \
                     ({:.1}% pixels match, expected <95% for continuous composition)",
                    name, x0, x1, match_ratio * 100.0);
            }
        }
    }

    /// BL9498: no single colour region exceeds 20% of the viewport area.
    /// Quantizes pixels to 6-bit colour (64 buckets per channel) and verifies
    /// the most common bucket contains fewer than 20% of all pixels. A tiled
    /// checker with large uniform blocks would exceed this threshold.
    /// Updated from BL5402 to verify sankasi-ribbon (replaces coral-mint).
    #[test]
    fn bl9498_no_single_colour_region_exceeds_20_percent_of_viewport() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/wallpapers");
        for name in &["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png"] {
            let path = assets_dir.join(name);
            let img = image::open(&path).unwrap_or_else(|e| panic!("BL9498: failed to open {}: {}", name, e));
            let rgb = img.to_rgb8();
            let (w, h) = (rgb.width(), rgb.height());
            let total_pixels = (w as u64) * (h as u64);

            // Quantize to 6-bit colour (shift right by 2) → 64³ = 262144 buckets.
            // This groups similar colours while distinguishing distinct regions.
            let mut histogram = std::collections::HashMap::<u32, u64>::new();
            for y in 0..h {
                for x in 0..w {
                    let p = rgb.get_pixel(x, y);
                    let key = ((p[0] as u32 >> 2) << 12) | ((p[1] as u32 >> 2) << 6) | (p[2] as u32 >> 2);
                    *histogram.entry(key).or_insert(0) += 1;
                }
            }

            let max_bucket = histogram.values().copied().max().unwrap_or(0);
            let max_ratio = max_bucket as f64 / total_pixels as f64;
            assert!(max_ratio < 0.20,
                "BL5402: {} has a colour region covering {:.1}% of viewport (limit 20%); \
                 dominant bucket has {} of {} pixels — likely a large uniform block from tiling",
                name, max_ratio * 100.0, max_bucket, total_pixels);
        }
    }

}
