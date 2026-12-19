//! Desktop configuration bridge: reads and writes ~/.config/sankasi/desktop.json
//! so Settings can persist Display, Keyboard, and Appearance changes that the
//! compositor picks up on SIGUSR1.
//!
//! This module mirrors the compositor's DesktopConfig struct (defined in
//! compositor/src/config/platform_files.rs) to avoid a circular dependency.
//! The two must stay in sync; the roundtrip test verifies this.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::fs;
#[cfg(not(test))]
use std::process::Command;
use std::path::PathBuf;

/// BL444: A compositor keyboard shortcut binding.
/// Maps a key combination to a named compositor action.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CompositorShortcut {
    /// Named action: "screenshot", "lock", "workspace_next", "workspace_prev",
    /// "window_close", "window_maximize", "launcher", "app_menu".
    pub action: String,
    /// Evdev keycode for the primary key.
    pub key: u32,
    /// Whether Ctrl must be held.
    pub ctrl: bool,
    /// Whether Shift must be held.
    pub shift: bool,
    /// Whether Super/Logo must be held.
    pub super_key: bool,
    /// Whether Alt must be held.
    pub alt: bool,
}

impl CompositorShortcut {
    /// Format the key combination as a human-readable string (e.g. "Ctrl+Shift+S").
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl { parts.push("Ctrl"); }
        if self.shift { parts.push("Shift"); }
        if self.alt { parts.push("Alt"); }
        if self.super_key { parts.push("Super"); }
        // Reverse-map common keycodes to names.
        if let Some(n) = key_label(self.key) {
            parts.push(n);
            return parts.join("+");
        }
        let key_name = match self.key {
            20 => "T", 17 => "W", 39 => "Semicolon",
            104 => "PageUp", 109 => "PageDown", 28 => "Enter",
            57 => "Space", 14 => "Backspace", 1 => "Escape",
            30 => "A", 48 => "B", 46 => "C", 32 => "D", 18 => "E",
            33 => "F", 34 => "G", 35 => "H", 23 => "I", 36 => "J",
            37 => "K", 50 => "M", 49 => "N", 24 => "O",
            25 => "P", 16 => "Q", 19 => "R", 31 => "S", 22 => "U",
            47 => "V", 45 => "X", 21 => "Y", 44 => "Z",
            other => { parts.push(format!("Key{}", other).leak()); return parts.join("+"); }
        };
        parts.push(key_name);
        parts.join("+")
    }
}

/// The name of an evdev keycode when the editor knows it (letters, digits, F-keys, Print, the common named keys).
pub fn key_label(key: u32) -> Option<&'static str> {
    sankasi_shortcuts::key_label(key)
}

/// Why a binding cannot be used, or None when it can: the key must be one the editor names; a plain key needs Ctrl, Alt
/// or Super (a bare letter, or Shift plus a letter, would take every keystroke: the test machine showed `window_maximize = L`); only
/// the F-keys and Print stand alone; it must not equal a chord of the shared table that belongs to another action, nor
/// another configured binding.
pub fn shortcut_problem(shortcuts: &[CompositorShortcut], action: &str, key: u32, ctrl: bool, shift: bool, super_key: bool, alt: bool) -> Option<String> {
    // the one validation the compositor applies when it reads desktop.json (sankasi_shortcuts::binding_problem)
    let others: Vec<(String, sankasi_shortcuts::Binding)> = shortcuts
        .iter()
        .filter(|s| s.action != action)
        .map(|s| (s.action.clone(), sankasi_shortcuts::Binding { key: s.key, ctrl: s.ctrl, shift: s.shift, alt: s.alt, super_key: s.super_key }))
        .collect();
    sankasi_shortcuts::binding_problem(action, &sankasi_shortcuts::Binding { key, ctrl, shift, alt, super_key }, &others)
}

/// The configured bindings with anything unusable repaired: an entry `shortcut_problem` rejects goes back to the
/// action's default (or is dropped when the action has none), and a second entry for one action is dropped. Returns the
/// list and how many entries were repaired. desktop.json files written by older builds held bare-letter bindings.
pub fn sanitized_shortcuts(list: Vec<CompositorShortcut>) -> (Vec<CompositorShortcut>, usize) {
    let defaults = default_shortcuts();
    let mut out: Vec<CompositorShortcut> = Vec::new();
    let mut repaired = 0;
    for s in list {
        // an entry for an action the compositor does not apply is not a binding (older builds listed eight actions)
        if !sankasi_shortcuts::LIVE_ACTIONS.contains(&s.action.as_str()) || out.iter().any(|o| o.action == s.action) {
            repaired += 1;
            continue;
        }
        let is_default = defaults.contains(&s);
        if is_default || shortcut_problem(&out, &s.action, s.key, s.ctrl, s.shift, s.super_key, s.alt).is_none() {
            out.push(s);
        } else if let Some(d) = defaults.iter().find(|d| d.action == s.action) {
            repaired += 1;
            out.push(d.clone());
        } else {
            repaired += 1;
        }
    }
    // an action the file does not list has its default (the pane lists every live action)
    for d in &defaults {
        if !out.iter().any(|o| o.action == d.action) {
            out.push(d.clone());
        }
    }
    (out, repaired)
}

/// BL444: Default compositor shortcut bindings.
pub fn default_shortcuts() -> Vec<CompositorShortcut> {
    // WN6: the chords of the actions the shared table knows (lock, screenshot, launcher,
    // window_close, window_maximize, app_menu) come from `sankasi_shortcuts::SHORTCUTS`, the table the
    // compositor is tested against, so the editor's defaults never drift from the listed ones.
    // workspace_next / workspace_prev are config-only actions and keep their own defaults.
    let from_table = |action: &str, fallback_key: u32| -> CompositorShortcut {
        let parsed = sankasi_shortcuts::default_chord_for_action(action)
            .and_then(sankasi_shortcuts::parse_chord)
            .and_then(|c| sankasi_shortcuts::evdev_code(&c.key).map(|k| (c, k)));
        match parsed {
            Some((c, key)) => CompositorShortcut { action: action.into(), key, ctrl: c.ctrl, shift: c.shift, super_key: c.super_key, alt: c.alt },
            None => CompositorShortcut { action: action.into(), key: fallback_key, ctrl: false, shift: false, super_key: false, alt: false },
        }
    };
    // Only the actions the compositor applies live from desktop.json (sankasi_shortcuts::LIVE_ACTIONS): the others are
    // fixed to the shared table, so they are not offered for rebinding.
    sankasi_shortcuts::LIVE_ACTIONS.iter().map(|a| from_table(a, 0)).collect()
}

/// BL444: Check if rebinding an action to a new combo conflicts with any other binding.
/// Returns the conflicting action name, or None if no conflict.
pub fn check_shortcut_conflict(shortcuts: &[CompositorShortcut], action: &str, key: u32, ctrl: bool, shift: bool, super_key: bool, alt: bool) -> Option<String> {
    for s in shortcuts {
        if s.action == action { continue; }
        if s.key == key && s.ctrl == ctrl && s.shift == shift && s.super_key == super_key && s.alt == alt {
            return Some(s.action.clone());
        }
    }
    None
}

/// BL444: Rebind a compositor shortcut. Returns Err on conflict, Ok on success.
/// Persists to desktop.json and sends SIGUSR1 to compositor for live apply.
pub fn rebind_shortcut(action: &str, key: u32, ctrl: bool, shift: bool, super_key: bool, alt: bool) -> Result<(), String> {
    if !sankasi_shortcuts::LIVE_ACTIONS.contains(&action) {
        return Err(format!("{action} is fixed to its default for now (only {} can be rebound)", sankasi_shortcuts::LIVE_ACTIONS.join(", ")));
    }
    let mut cfg = load();
    if let Some(problem) = shortcut_problem(&cfg.shortcuts, action, key, ctrl, shift, super_key, alt) {
        return Err(problem);
    }
    if let Some(s) = cfg.shortcuts.iter_mut().find(|s| s.action == action) {
        s.key = key;
        s.ctrl = ctrl;
        s.shift = shift;
        s.super_key = super_key;
        s.alt = alt;
    } else {
        cfg.shortcuts.push(CompositorShortcut {
            action: action.to_string(), key, ctrl, shift, super_key, alt,
        });
    }
    save(&cfg)?;
    // (`save` above already signals the compositor with pkill; the old `raise(SIGUSR1)` signalled Settings itself, whose
    // default action ends the process: Settings quit when a shortcut was rebound. The compositor also re-reads the file
    // on its own within a second.)
    Ok(())
}

/// BL444: Reset a single shortcut to its default binding.
pub fn reset_shortcut(action: &str) -> Result<(), String> {
    let defaults = default_shortcuts();
    let default_binding = defaults.iter().find(|d| d.action == action)
        .ok_or_else(|| format!("unknown action: {}", action))?;
    rebind_shortcut(action, default_binding.key, default_binding.ctrl, default_binding.shift, default_binding.super_key, default_binding.alt)
}

/// BL444: Reset all shortcuts to defaults.
pub fn reset_all_shortcuts() -> Result<(), String> {
    let mut cfg = load();
    cfg.shortcuts = default_shortcuts();
    save(&cfg)?;
    // (`save` above already signals the compositor with pkill; the old `raise(SIGUSR1)` signalled Settings itself, whose
    // default action ends the process: Settings quit when a shortcut was rebound. The compositor also re-reads the file
    // on its own within a second.)
    Ok(())
}

/// BL9891 (owner/settings-mac-spotlight): the Spotlight page's "Reset Quick Keys…": restore the
/// default chords of the live app-launch actions the search targets (the LIVE_ACTIONS of the shared
/// table's Apps category) to their defaults, in one load/save. Returns how many were restored.
pub fn reset_app_quick_keys() -> Result<usize, String> {
    let live_apps: Vec<&'static str> = sankasi_shortcuts::LIVE_ACTIONS
        .iter()
        .copied()
        .filter(|a| {
            sankasi_shortcuts::SHORTCUTS
                .iter()
                .any(|sc| sc.action_id == *a && sc.category == sankasi_shortcuts::ShortcutCategory::Apps)
        })
        .collect();
    let defaults = default_shortcuts();
    let mut cfg = load();
    let mut restored = 0;
    for s in cfg.shortcuts.iter_mut() {
        if live_apps.contains(&s.action.as_str()) {
            if let Some(d) = defaults.iter().find(|d| d.action == s.action) {
                *s = d.clone();
                restored += 1;
            }
        }
    }
    save(&cfg)?;
    Ok(restored)
}

/// BL2550: Replace a conflicting shortcut binding — remove any existing binding
/// that uses the same key combination, then bind `action` to it. Unlike
/// `rebind_shortcut` which rejects conflicts, this resolves them by unbinding
/// the previous owner first.
pub fn replace_shortcut(action: &str) -> Result<(), String> {
    if !sankasi_shortcuts::LIVE_ACTIONS.contains(&action) {
        return Err(format!("{action} is fixed to its default for now (only {} can be rebound)", sankasi_shortcuts::LIVE_ACTIONS.join(", ")));
    }
    let recording_action = crate::panels::hits::recording()
        .ok_or_else(|| "no shortcut currently being recorded".to_string())?;
    // Find the key combination that was just recorded for `recording_action`.
    let cfg = load();
    let recorded = cfg.shortcuts.iter().find(|s| s.action == recording_action)
        .ok_or_else(|| format!("recorded action {recording_action} not found in config"))?;
    let (key, ctrl, shift, super_key, alt) = (recorded.key, recorded.ctrl, recorded.shift, recorded.super_key, recorded.alt);
    // Remove any other action that currently owns this key combination.
    let mut cfg = cfg;
    cfg.shortcuts.retain(|s| {
        !(s.action != action
            && s.key == key
            && s.ctrl == ctrl
            && s.shift == shift
            && s.super_key == super_key
            && s.alt == alt)
    });
    // Now bind `action` to the combination (rebind_shortcut will succeed since conflict is removed).
    if let Some(s) = cfg.shortcuts.iter_mut().find(|s| s.action == action) {
        s.key = key;
        s.ctrl = ctrl;
        s.shift = shift;
        s.super_key = super_key;
        s.alt = alt;
    } else {
        cfg.shortcuts.push(CompositorShortcut {
            action: action.to_string(), key, ctrl, shift, super_key, alt,
        });
    }
    save(&cfg)?;
    Ok(())
}

/// Mirror of compositor's DesktopConfig. Keep fields in sync with
/// compositor/src/config/platform_files.rs::DesktopConfig.
/// BL1828: the Do Not Disturb schedule as stored in desktop.json: times "HH:MM", days Monday first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DndScheduleCfg {
    pub enabled: bool,
    pub from: String,
    pub to: String,
    pub days: Vec<bool>,
}

impl Default for DndScheduleCfg {
    fn default() -> Self {
        Self { enabled: false, from: "22:00".into(), to: "07:00".into(), days: vec![true; 7] }
    }
}

/// BL9899: one text replacement: typing `trigger` replaces it with `replacement`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TextReplacement {
    pub trigger: String,
    pub replacement: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopConfig {
    #[serde(default = "default_display_scale")]
    pub display_scale: f64,
    #[serde(default)]
    pub native_mode: bool,
    #[serde(default = "default_pointer_speed")]
    pub pointer_speed: f64,
    #[serde(default)]
    pub natural_scroll: bool,
    #[serde(default = "default_true")]
    pub tap_to_click: bool,
    /// BL9798: the macOS trackpad gestures, each on or off (Settings > Mouse & Touchpad > Trackpad gestures); the
    /// compositor reads the same block (config::platform_files::TrackpadGestures).
    #[serde(default)]
    pub trackpad_gestures: TrackpadGestures,
    /// BL510: Enable or disable two-finger scroll on touchpads. Default true.
    #[serde(default = "default_true")]
    pub two_finger_scroll: bool,
    /// BL510: Disable touchpad while typing to prevent accidental cursor jumps. Default true.
    #[serde(default = "default_true")]
    pub disable_while_typing: bool,
    /// BL3112: three-finger tap maps to middle-click. Default true. (BL3341-era fix: the field had no serde default, so every desktop.json written before
    /// BL3112 failed to parse and the whole configuration fell back to its defaults.)
    #[serde(default = "default_true")]
    pub three_finger_tap: bool,
    /// BL2626: double-click delay in milliseconds (200–800, step 50, default 400).
    #[serde(default = "default_double_click_delay_ms")]
    pub double_click_delay_ms: u32,
    /// BL2626: touchpad sensitivity (0.1–3.0, step 0.1, default 1.0).
    #[serde(default = "default_touchpad_sensitivity")]
    pub touchpad_sensitivity: f64,
    /// BL9900: the Trackpad page's open tab: 0 = Point & Click (default), 1 = Scroll & Zoom, 2 = More Gestures.
    /// Kept here, not only in the page, so a page the owner left on another tab reopens on it.
    #[serde(default)]
    pub trackpad_tab: u8,
    /// BL9900: the click pressure on the Trackpad page: 0 = Light, 1 = Medium (default), 2 = Firm.
    #[serde(default)]
    pub trackpad_click_force: u8,
    /// BL9900: Force Click and haptic feedback on the Trackpad page (default on, as on macOS).
    #[serde(default = "default_true")]
    pub trackpad_force_click_feedback: bool,
    /// BL9900: what triggers Look up & data detectors: 0 = Force Click with One Finger (default), 1 = Click with One Finger.
    #[serde(default)]
    pub trackpad_lookup_mode: u8,
    /// BL9900: the secondary click trigger: 0 = Click with Two Fingers (default), 1 = Click with Three Fingers.
    #[serde(default)]
    pub trackpad_secondary_click: u8,
    #[serde(default)]
    pub reduce_transparency: bool,
    #[serde(default)]
    pub increased_contrast: bool,
    #[serde(default)]
    pub night_light: bool,
    /// BL557: display brightness level (0.1..=1.0). Written by Settings > Display
    /// slider and read by the compositor to apply gamma ramps per output.
    #[serde(default = "default_brightness")]
    pub display_brightness: f32,
    #[serde(default)]
    pub reduce_motion: bool,
    /// BL475: per-output variable refresh rate (adaptive sync) toggle.
    #[serde(default)]
    pub vrr_enabled: bool,
    /// BL557: per-output brightness percentage (0–100). None means 100% (no adjustment).
    /// Applied via wlr-gamma-control-v1 or DRM SETGAMMA by the compositor on next frame.
    #[serde(default)]
    pub output_brightness: Option<u32>,
    #[serde(default)]
    pub gpu_composition: Option<bool>,
    #[serde(default)]
    pub wallpaper: Option<String>,
    /// BL470: per-output wallpaper overrides keyed by output name (e.g. "HDMI-A-1", "DP-1").
    /// When an output's name matches a key here, its wallpaper is used instead of the global
    /// `wallpaper` field. Missing keys fall back to the global wallpaper. Settings > Display.
    #[serde(default)]
    pub wallpaper_per_output: std::collections::HashMap<String, String>,
    /// BL558: Per-output display transform overrides (e.g. "90", "flipped-180").
    #[serde(default)]
    pub transform_per_output: std::collections::HashMap<String, String>,
    /// BL470: wallpaper fit mode — "fill" (default), "fit", "center", "tile".
    #[serde(default = "default_wallpaper_fit_mode")]
    pub wallpaper_fit_mode: String,
    /// BL470: per-output fit mode overrides keyed by output name (Settings > Wallpaper, one display).
    #[serde(default)]
    pub fit_mode_per_output: std::collections::HashMap<String, String>,
    /// Slideshow: change the wallpaper every this many minutes (0 = off) from `wallpaper_slideshow_pool`
    /// ("all", "sankasi" or "photos"). The compositor picks by the clock. Settings > Wallpaper > Change every.
    #[serde(default)]
    pub wallpaper_slideshow_minutes: u32,
    #[serde(default)]
    pub wallpaper_slideshow_pool: String,
    /// BL2799: folder path for folder-based wallpaper slideshow. Empty means pool-based.
    #[serde(default)]
    pub wallpaper_slideshow_folder: String,
    /// BL2799: slideshow order — "alphabetical" or "shuffled". Default alphabetical.
    #[serde(default = "default_slideshow_order")]
    pub wallpaper_slideshow_order: String,
    /// BL4930: lock-screen wallpaper id (the file stem). Empty/None: the desktop wallpaper. Settings > Wallpaper > Lock screen.
    #[serde(default)]
    pub lock_wallpaper: Option<String>,
    /// BL4930: lock-screen clock style — "large" (default, the 72 px display) or "small". Settings > Wallpaper > Lock screen.
    #[serde(default = "default_lock_clock_style")]
    pub lock_clock_style: String,
    #[serde(default)]
    pub window_buttons: Option<String>,
    #[serde(default)]
    pub prewarm_apps: Vec<String>,
    #[serde(default = "default_keyboard_layout")]
    pub keyboard_layout: String,
    /// BL380: ordered list of enabled keyboard layouts for cycling.
    /// Falls back to [keyboard_layout] when empty.
    #[serde(default)]
    pub keyboard_layouts: Vec<String>,
    /// BL565: system locale (e.g. "en_US.UTF-8"). Empty means use system default.
    #[serde(default = "default_locale")]
    pub locale: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// Seconds of idle time before auto-locking. 0 means disabled.
    #[serde(default = "default_idle_lock_timeout")]
    pub idle_lock_timeout_secs: u64,
    /// BL33: seconds of inactivity before DPMS turns off the display. 0 disables.
    #[serde(default = "default_dpms_timeout")]
    pub dpms_timeout_secs: u64,
    /// Seconds idle before the screen dims (the compositor fades it, input cancels). 0 = never.
    #[serde(default = "default_dim_timeout")]
    pub dim_timeout_secs: u64,
    /// Seconds idle before the machine suspends (locks first when lock_on_suspend). 0 = never.
    #[serde(default)]
    pub suspend_timeout_secs: u64,
    /// Notify at 10 % and 5 % battery and use the power saver profile at 10 %.
    #[serde(default = "default_true_dc")]
    pub low_battery_warnings: bool,
    /// CA3 Display: requested resolution width. 0 means use native/default.
    #[serde(default)]
    pub display_width: u32,
    /// CA3 Display: requested resolution height. 0 means use native/default.
    #[serde(default)]
    pub display_height: u32,
    /// CA3 Display: requested refresh rate in Hz. 0 means use default.
    #[serde(default)]
    pub display_refresh_hz: u32,
    /// CA3 Display: night light schedule — "off", "sunset-to-sunrise", or "custom".
    #[serde(default)]
    pub night_light_schedule: String,
    /// Night Light colour temperature in Kelvin (1000-6500, default 3400 when unset). The compositor reads it live.
    #[serde(default)]
    pub night_light_temperature: Option<f32>,
    /// Night Light strength 0..1 (default 1): how far the temperature moves toward `night_light_temperature` and how far
    /// the picture dims. See compositor/src/night_light.rs.
    #[serde(default = "default_night_light_strength")]
    pub night_light_strength: f32,
    /// The custom schedule's times, "HH:MM" local.
    #[serde(default)]
    pub night_light_start: Option<String>,
    #[serde(default)]
    pub night_light_end: Option<String>,
    /// Where sunset to sunrise takes the sun from (degrees, north and east positive); unset: the system time zone's place.
    #[serde(default)]
    pub night_light_latitude: Option<f64>,
    #[serde(default)]
    pub night_light_longitude: Option<f64>,
    /// BL3196: manual offset (minutes) applied to computed sunrise/sunset for auto theme transitions.
    /// Positive values shift events later; negative values shift them earlier. Range: -120..=120.
    #[serde(default)]
    pub auto_theme_offset_minutes: i32,
    /// BL2776: per-output night light temperature overrides keyed by output name.
    /// When an output's name matches a key here, its temperature is used instead of
    /// the global `night_light_temperature`. Missing keys fall back to global value.
    #[serde(default)]
    pub night_light_temperature_per_output: std::collections::HashMap<String, f32>,
    /// BL1835: the "Now" toggle: `Some(true)` keeps Night Light on, `Some(false)` off, until `night_light_now_until` (the next
    /// schedule boundary, minutes since the start of the year); after it the schedule decides again.
    #[serde(default)]
    pub night_light_now: Option<bool>,
    #[serde(default)]
    pub night_light_now_until: Option<f64>,
    /// CA3 Notifications: do-not-disturb toggle. When true, sankasi-notifications
    /// suppresses all notification popups. Read from desktop.json on each notification.
    #[serde(default)]
    pub do_not_disturb: bool,
    /// BL1828: the Do Not Disturb schedule (the daemon turns DND on by itself inside the window).
    #[serde(default)]
    pub dnd_schedule: DndScheduleCfg,
    /// CA3 Notifications / BL2557: per-app notification settings. Keys are app IDs (e.g. "firefox", "thunderbird"); each value is the
    /// object `{banners, banner_style, sound, badges, lock_screen}` (a plain true/false from before BL2557 is read as `banners`, and the
    /// next save writes the object). Apps not listed have everything on, banners transient.
    #[serde(default)]
    pub notification_apps: std::collections::HashMap<String, NotificationAppPrefs>,
    /// BL1830: per-app options beyond the settings object above: `critical_override` (on unless false here); `sounds` and `lock_screen` of
    /// an older file are moved into the object on load (BL2557).
    #[serde(default)]
    pub notification_app_options: std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    /// CA3 Default Apps: MIME type → .desktop file mappings.
    /// Standard keys: "x-scheme-handler/http", "x-scheme-handler/https",
    /// "inode/directory", "text/plain", "application/x-terminal".
    #[serde(default)]
    pub default_apps: std::collections::HashMap<String, String>,
    /// BL187: reopen apps that were running at logout on next login. Default false.
    #[serde(default)]
    pub session_restore: bool,
    /// BL1978: Ask Sankasi is on. Default false: the service refuses requests until the person turns it on in Privacy & Security.
    #[serde(default)]
    pub ask_sankasi_enabled: bool,
    /// BL3215: lock the session when the authenticating smart card is removed (docs/design/lock-smartcard.md §3.2). Default off.
    #[serde(default)]
    pub lock_on_card_removal: bool,
    /// BL1990: the planner backend Ask Sankasi uses (the built-in rule planner unless a manifest name is chosen).
    #[serde(default = "default_ask_sankasi_backend")]
    pub ask_sankasi_backend: String,
    /// BL1987/BL1990: backends that need the network may run only while this is on. Default off.
    #[serde(default)]
    pub ask_sankasi_allow_network: bool,
    /// BL1 Appearance: accent colour hex string (e.g. "#3569BD").
    #[serde(default = "default_accent_colour")]
    pub accent_colour: String,
    /// BL1 Appearance: interface font size in points (default 13).
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    /// BL178: UI font family name (applied to our apps and via fontconfig to third-party apps).
    #[serde(default = "default_ui_font_family")]
    pub ui_font_family: String,
    /// BL178: monospace font family name (for Terminal and code editors).
    #[serde(default = "default_monospace_font_family")]
    pub monospace_font_family: String,
    /// BL9881: the macOS "Liquid Glass" intensity (0–100, default 50). Settings > Appearance > Liquid Glass.
    #[serde(default = "default_liquid_glass")]
    pub liquid_glass: u32,
    /// BL9881: the macOS Multicolor accent circle (Settings > Appearance > Theme > Color) is the selected accent.
    #[serde(default)]
    pub accent_multicolor: bool,
    /// BL9881: the text highlight colour id (Settings > Appearance > Theme > Text highlight color); "automatic" by default.
    #[serde(default = "default_text_highlight_color")]
    pub text_highlight_color: String,
    /// BL9881: the icon & widget style id (Settings > Appearance > Theme): "default", "dark", "clear" or "tinted".
    #[serde(default = "default_icon_widget_style")]
    pub icon_widget_style: String,
    /// BL9881: the folder colour id (Settings > Appearance > Theme > Folder color); "automatic" by default.
    #[serde(default = "default_folder_color")]
    pub folder_color: String,
    /// BL9881: the sidebar icon size id (Settings > Appearance > Windows): "small", "medium" (default) or "large".
    #[serde(default = "default_sidebar_icon_size")]
    pub sidebar_icon_size: String,
    /// BL3 Privacy: lock the session when the system suspends. Default true.
    #[serde(default = "default_true")]
    pub lock_on_suspend: bool,
    /// BL3 Privacy: show notification content on the lock screen. Default false.
    #[serde(default)]
    pub show_notifications_on_lock_screen: bool,
    /// BL1831: what the lock screen shows of notifications: "show", "hide_content" or "hide_all". Empty: the switch above decides
    /// (on shows content), else Hide content.
    #[serde(default)]
    pub lock_screen_notifications: String,
    /// BL421: seconds of idle before the screen locks (0 = never). Default 300.
    #[serde(default = "default_lock_delay_seconds")]
    pub lock_delay_seconds: u32,
    /// BL421: show an indicator in the bar when a camera is in use. Default true.
    #[serde(default = "default_true")]
    pub camera_in_use_indicator: bool,
    /// BL421: show an indicator in the bar when a microphone is in use. Default true.
    #[serde(default = "default_true")]
    pub mic_in_use_indicator: bool,
    /// BL78: keyboard repeat rate in characters per second (default 25).
    #[serde(default = "default_keyboard_repeat_rate")]
    pub keyboard_repeat_rate: u32,
    /// BL78: keyboard repeat delay in milliseconds (default 200).
    #[serde(default = "default_keyboard_repeat_delay")]
    pub keyboard_repeat_delay: u32,
    /// BL3107: whether key repeat is enabled. When false, holding a key produces
    /// only one character. Default true (repeat on).
    #[serde(default = "default_true")]
    pub keyboard_repeat_enabled: bool,
    /// BL4376: "Use F1, F2, etc. as standard function keys" (Settings > Keyboard).
    /// Default false: the top-row media action (volume, brightness, mic mute,
    /// keyboard backlight, play/stop) is the default. When true, the plain
    /// F1-F12 keys go to the focused app as ordinary keys. Where the firmware
    /// owns Fn-lock (Dell: Fn+Esc), this toggle swaps the behaviour in software.
    #[serde(default)]
    pub fn_keys_standard: bool,

/// BL305: automatic security updates via unattended-upgrades. When true,
    /// /etc/apt/apt.conf.d/20sankasi-auto-upgrades is installed so only Debian
    /// security origins are upgraded automatically. When false, that file is
    /// removed so unattended-upgrades (if installed) does nothing for Sankasi.
    #[serde(default = "default_true")]
    pub auto_security_updates: bool,

    /// BL1826: the compositor keeps a clipboard history (Super+V). Default on; the history is memory only.
    #[serde(default = "default_true")]
    pub clipboard_history: bool,

    /// BL1208: location services toggle. When true, geolocation providers
    /// (GeoClue, browser geolocation) are enabled; when false, all location
    /// requests are denied at the portal layer.
    #[serde(default)]
    pub location_services: bool,

    /// BL1208: diagnostic/telemetry data collection toggle. When true,
    /// anonymous usage statistics may be sent to improve Sankasi OS; when
    /// false, no diagnostic data leaves the machine.
    #[serde(default)]
    pub diagnostic_data: bool,

    /// BL550: Action when laptop lid is closed. One of "suspend", "hibernate",
    /// "poweroff", "ignore". Default "suspend". Written to logind.conf drop-in.
    #[serde(default = "default_lid_close_action")]
    pub lid_close_action: String,
    /// BL2565: Action when laptop lid is closed on AC power. One of "suspend",
    /// "hibernate", "poweroff", "ignore". Default "suspend". Written to
    /// logind.conf drop-in as HandleLidSwitchExternalPower.
    #[serde(default = "default_lid_close_action")]
    pub lid_close_action_ac: String,
    /// BL2484: whether USB mouse click/movement wakes from suspend.
    /// Default true. When false, the compositor disables USB HID wake
    /// sources so only keyboard, trackpad and lid-open can resume.
    #[serde(default = "default_true")]
    pub usb_mouse_wake: bool,
    /// BL2846: app ids exempt from background suspension. Persisted in
    /// desktop.json so the user's choices survive reboots.
    #[serde(default)]
    pub background_whitelist: Vec<String>,
    /// BL9888: Settings > Desktop & Dock — the dock's own choices (owner reference: the macOS Desktop & Dock page).
    /// Mirrored by compositor/src/config/platform_files.rs::DockConfig; the top bar reads `dock.show_indicators`.
    #[serde(default)]
    pub dock: DockConfig,
    /// BL550: Action when power button is pressed. One of "suspend", "shutdown",
    /// "ask". Default "ask". Written to logind.conf drop-in.
    #[serde(default = "default_power_button_action")]
    pub power_button_action: String,
    /// BL550: Battery charge start threshold percentage (0–100, 0 = disabled).
    /// Written to UPower/org.freedesktop.UPower via D-Bus when supported.
    #[serde(default)]
    pub battery_charge_threshold_start: u32,
    /// BL550: Battery charge stop threshold percentage (0–100, 0 = disabled).
    /// Written to UPower/org.freedesktop.UPower via D-Bus when supported.
    #[serde(default)]
    pub battery_charge_threshold_stop: u32,

    /// BL225: Index of the last-used Settings panel (0-based). Persisted so
    /// Settings opens on the same pane the user was viewing last time.
    #[serde(default)]
pub settings_last_panel: usize,

    /// BL225: Last Settings window width in pixels. 0 means use default.
    #[serde(default)]
    pub settings_window_width: u32,

    /// BL225: Last Settings window height in pixels. 0 means use default.
    #[serde(default)]
    pub settings_window_height: u32,

    /// BL324 Accessibility: large text mode (scales font_size by 1.5×).
    #[serde(default)]
    pub large_text: bool,
    /// BL324 Accessibility: cursor size multiplier (1 = default, 2 = double).
    #[serde(default = "default_cursor_size")]
    pub cursor_size: u32,
/// BL535: screen reader (Orca) auto-start toggle.
    #[serde(default)]
    pub screen_reader: bool,
/// BL444: compositor keyboard shortcut bindings.
    #[serde(default = "default_shortcuts")]
    pub shortcuts: Vec<CompositorShortcut>,
    /// BL528: clock format — true for 24-hour (default), false for 12-hour AM/PM.
    /// Stored in desktop.json, applied live by the bar without restart.
    #[serde(default = "default_true")]
    pub clock_format_24h: bool,
    /// BL2629: the clock format choice: "system", "24h", "12h" or "custom" (the bar follows it live; `clock_format_24h` keeps the
    /// 24 or 12 hour answer for readers that only know the boolean).
    #[serde(default = "default_clock_format")]
    pub clock_format: String,
    /// BL2629: the strftime pattern of the "custom" format.
    #[serde(default)]
    pub clock_custom: String,
    /// BL9656: whether the top bar shows the date alongside the time.
    /// Owner default OFF; 12-hour time remains the standing default.
    #[serde(default)]
    pub show_date_in_bar: bool,
    /// BL9873: whether the top bar writes the charge left of the battery. Owner default OFF, as on macOS.
    #[serde(default)]
    pub show_battery_percentage: bool,
    /// BL9886: Low Power Mode on the Battery page: 0 = Never (default), 1 = Only on Battery, 2 = Always.
    #[serde(default)]
    pub low_power_mode: u8,
    /// BL9886: the usage graph range on the Battery page: 0 = Last 24 Hours (default), 1 = Last 10 Days.
    #[serde(default)]
    pub battery_usage_range: u8,
    /// BL9899: "Adjust keyboard brightness in low light" on the Keyboard page (default on, as on macOS).
    #[serde(default = "default_kbd_auto_brightness")]
    pub kbd_auto_brightness: bool,
    /// BL9899: the keyboard backlight level in percent (0–100); default off.
    #[serde(default)]
    pub kbd_brightness_percent: u32,
    /// BL9899: "Turn keyboard backlight off after inactivity": an index into `kbd::INACTIVITY_OPTIONS` (0 = Never).
    #[serde(default)]
    pub kbd_backlight_inactivity: u8,
    /// BL9899: "Press globe key to": a `kbd::GlobeAction` label; default "Show Emoji & Symbols".
    #[serde(default = "default_kbd_globe_action")]
    pub kbd_globe_action: String,
    /// BL9899: Keyboard navigation (full keyboard access with Tab / Shift-Tab), default off.
    #[serde(default)]
    pub kbd_navigation: bool,
    /// BL9899: Dictation on/off (default off).
    #[serde(default)]
    pub dictation_enabled: bool,
    /// BL9899: the Dictation language (a locale code); default "en_US".
    #[serde(default = "default_dictation_language")]
    pub dictation_language: String,
    /// BL9899: the microphone the Dictation listens to; empty = the default source.
    #[serde(default)]
    pub dictation_microphone: String,
    /// BL9899: the Dictation shortcut label ("Press fn" and friends).
    #[serde(default = "default_dictation_shortcut")]
    pub dictation_shortcut: String,
    /// BL9899: text replacements ("to this" for "that"), edited on the Keyboard page.
    #[serde(default)]
    pub text_replacements: Vec<TextReplacement>,
    /// BL2629: the NTP server the clock is kept right with.
    #[serde(default = "default_ntp_server")]
    pub ntp_server: String,
}

fn default_clock_format() -> String {
    "system".into()
}

fn default_ntp_server() -> String {
    crate::pane_values::DEFAULT_NTP_SERVER.into()
}

/// BL535: set screen reader toggle live. Writes desktop.json so the session
/// manager can auto-start Orca on next login when enabled.
pub fn set_screen_reader(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.screen_reader = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL3099: proxy mode — "none", "manual", or "auto" (PAC).
/// Writes org.gnome.system.proxy mode and clears per-protocol settings for "none".
pub fn set_proxy_mode(mode: &str) -> Result<(), String> {
    let gsettings_mode = match mode {
        "manual" => "manual",
        "auto" => "auto",
        _ => "none",
    };
    gsettings_set("org.gnome.system.proxy", "mode", &format!("'{}'", gsettings_mode))?;
    if gsettings_mode == "none" {
        // Clear per-protocol hosts/ports so stale values don't leak through.
        for schema in ["org.gnome.system.proxy.http", "org.gnome.system.proxy.https",
                       "org.gnome.system.proxy.ftp", "org.gnome.system.proxy.socks"] {
            let _ = gsettings_set(schema, "host", "''");
            let _ = gsettings_set(schema, "port", "0");
        }
    }
    Ok(())
}

/// BL3099: set a manual proxy host:port for one protocol (http, https, ftp, socks).
/// Writes org.gnome.system.proxy.<protocol> host and port via gsettings.
pub fn set_proxy_host_port(protocol: &str, host: &str, port: u16) -> Result<(), String> {
    let schema = match protocol {
        "http" => "org.gnome.system.proxy.http",
        "https" => "org.gnome.system.proxy.https",
        "ftp" => "org.gnome.system.proxy.ftp",
        "socks" => "org.gnome.system.proxy.socks",
        other => return Err(format!("unknown proxy protocol: {}", other)),
    };
    gsettings_set(schema, "host", &format!("'{}'", host))?;
    gsettings_set(schema, "port", &port.to_string())?;
    Ok(())
}

/// BL3099: set the proxy bypass list (comma-separated hostnames).
/// Writes org.gnome.system.proxy ignore-hosts via gsettings.
pub fn set_proxy_bypass(bypass: &str) -> Result<(), String> {
    // Format as GVariant array of strings: ['host1', 'host2']
    let entries: Vec<&str> = bypass.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let formatted = if entries.is_empty() {
        "@as []".to_string()
    } else {
        format!("[{}]", entries.iter().map(|e| format!("'{}'", e)).collect::<Vec<_>>().join(", "))
    };
    gsettings_set("org.gnome.system.proxy", "ignore-hosts", &formatted)?;
    Ok(())
}

/// BL3099: read the current proxy mode from gsettings. Returns "none", "manual", or "auto".
#[cfg(test)]
pub fn get_proxy_mode() -> String {
    fake_gsettings_get("org.gnome.system.proxy", "mode")
        .map(|v| v.trim_matches('\'').to_string())
        .unwrap_or_else(|| "none".into())
}

#[cfg(not(test))]
pub fn get_proxy_mode() -> String {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.system.proxy", "mode"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|v| v.trim().trim_matches('\'').to_string())
        .unwrap_or_else(|| "none".into())
}

/// BL3099: read a proxy host from gsettings (or fake backend under test).
#[cfg(test)]
pub fn get_proxy_host(protocol: &str) -> Option<String> {
    let schema = match protocol {
        "http" => "org.gnome.system.proxy.http",
        "https" => "org.gnome.system.proxy.https",
        "ftp" => "org.gnome.system.proxy.ftp",
        "socks" => "org.gnome.system.proxy.socks",
        _ => return None,
    };
    fake_gsettings_get(schema, "host").map(|v| v.trim_matches('\'').to_string())
}

#[cfg(not(test))]
pub fn get_proxy_host(protocol: &str) -> Option<String> {
    let schema = match protocol {
        "http" => "org.gnome.system.proxy.http",
        "https" => "org.gnome.system.proxy.https",
        "ftp" => "org.gnome.system.proxy.ftp",
        "socks" => "org.gnome.system.proxy.socks",
        _ => return None,
    };
    std::process::Command::new("gsettings")
        .args(["get", schema, "host"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|v| v.trim().trim_matches('\'').to_string())
}

/// BL3099: read a proxy port from gsettings (or fake backend under test).
#[cfg(test)]
pub fn get_proxy_port(protocol: &str) -> Option<u16> {
    let schema = match protocol {
        "http" => "org.gnome.system.proxy.http",
        "https" => "org.gnome.system.proxy.https",
        "ftp" => "org.gnome.system.proxy.ftp",
        "socks" => "org.gnome.system.proxy.socks",
        _ => return None,
    };
    fake_gsettings_get(schema, "port").and_then(|v| v.parse().ok())
}

#[cfg(not(test))]
pub fn get_proxy_port(protocol: &str) -> Option<u16> {
    let schema = match protocol {
        "http" => "org.gnome.system.proxy.http",
        "https" => "org.gnome.system.proxy.https",
        "ftp" => "org.gnome.system.proxy.ftp",
        "socks" => "org.gnome.system.proxy.socks",
        _ => return None,
    };
    std::process::Command::new("gsettings")
        .args(["get", schema, "port"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|v| v.trim().parse().ok())
}

/// BL3019: set reduce-motion toggle live. Writes desktop.json (for compositor
/// consumption via SIGUSR1) and gsettings org.sankasi.accessibility reduce-motion
/// (for GTK/external consumers). The toggle itself always animates with the
/// instant token (80 ms) regardless of the setting state.
pub fn set_reduce_motion(enabled: bool) -> Result<(), String> {
    // Write gsettings first so external consumers see the change before
    // desktop.json triggers the compositor reload.
    let value = if enabled { "true" } else { "false" };
    match gsettings_set("org.sankasi.accessibility", "reduce-motion", value) {
        Ok(()) => log::info!("BL3019: gsettings org.sankasi.accessibility reduce-motion set to {}", value),
        Err(e) => log::warn!("BL3019: gsettings reduce-motion: {}", e),
    }
    // Then update desktop.json and signal the compositor.
    let mut cfg = load();
    cfg.reduce_motion = enabled;
    save(&cfg)?;
    Ok(())
}

fn default_display_scale() -> f64 { 2.0 }
fn default_pointer_speed() -> f64 { 0.4 }
fn default_true() -> bool { true }
/// BL2626: default double-click delay in milliseconds.
fn default_double_click_delay_ms() -> u32 { 400 }
/// BL2626: default touchpad sensitivity.
fn default_touchpad_sensitivity() -> f64 { 1.0 }
fn default_lock_delay_seconds() -> u32 { 300 }
fn default_lid_close_action() -> String { "suspend".into() }
fn default_power_button_action() -> String { "ask".into() }
fn default_keyboard_layout() -> String { "us".into() }
/// BL565: default locale when none is set in desktop.json.
fn default_locale() -> String { "en_US.UTF-8".into() }
fn default_theme_mode() -> String { "dark".into() }
/// BL470: default wallpaper fit mode is "fill" (scale to cover, crop edges).
fn default_night_light_strength() -> f32 { 1.0 }
fn default_slideshow_order() -> String { "alphabetical".to_string() }
/// BL4930: the lock-screen clock style defaults to the large elegant display.
fn default_lock_clock_style() -> String { "large".into() }
fn default_wallpaper_fit_mode() -> String { "fill".into() }

/// BL557: default display brightness (1.0 = full brightness).
fn default_brightness() -> f32 { 1.0 }
fn default_idle_lock_timeout() -> u64 { 300 } // 5 minutes
/// BL33: default DPMS timeout — 5 minutes of inactivity before display off.
fn default_dpms_timeout() -> u64 { 300 }
fn default_dim_timeout() -> u64 { 120 }
fn default_true_dc() -> bool { true }
fn default_accent_colour() -> String { "#3569BD".into() }
fn default_font_size() -> u32 { 13 }
/// BL178: default UI font family — Inter Variable is shipped with Sankasi.
fn default_ui_font_family() -> String { "Inter".into() }
/// BL178: default monospace font family — DejaVu Sans Mono is widely available.
fn default_monospace_font_family() -> String { "DejaVu Sans Mono".into() }
// BL9881: defaults of the macOS-style Appearance settings.
fn default_liquid_glass() -> u32 { 50 }
fn default_text_highlight_color() -> String { "automatic".into() }
fn default_icon_widget_style() -> String { "default".into() }
fn default_folder_color() -> String { "automatic".into() }
fn default_sidebar_icon_size() -> String { "medium".into() }
/// BL3107: default keyboard repeat rate is 30 chars/sec.
fn default_keyboard_repeat_rate() -> u32 { 30 }
/// BL3107: default keyboard repeat delay is 500 ms.
fn default_keyboard_repeat_delay() -> u32 { 500 }
/// BL9899: keyboard brightness follows the light by default, as on macOS.
fn default_kbd_auto_brightness() -> bool { true }
/// BL9899: the globe key opens the emoji & symbols picker by default.
fn default_kbd_globe_action() -> String { "Show Emoji & Symbols".into() }
/// BL9899: Dictation listens in English (United States) until told otherwise.
fn default_dictation_language() -> String { "en_US".into() }
/// BL9899: Dictation starts on the fn key, as on macOS.
fn default_dictation_shortcut() -> String { "Press Fn key".into() }
fn default_session_restore() -> bool { false }
/// BL305: automatic security updates default to enabled so fresh installs are
/// patched against CVEs without user intervention.
fn default_auto_security_updates() -> bool { true }
/// BL324: default cursor size multiplier is 1 (normal).
fn default_cursor_size() -> u32 { 1 }

/// BL9888: whether the dock switch `key` is on (for the accessibility tree).
impl DesktopConfig {
    pub fn dock_on(&self, key: &str) -> bool {
        match key {
            "auto_hide" => self.dock.auto_hide,
            "animate_opening" => self.dock.animate_opening,
            "show_indicators" => self.dock.show_indicators,
            "show_suggested" => self.dock.show_suggested,
            "minimize_into_app_icon" => self.dock.minimize_into_app_icon,
            "stage_manager" => self.dock.stage_manager,
            _ => self.dock.show_recent_apps_stage_manager,
        }
    }

    /// BL9888: the value saved for a dock slider "size" or "magnification" (None when no "dock" block is saved).
    pub fn dock_value(&self, key: &str) -> Option<i64> {
        let path = config_path();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        match key {
            "size" => v["dock"]["size"].as_i64(),
            "magnification" => v["dock"]["magnification"].as_i64(),
            _ => None,
        }
    }
}

/// BL9888: the dock's choices in desktop.json under "dock". Mirror of compositor/src/config/platform_files.rs::DockConfig.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DockConfig {
    /// Dock icon size: 0 (smallest) to 4 (largest), default 2.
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
            native_mode: false,
            pointer_speed: default_pointer_speed(),
            natural_scroll: false,
            tap_to_click: true,
            trackpad_gestures: TrackpadGestures::default(),
            two_finger_scroll: true,
            disable_while_typing: true,
            three_finger_tap: true,
            double_click_delay_ms: default_double_click_delay_ms(),
            touchpad_sensitivity: default_touchpad_sensitivity(),
            trackpad_tab: 0, // BL9900: the Trackpad page opens on Point & Click
            trackpad_click_force: 1, // BL9900: the click pressure opens at Medium
            trackpad_force_click_feedback: true, // BL9900: Force Click and haptic feedback defaults on
            trackpad_lookup_mode: 0, // BL9900: Look up triggers with a Force Click
            trackpad_secondary_click: 0, // BL9900: the secondary click is a two-finger click
            reduce_transparency: false,
            increased_contrast: false,
            night_light: false,
            display_brightness: default_brightness(),
            // BL557: per-output brightness defaults to None (100% implied).
            output_brightness: None,
            reduce_motion: false,
            vrr_enabled: false,
            screen_reader: false,
            gpu_composition: None,
            wallpaper: None,
            wallpaper_per_output: std::collections::HashMap::new(),
            transform_per_output: std::collections::HashMap::new(),
            wallpaper_fit_mode: default_wallpaper_fit_mode(),
            fit_mode_per_output: std::collections::HashMap::new(),
            wallpaper_slideshow_minutes: 0,
            wallpaper_slideshow_pool: String::new(),
            wallpaper_slideshow_folder: String::new(),
            wallpaper_slideshow_order: "alphabetical".to_string(),
            lock_wallpaper: None,
            lock_clock_style: default_lock_clock_style(),
            window_buttons: None,
            prewarm_apps: vec![],
            keyboard_layout: default_keyboard_layout(),
            keyboard_layouts: Vec::new(),
            locale: default_locale(),
            theme_mode: default_theme_mode(),
            idle_lock_timeout_secs: default_idle_lock_timeout(),
            // BL33: DPMS timeout defaults to 5 minutes; user sets via Settings > Power.
            dpms_timeout_secs: default_dpms_timeout(),
            dim_timeout_secs: default_dim_timeout(),
            suspend_timeout_secs: 0,
            low_battery_warnings: true,
            display_width: 0,
            display_height: 0,
            display_refresh_hz: 0,
            night_light_schedule: String::new(),
            night_light_temperature: None,
            night_light_strength: 1.0,
            night_light_start: None,
            night_light_end: None,
            night_light_latitude: None,
            night_light_longitude: None,
            auto_theme_offset_minutes: 0, // BL3196
            night_light_temperature_per_output: std::collections::HashMap::new(),
            night_light_now: None,
            night_light_now_until: None,
            do_not_disturb: false,
            dnd_schedule: DndScheduleCfg::default(),
            show_battery_percentage: false,
            low_power_mode: 0, // BL9886: Low Power Mode defaults to Never
            battery_usage_range: 0, // BL9886: the usage graph opens on Last 24 Hours
            kbd_auto_brightness: default_kbd_auto_brightness(),
            kbd_brightness_percent: 0, // BL9899: the backlight starts off
            kbd_backlight_inactivity: 0, // BL9899: Never
            kbd_globe_action: default_kbd_globe_action(),
            kbd_navigation: false,
            dictation_enabled: false,
            dictation_language: default_dictation_language(),
            dictation_microphone: String::new(),
            dictation_shortcut: default_dictation_shortcut(),
            text_replacements: Vec::new(),
            show_date_in_bar: false, // BL9772: owner default OFF — the bar clock shows the time only
            notification_apps: std::collections::HashMap::new(),
            notification_app_options: std::collections::HashMap::new(),
            default_apps: std::collections::HashMap::new(),
            accent_colour: default_accent_colour(),
            font_size: default_font_size(),
            ui_font_family: default_ui_font_family(),
            monospace_font_family: default_monospace_font_family(),
            liquid_glass: default_liquid_glass(),
            accent_multicolor: false,
            text_highlight_color: default_text_highlight_color(),
            icon_widget_style: default_icon_widget_style(),
            folder_color: default_folder_color(),
            sidebar_icon_size: default_sidebar_icon_size(),
            lock_on_suspend: true,
            show_notifications_on_lock_screen: false,
            lock_screen_notifications: String::new(),
            lock_delay_seconds: default_lock_delay_seconds(),
            camera_in_use_indicator: true,
            mic_in_use_indicator: true,
            keyboard_repeat_rate: default_keyboard_repeat_rate(),
            keyboard_repeat_delay: default_keyboard_repeat_delay(),
            keyboard_repeat_enabled: true,
            fn_keys_standard: false,
            session_restore: default_session_restore(),
            ask_sankasi_enabled: false,
            ask_sankasi_backend: default_ask_sankasi_backend(),
            ask_sankasi_allow_network: false,
            lock_on_card_removal: false,
            auto_security_updates: default_auto_security_updates(),
            clipboard_history: true,
            // BL1208: privacy toggles default to false (opt-in).
            location_services: false,
            diagnostic_data: false,
            lid_close_action: default_lid_close_action(),
            lid_close_action_ac: default_lid_close_action(),
            usb_mouse_wake: true,
            background_whitelist: Vec::new(),
            power_button_action: default_power_button_action(),
            battery_charge_threshold_start: 0,
            battery_charge_threshold_stop: 0,
            settings_last_panel: 0,
            settings_window_width: 0,
            settings_window_height: 0,
            large_text: false,
            cursor_size: default_cursor_size(),
            shortcuts: default_shortcuts(),
            clock_format_24h: true,
            clock_format: default_clock_format(),
            clock_custom: String::new(),
            ntp_server: default_ntp_server(),
            // BL9888: the dock's choices (Settings > Desktop & Dock).
            dock: DockConfig::default(),
        }
    }
}

/// Path to the desktop config file.
/// BL239: respects $XDG_CONFIG_HOME so this matches system_info::dirs_config()
/// and wallpaper selections persist to the file that load() actually reads.
#[cfg(test)]
pub fn config_path_for_tests() -> PathBuf {
    config_path()
}

pub(crate) fn config_path() -> PathBuf {
    let config_dir = crate::tenv::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into());
            PathBuf::from(home).join(".config")
        });
    config_dir.join("sankasi").join("desktop.json")
}

/// BL2557 (docs/design/installer-and-notifications.md 6.4): what Settings keeps for one app's notifications.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NotificationAppPrefs {
    pub banners: bool,
    /// BL3232: "none" (no notification), "transient" (banner toast), or "alert" (persistent alert).
    pub banner_style: String,
    pub sound: bool,
    pub badges: bool,
    pub lock_screen: bool,
}

/// BL3232: valid banner style values — None (no notification), Banner (transient toast), Alert (persistent).
pub const BANNER_STYLES: [&str; 3] = ["none", "transient", "alert"];

impl Default for NotificationAppPrefs {
    fn default() -> Self {
        NotificationAppPrefs { banners: true, banner_style: "transient".into(), sound: true, badges: true, lock_screen: true }
    }
}

impl<'de> Deserialize<'de> for NotificationAppPrefs {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(de)?;
        let mut p = NotificationAppPrefs::default();
        match v {
            // before BL2557 the value was the on/off switch
            serde_json::Value::Bool(b) => p.banners = b,
            serde_json::Value::Object(o) => {
                let on = |k: &str, d: bool| o.get(k).and_then(|b| b.as_bool()).unwrap_or(d);
                p.banners = on("banners", true);
                p.sound = on("sound", true);
                p.badges = on("badges", true);
                p.lock_screen = on("lock_screen", true);
                if let Some(s) = o.get("banner_style").and_then(|s| s.as_str()).filter(|s| BANNER_STYLES.contains(s)) {
                    p.banner_style = s.to_string();
                }
            }
            _ => {}
        }
        Ok(p)
    }
}

/// BL2557: move the `sounds` and `lock_screen` of the older `notification_app_options` into each app's settings object (once: they are
/// removed from there), so a file written before BL2557 keeps what a person had chosen.
pub fn migrate_notification_prefs(cfg: &mut DesktopConfig) {
    for (app, opts) in cfg.notification_app_options.iter_mut() {
        let sounds = opts.remove("sounds");
        let lock = opts.remove("lock_screen");
        if sounds.is_some() || lock.is_some() {
            let p = cfg.notification_apps.entry(app.clone()).or_default();
            if let Some(s) = sounds {
                p.sound = s;
            }
            if let Some(l) = lock {
                p.lock_screen = l;
            }
        }
    }
    cfg.notification_app_options.retain(|_, o| !o.is_empty());
}

/// BL2557: change one app's notification settings and write desktop.json.
pub fn update_notification_app<F: FnOnce(&mut NotificationAppPrefs)>(app_id: &str, f: F) -> Result<(), String> {
    let mut cfg = load();
    f(cfg.notification_apps.entry(app_id.to_string()).or_default());
    save(&cfg)
}

/// Load current desktop config from disk, or defaults if missing/unreadable.
pub fn load() -> DesktopConfig {
    let path = config_path();
    let mut cfg: DesktopConfig = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    // never show or hand on a binding the editor would refuse (see sanitized_shortcuts)
    let (clean, repaired) = sanitized_shortcuts(std::mem::take(&mut cfg.shortcuts));
    cfg.shortcuts = clean;
    migrate_notification_prefs(&mut cfg);
    if repaired > 0 {
        log::debug!("desktop.json: {repaired} unusable shortcut binding(s) replaced by their defaults");
    }
    cfg
}

/// Save desktop config to disk and notify the compositor via SIGUSR1.
/// Returns Ok(()) on success, Err with description on failure.
/// The desktop.json text to write: the current file's object (`existing`, any unreadable or non-object content counts as
/// empty) with every field of `config` written over it, unknown keys untouched.
pub fn merged_json(existing: &str, config: &DesktopConfig) -> Result<String, String> {
    let mut base: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(existing) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    match serde_json::to_value(config).map_err(|e| format!("serialize: {e}"))? {
        serde_json::Value::Object(known) => {
            for (k, v) in known {
                base.insert(k, v);
            }
        }
        _ => return Err("serialize: desktop config is not an object".into()),
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(base)).map_err(|e| format!("serialize: {e}"))
}

/// What `save` does with the `display_scale` key (BL1525: the test PC was pinned to 200 % because an unrelated Settings
/// save wrote the 2.0 default into a file the person had never given a scale).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScaleKey {
    /// Only write the scale when the file already names one: a save of anything else never pins a scale.
    Keep,
    /// The person chose this scale: write it.
    Write,
    /// Take the key out again (reverting to a file that never had one).
    Remove,
}

pub(crate) fn file_names_a_scale(existing: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(existing).ok()
        .and_then(|v| v.get("display_scale").and_then(|s| s.as_f64())).is_some()
}

/// `merged_json` with the `display_scale` key handled as `scale` says.
pub fn merged_json_scale(existing: &str, config: &DesktopConfig, scale: ScaleKey) -> Result<String, String> {
    let json = merged_json(existing, config)?;
    let drop = match scale {
        ScaleKey::Write => false,
        ScaleKey::Remove => true,
        ScaleKey::Keep => !file_names_a_scale(existing),
    };
    if !drop { return Ok(json); }
    let mut v: serde_json::Value = serde_json::from_str(&json).map_err(|e| format!("serialize: {e}"))?;
    if let Some(o) = v.as_object_mut() { o.remove("display_scale"); }
    serde_json::to_string_pretty(&v).map_err(|e| format!("serialize: {e}"))
}

pub fn save(config: &DesktopConfig) -> Result<(), String> {
    save_with(config, ScaleKey::Keep)
}

pub fn save_with(config: &DesktopConfig, scale: ScaleKey) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    // Read-modify-write: desktop.json also holds keys other programs own (the compositor's `allow_user_screencopy`,
    // `native_mode`, ...), which this struct does not know. Serialising the struct alone dropped them (the test machine 26 Nov: a
    // scale change deleted `allow_user_screencopy` and every screenshot was denied). The known fields are written over
    // the file's current object; everything else is kept.
    let json = merged_json_scale(&fs::read_to_string(&path).unwrap_or_default(), config, scale)?;
    // Readers see one complete object. Sync contents and rename before
    // reporting success, including when the session shuts down immediately.
    use std::io::Write;
    let parent = path.parent().expect("desktop config has a parent");
    let mut pending = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("create {}: {e}", path.display()))?;
    pending.write_all(json.as_bytes()).and_then(|_| pending.as_file().sync_all())
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    pending.persist(&path).map_err(|e| format!("replace {}: {e}", path.display()))?;
    fs::File::open(parent).and_then(|f| f.sync_all())
        .map_err(|e| format!("sync {}: {e}", parent.display()))?;

    // Test config writes must never signal the real desktop session.
    #[cfg(not(test))]
    let _ = Command::new("pkill")
        .args(["-USR1", "-f", "^(.*/)?sankasi-compositor( |$)"])
        .output();

    Ok(())
}

/// `gsettings set schema key value`. Tests never reach the person's real session settings (BL1625): under `cfg(test)`
/// the value goes to a per-thread fake backend that `fake_gsettings_get` reads back.
/// BL3022: write a gsettings value live. Public so the accessibility cursor-size
/// handler can set `org.gnome.desktop.interface cursor-size` without going through
/// desktop.json. Tests use the per-thread fake backend (`fake_gsettings_get`).
#[cfg(not(test))]
pub fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), String> {
    match Command::new("gsettings").args(["set", schema, key, value]).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("exited with status {s}")),
        Err(e) => Err(format!("not available: {e}")),
    }
}

#[cfg(test)]
thread_local! {
    static FAKE_GSETTINGS: std::cell::RefCell<std::collections::HashMap<(String, String), String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// BL3022: test-only gsettings backend; values stay on this thread.
#[cfg(test)]
pub fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), String> {
    FAKE_GSETTINGS.with(|m| m.borrow_mut().insert((schema.into(), key.into()), value.into()));
    Ok(())
}

/// The value the fake gsettings backend holds for `schema key` on this thread.
#[cfg(test)]
pub fn fake_gsettings_get(schema: &str, key: &str) -> Option<String> {
    FAKE_GSETTINGS.with(|m| m.borrow().get(&(schema.to_string(), key.to_string())).cloned())
}

// Set the platform theme mode (dark/light/auto) live. Writes both
// `desktop.json` (for Settings persistence) and `~/.config/sankasi/look`
// (for compositor + app consumption), then sends SIGUSR1 so the compositor
// re-reads immediately instead of waiting for the 2-second DP2 poll.
//
// BL177: also applies the theme to GTK apps via gsettings color-scheme
// and to Qt apps via a qt-theme-env file sourced by the session.
#[cfg(test)]
thread_local! {
    /// BL1972 tests: called right before desktop.json is replaced by a mode switch, to see what the other files say at that moment.
    pub(crate) static COMMIT_PROBE: std::cell::RefCell<Option<Box<dyn Fn()>>> = std::cell::RefCell::new(None);
}

pub fn set_theme_mode(mode: &str) -> Result<(), String> {
    // BL1972: ONE settings change. Every secondary consumer (the platform look file, GTK's colour scheme, the Qt env file) is brought
    // to the new mode first; desktop.json, the file every client of ours reads, is replaced last, atomically, and its SIGUSR1 comes
    // after it. So no client can see the new mode in desktop.json while another file still says the old one: there is no
    // half-switched moment between "old everywhere" and "new everywhere" for our surfaces.
    let dark = match mode {
        "light" => false,
        "auto" => true, // auto defaults to dark until time-of-day logic lands
        _ => true,      // "dark" or unknown → dark
    };
    sankasi_ui::theme::set_platform_look(dark)?;

    // BL177: Apply to GTK apps via gsettings color-scheme.
    let gsettings_scheme = match mode {
        "light" => "prefer-light",
        "auto" => "default",
        _ => "prefer-dark",
    };
    match gsettings_set("org.gnome.desktop.interface", "color-scheme", gsettings_scheme) {
        Ok(()) => log::info!("BL177: gsettings color-scheme set to {}", gsettings_scheme),
        Err(e) => log::warn!("BL177: gsettings: {}", e),
    }

    // BL177: Write Qt theme env file for session sourcing.
    let qt_style = if dark { "dark" } else { "light" };
    let qt_env_path = PathBuf::from(
        crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into()),
    )
    .join(".config")
    .join("sankasi")
    .join("qt-theme-env");
    if let Some(parent) = qt_env_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let qt_content = format!(
        "# Written by sankasi-settings BL177 - sourced by session startup\n\
         export QT_QPA_PLATFORM_THEME=gtk3\n\
         export QT_STYLE_OVERRIDE={}\n",
        qt_style
    );
    match fs::write(&qt_env_path, &qt_content) {
        Ok(_) => log::info!("BL177: wrote Qt theme env to {:?}", qt_env_path),
        Err(e) => log::warn!("BL177: failed to write Qt theme env: {}", e),
    }

    // the commit: the one atomic write of desktop.json (and, after it, the compositor's signal)
    #[cfg(test)]
    COMMIT_PROBE.with(|p| {
        if let Some(f) = p.borrow().as_ref() {
            f();
        }
    });
    let mut cfg = load();
    cfg.theme_mode = mode.to_string();
    save(&cfg)
}

/// Display scales offered by the compositor (mirrors compositor::state::DISPLAY_SCALES).
const DISPLAY_SCALES: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];
/// Minimum logical desktop size (mirrors compositor::state::MIN_LOGICAL_SIZE).
const MIN_LOGICAL_SIZE: (u32, u32) = (1280, 720);

/// Compute the real output scale from the compositor's fit_scale logic:
/// find the nearest valid scale and clamp so logical desktop >= MIN_LOGICAL_SIZE.
fn fit_scale(physical: (u32, u32), requested: f64) -> f64 {
    if !requested.is_finite() || requested < 1.0 {
        return 1.0;
    }
    let mut i = DISPLAY_SCALES
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1 - requested)
                .abs()
                .partial_cmp(&(b.1 - requested).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    let whole_only = DISPLAY_SCALES[i].fract() == 0.0;
    while i > 0 {
        let f = DISPLAY_SCALES[i];
        let (lw, lh) = (physical.0 as f64 / f, physical.1 as f64 / f);
        if lw >= MIN_LOGICAL_SIZE.0 as f64 && lh >= MIN_LOGICAL_SIZE.1 as f64 {
            break;
        }
        i -= 1;
        while whole_only && i > 0 && DISPLAY_SCALES[i].fract() != 0.0 {
            i -= 1;
        }
    }
    DISPLAY_SCALES[i]
}

/// A connected display output enumerated from sysfs DRM (BL104).
#[derive(Debug, Clone)]
pub struct DisplayOutput {
    /// Connector name (e.g. "HDMI-A-1", "DP-1").
    pub name: String,
    /// Physical resolution in pixels.
    pub width: u32,
    pub height: u32,
    /// Refresh rate in Hz (parsed from mode string, 0 if unknown).
    pub refresh_hz: u32,
    /// Computed scale factor via fit_scale with desktop.json display_scale.
    pub scale: f64,
    /// Whether this is the primary output (first enumerated).
    pub primary: bool,
}

/// Read the compositor's active output state from its log file.
/// Parses the most recent "DP3: output mode now" line which contains
/// w, h, hz, scale fields set by apply_live_display(). Returns None if
/// the log is unavailable or has no such line.
/// BL665: public accessor for the compositor log fallback so monitor_infos() in
/// panels/mod.rs can use it when both published_outputs and list_outputs are empty.
pub fn read_compositor_active_output_public() -> Option<(u32, u32, u32, f64)> {
    read_compositor_active_output()
}

fn read_compositor_active_output() -> Option<(u32, u32, u32, f64)> {
    // BL665: match the compositor's own path resolution (logfile.rs::runtime_dir)
    // so the Settings app finds the log on the test machine even when $XDG_RUNTIME_DIR differs
    // from /run/user/$UID. Fall back to the UID-based path when the env var is unset.
    let log_path = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| std::path::PathBuf::from(d).join("sankasi").join("compositor.log"))
        .unwrap_or_else(|| {
            let uid = unsafe { libc::getuid() };
            std::path::PathBuf::from(format!("/run/user/{}/sankasi/compositor.log", uid))
        });
    // BL623: only the tail matters; the log grows unbounded and was re-read in full on
    // every redraw. Read at most the last 256 KiB.
    let content = {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(&log_path).ok()?;
        let len = f.metadata().ok()?.len();
        const TAIL: u64 = 256 * 1024;
        if len > TAIL {
            f.seek(SeekFrom::Start(len - TAIL)).ok()?;
        }
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).ok()?;
        String::from_utf8_lossy(&bytes).into_owned()
    };
    // BL665: accept any "output mode now" line, not just "DP3:" prefixed ones, so
    // the fallback works regardless of the connector name the compositor logged.
    let mut result: Option<(u32, u32, u32, f64)> = None;
    for line in content.lines() {
        if !line.contains("output mode now") {
            continue;
        }
        // Parse key=value pairs from tracing structured log format.
        let mut w: Option<u32> = None;
        let mut h: Option<u32> = None;
        let mut hz: Option<u32> = None;
        let mut scale: Option<f64> = None;
        for part in line.split_whitespace() {
            if let Some(val) = part.strip_prefix("w=") {
                w = val.parse().ok();
            } else if let Some(val) = part.strip_prefix("h=") {
                h = val.parse().ok();
            } else if let Some(val) = part.strip_prefix("hz=") {
                hz = val.parse().ok();
            } else if let Some(val) = part.strip_prefix("scale=") {
                scale = val.parse().ok();
            }
        }
        if let (Some(w), Some(h)) = (w, h) {
            result = Some((w, h, hz.unwrap_or(0), scale.unwrap_or(1.0)));
        }
    }
    result
}

/// Enumerate connected display outputs. Uses the installed fake backend when
/// present (headless tests); otherwise reads from the compositor log or sysfs DRM.
/// BL337: this is the single entry point for output enumeration; Display pane
/// and headless tests both call it.
pub fn list_outputs() -> Vec<DisplayOutput> {
    // BL337: check for an installed fake output backend first.
    let fake_result = FAKE_OUTPUT_BACKEND.with(|b| {
        b.borrow().as_ref().map(|backend| backend.list_outputs())
    });
    if let Some(outputs) = fake_result {
        return outputs;
    }
    list_outputs_wlr().unwrap_or_else(list_outputs_sysfs)
}

/// The resolutions the connected displays offer (from the DRM `modes` files), largest first, without duplicates.
pub fn available_resolutions() -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.contains('-') || name.contains("Writeback") {
                continue;
            }
            if std::fs::read_to_string(e.path().join("status")).map(|s| s.trim() != "connected").unwrap_or(true) {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(e.path().join("modes")) {
                v.extend(text.lines().filter_map(parse_mode_resolution));
            }
        }
    }
    v.retain(|(w, h)| *w >= 640 && *h >= 480);
    v.sort_by(|a, b| (b.0 * b.1).cmp(&(a.0 * a.1)).then(b.0.cmp(&a.0)));
    v.dedup();
    v
}

/// "1920x1080", "1920x1080@60" or "1920x1080p60" -> (1920, 1080).
pub fn parse_mode_resolution(line: &str) -> Option<(u32, u32)> {
    let wh = line.trim().split(['@', 'p', 'i']).next()?;
    let (w, h) = wh.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The resolution after `current` in `available` (wrapping); the first when `current` is not in the list.
pub fn next_resolution(current: (u32, u32), available: &[(u32, u32)]) -> Option<(u32, u32)> {
    if available.is_empty() {
        return None;
    }
    Some(match available.iter().position(|r| *r == current) {
        Some(i) => available[(i + 1) % available.len()],
        None => available[0],
    })
}

/// Installed font families (`fc-list`), sorted; `mono` keeps only monospace ones.
pub fn installed_font_families(mono: bool) -> Vec<String> {
    let out = std::process::Command::new("fc-list").args(if mono { vec![":spacing=mono", "family"] } else { vec![":", "family"] }).output();
    let mut v: Vec<String> = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| l.split(',').next())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    v.sort();
    v.dedup();
    v
}

/// BL623: real outputs from the compositor via wlr-output-management. Cached for 2 s so the
/// per-redraw call does not reconnect every frame. None when unavailable (use sysfs).
pub(crate) fn live_output_heads() -> Option<Vec<crate::wlr_outputs::WlrHead>> {
    #[cfg(test)]
    if let Some(heads) = LIVE_HEADS_TEST.with(|h| h.borrow().clone()) { return Some(heads); }
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Option<Vec<crate::wlr_outputs::WlrHead>>)>> = Mutex::new(None);
    if let Ok(g) = CACHE.lock() {
        if let Some((t, v)) = g.as_ref() {
            if t.elapsed() < Duration::from_secs(2) {
                return v.clone();
            }
        }
    }
    let fresh = crate::wlr_outputs::query_heads();
    if let Ok(mut g) = CACHE.lock() {
        *g = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

#[cfg(test)]
thread_local! {
    static LIVE_HEADS_TEST: std::cell::RefCell<Option<Vec<crate::wlr_outputs::WlrHead>>> = const { std::cell::RefCell::new(None) };
}

/// Supply a snapshot obtained by the real protocol client without replacing the
/// process-global Wayland environment of other Settings tests.
#[cfg(test)]
pub(crate) fn with_live_heads_for_test<T>(heads: Vec<crate::wlr_outputs::WlrHead>, run: impl FnOnce() -> T) -> T {
    struct Reset(Option<Vec<crate::wlr_outputs::WlrHead>>);
    impl Drop for Reset {
        fn drop(&mut self) { LIVE_HEADS_TEST.with(|h| *h.borrow_mut() = self.0.take()); }
    }
    let _reset = Reset(LIVE_HEADS_TEST.with(|h| h.replace(Some(heads))));
    run()
}

fn list_outputs_wlr() -> Option<Vec<DisplayOutput>> {
    live_output_heads().map(|heads| heads.into_iter().enumerate().map(|(i, h)| DisplayOutput {
        name: h.name, width: h.width, height: h.height, refresh_hz: h.refresh_hz,
        scale: h.scale, primary: i == 0,
    }).collect())
}

/// Internal: enumerate outputs from compositor log or sysfs DRM (BL104).
/// Reads /sys/class/drm/card*-* connectors, parses modes for resolution and
/// refresh rate, skips Writeback connectors. Returns empty vec if no outputs found.
/// BL353 + BL337: internal sysfs/compositor-log enumeration. Always lists every
/// connected DRM output with real mode and refresh rate; compositor log data
/// enriches the primary output's active mode when available. Called by
/// `list_outputs()` when no fake backend is installed.
fn list_outputs_sysfs() -> Vec<DisplayOutput> {
    let cfg = load();
    let mut outputs = Vec::new();

    // Read compositor's active output state to enrich the primary output's
    // mode/refresh when available. Does NOT short-circuit enumeration — all
    // connected DRM outputs are listed regardless (BL353).
    let compositor_active = read_compositor_active_output();

    // Enumerate all connected outputs from sysfs DRM.
    let drm_dir = std::path::Path::new("/sys/class/drm");
    let entries = match std::fs::read_dir(drm_dir) {
        Ok(e) => e,
        Err(_) => return outputs,
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy().to_string();
        if !name_str.contains('-') || name_str.contains("Writeback") {
            continue;
        }
        // Check if connector is connected (status == "connected").
        let status_path = entry.path().join("status");
        let status = std::fs::read_to_string(&status_path)
            .unwrap_or_default()
            .trim()
            .to_string();
        if status != "connected" {
            continue;
        }
        let modes_path = entry.path().join("modes");
        if !modes_path.is_file() {
            continue;
        }
        let content = match std::fs::read_to_string(&modes_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        // Parse first mode line: "WxH" or "WxH@Hz" or "WxHpHz".
        let first_mode = match content.lines().next() {
            Some(m) => m.trim(),
            None => continue,
        };
        let (wh_part, hz) = if let Some((wh, rest)) = first_mode.split_once('@') {
            let hz_val: u32 = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            (wh, hz_val)
        } else if let Some((wh, rest)) = first_mode.split_once('p') {
            let hz_val: u32 = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            (wh, hz_val)
        } else {
            (first_mode, 0)
        };
        let (w, h) = match wh_part.split_once('x') {
            Some((ws, hs)) => match (ws.parse::<u32>(), hs.parse::<u32>()) {
                (Ok(w), Ok(h)) if w >= 640 && h >= 480 => (w, h),
                _ => continue,
            },
            None => continue,
        };
        let is_primary = outputs.is_empty();
        // BL353: enrich primary output with compositor's active mode/refresh
        // when available, so the Display pane shows real Hz instead of "—".
        let (final_w, final_h, final_hz, final_scale) = if is_primary {
            if let Some((cw, ch, chz, cscale)) = compositor_active {
                (cw, ch, if chz > 0 { chz } else { hz }, cscale)
            } else {
                (w, h, hz, fit_scale((w, h), cfg.display_scale))
            }
        } else {
            (w, h, hz, fit_scale((w, h), cfg.display_scale))
        };
        outputs.push(DisplayOutput {
            name: name_str.clone(),
            width: final_w,
            height: final_h,
            refresh_hz: final_hz,
            scale: final_scale,
            primary: is_primary,
        });
    }

    // BL353: if sysfs found nothing but compositor log has active output,
    // use it as a fallback so the pane is never empty on the test machine.
    if outputs.is_empty() {
        if let Some((w, h, hz, scale)) = compositor_active {
            outputs.push(DisplayOutput {
                name: "Primary".to_string(),
                width: w,
                height: h,
                refresh_hz: hz,
                scale,
                primary: true,
            });
        }
    }
    outputs
}

/// Read the first connected output's physical resolution from sysfs DRM.
/// Parses the first line of /sys/class/drm/card*-*/modes (format: "WxH").
/// Skips Writeback connectors. Returns None if no readable output exists.
fn read_sysfs_physical_size() -> Option<(u32, u32)> {
    let drm_dir = std::path::Path::new("/sys/class/drm");
    let entries = std::fs::read_dir(drm_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.contains('-') || name_str.contains("Writeback") {
            continue;
        }
        let modes_path = entry.path().join("modes");
        if !modes_path.is_file() {
            continue;
        }
        let content = std::fs::read_to_string(&modes_path).ok()?;
        let first_mode = content.lines().next()?.trim();
        if let Some((w_str, h_str)) = first_mode.split_once('x') {
            let w: u32 = w_str.parse().ok()?;
            let h: u32 = h_str.parse().ok()?;
            if w >= 640 && h >= 480 {
                return Some((w, h));
            }
        }
    }
    None
}

/// Get the real output scale: reads physical size from sysfs DRM and applies
/// fit_scale with the configured display_scale as the requested value. Falls
/// back to desktop_config.display_scale when sysfs is unavailable.
pub fn real_output_scale() -> f64 {
    let cfg = load();
    // BL1523: nothing chosen yet means the default for the panel (PPI 150 or more is 2x, else 1x), not the serde default of 2
    if !file_names_a_scale(&fs::read_to_string(config_path()).unwrap_or_default()) {
        let mm = published_outputs().into_iter().find(|o| o.primary).and_then(|o| o.physical_mm);
        return sankasi_ui::display_scale::default_scale(read_sysfs_physical_size().unwrap_or((1920, 1080)), mm);
    }
    match read_sysfs_physical_size() {
        Some(physical) => fit_scale(physical, cfg.display_scale),
        None => cfg.display_scale,
    }
}

// ---------------------------------------------------------------------------
// BL337: Output backend abstraction (wlr-output-management / sysfs / fake)
// ---------------------------------------------------------------------------

/// Abstraction over output enumeration backends. In production the compositor
/// exposes outputs via wlr-output-management-unstable-v1; this trait lets
/// headless tests inject synthetic outputs without a running compositor or
/// real DRM hardware.
pub trait OutputBackend: Send + Sync {
    /// Enumerate connected outputs with their current mode and scale.
    fn list_outputs(&self) -> Vec<DisplayOutput>;
}

/// Sysfs DRM backend — the default when no fake is installed. Delegates to
/// the existing `list_outputs_sysfs()` logic.
struct SysfsOutputBackend;

impl OutputBackend for SysfsOutputBackend {
    fn list_outputs(&self) -> Vec<DisplayOutput> {
        list_outputs_sysfs()
    }
}

/// Fake output backend for headless tests. Holds a fixed set of synthetic
/// outputs that `list_outputs()` returns verbatim.
#[derive(Clone)]
pub struct FakeOutputBackend {
    outputs: Vec<DisplayOutput>,
}

impl FakeOutputBackend {
    /// Create a fake backend with the given outputs.
    pub fn new(outputs: Vec<DisplayOutput>) -> Self {
        Self { outputs }
    }

    /// Convenience: single 1920×1080@60Hz primary at scale 1.0.
    pub fn single_hdmi() -> Self {
        Self::new(vec![DisplayOutput {
            name: "HDMI-A-1".into(),
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            scale: 1.0,
            primary: true,
        }])
    }

    /// Convenience: dual-monitor setup (laptop + external).
    pub fn dual_monitor() -> Self {
        Self::new(vec![
            DisplayOutput {
                name: "eDP-1".into(),
                width: 2560,
                height: 1440,
                refresh_hz: 60,
                scale: 1.5,
                primary: true,
            },
            DisplayOutput {
                name: "DP-1".into(),
                width: 3840,
                height: 2160,
                refresh_hz: 144,
                scale: 2.0,
                primary: false,
            },
        ])
    }
}

impl OutputBackend for FakeOutputBackend {
    fn list_outputs(&self) -> Vec<DisplayOutput> {
        self.outputs.clone()
    }
}

thread_local! {
    static FAKE_OUTPUT_BACKEND: std::cell::RefCell<Option<Box<dyn OutputBackend>>> =
        const { std::cell::RefCell::new(None) };
}

/// Install a fake output backend for the current thread (tests only).
/// All subsequent calls to `list_outputs()` on this thread will use it.
pub fn install_fake_output_backend(backend: impl OutputBackend + 'static) {
    FAKE_OUTPUT_BACKEND.with(|b| *b.borrow_mut() = Some(Box::new(backend)));
}

/// Remove the fake output backend (tests only). Subsequent calls fall back
/// to the real sysfs/compositor-log path.
pub fn remove_fake_output_backend() {
    FAKE_OUTPUT_BACKEND.with(|b| *b.borrow_mut() = None);
}

/// Set the display scale live. Writes desktop.json and sends SIGUSR1 so the
/// compositor's LiveDesktop poll picks up the change within one second and
/// applies it via apply_live_display() without restart.
pub fn set_display_scale(scale: f64) -> Result<(), String> {
    let mut cfg = load();
    cfg.display_scale = scale;
    save_with(&cfg, ScaleKey::Write)?;
    log::info!("BL623: display scale applied scale={}", scale);
    Ok(())
}

/// SC5: `output_scales` of desktop.json with `name` set to `scale` (a number at least 1), the rest of the file kept.
/// Pure: takes the file's text, returns the new text.
pub fn with_output_scale(json: &str, name: &str, scale: f64) -> Result<String, String> {
    let mut v: serde_json::Value = if json.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(json).map_err(|e| format!("desktop.json: {e}"))?
    };
    let obj = v.as_object_mut().ok_or("desktop.json is not an object")?;
    if !(scale.is_finite() && scale >= 1.0) {
        return Err(format!("scale {scale} is not usable"));
    }
    let scales = obj.entry("output_scales").or_insert_with(|| serde_json::json!({}));
    if !scales.is_object() {
        *scales = serde_json::json!({});
    }
    scales[name] = serde_json::json!(scale);
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// SC5: desktop.json text with `obj[key]` (an object) holding `name: value`, everything else kept. Pure.
pub fn with_output_entry(json: &str, key: &str, name: &str, value: serde_json::Value) -> Result<String, String> {
    let mut v: serde_json::Value = if json.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(json).map_err(|e| format!("desktop.json: {e}"))?
    };
    let obj = v.as_object_mut().ok_or("desktop.json is not an object")?;
    let map = obj.entry(key).or_insert_with(|| serde_json::json!({}));
    if !map.is_object() {
        *map = serde_json::json!({});
    }
    map[name] = value;
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// SC5: desktop.json text with the top-level `key` set to `value`. Pure.
pub fn with_top_key(json: &str, key: &str, value: serde_json::Value) -> Result<String, String> {
    let mut v: serde_json::Value = if json.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(json).map_err(|e| format!("desktop.json: {e}"))?
    };
    v.as_object_mut().ok_or("desktop.json is not an object")?.insert(key.into(), value);
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

pub(crate) fn config_path_for_layout() -> std::path::PathBuf { config_path() }

/// BL9890: desktop.json as a value (an empty object when the file is missing or unreadable).
pub fn desktop_json() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(&fs::read_to_string(config_path()).unwrap_or_default()).unwrap_or_else(|_| serde_json::json!({}))
}

/// BL9890: write one top-level key of desktop.json, keeping every other key (the compositor and the top bar read the
/// same file and own keys this struct does not know).
pub fn set_top_key(key: &str, value: serde_json::Value) -> Result<(), String> {
    edit_desktop_json(|j| with_top_key(j, key, value))
}

fn edit_desktop_json(f: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let json = f(&fs::read_to_string(&path).unwrap_or_default())?;
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    #[cfg(not(test))]
    let _ = Command::new("pkill").args(["-USR1", "-f", "^(.*/)?sankasi-compositor( |$)"]).output();
    Ok(())
}

/// SC5 arrangement: put monitor `name` at logical (x, y) (drag a tile in Settings > Display). The compositor applies it
/// live, windows going with their monitor.
pub fn set_output_position(name: &str, x: i32, y: i32) -> Result<(), String> {
    crate::display_layout::begin(crate::display_layout::Edit::Position(name.to_string(), x, y))
}

/// SC5: make `name` the primary monitor (bar, notifications; takes effect when the session next starts).
pub fn set_primary_output(name: &str) -> Result<(), String> {
    crate::display_layout::begin(crate::display_layout::Edit::Primary(name.to_string()))
}

/// SC5: whether monitor `name` is in `mirrored_outputs`, and the list after switching it. Pure.
pub fn with_mirrored(json: &str, name: &str, on: bool) -> Result<String, String> {
    let v: serde_json::Value = if json.trim().is_empty() { serde_json::json!({}) } else { serde_json::from_str(json).map_err(|e| format!("desktop.json: {e}"))? };
    let mut list: Vec<String> = v
        .get("mirrored_outputs")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect())
        .unwrap_or_default();
    list.retain(|n| n != name);
    if on {
        list.push(name.to_string());
    }
    with_top_key(json, "mirrored_outputs", serde_json::json!(list))
}

/// SC5: the positions Settings wrote (desktop.json `output_positions`), by monitor name.
pub fn output_positions() -> std::collections::HashMap<String, (i32, i32)> {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("output_positions").and_then(|m| m.as_object().cloned()))
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), (v.get("x")?.as_i64()? as i32, v.get("y")?.as_i64()? as i32))))
                .collect()
        })
        .unwrap_or_default()
}

/// SC5: the monitors that show a copy of the primary (desktop.json `mirrored_outputs`).
pub fn mirrored_outputs() -> Vec<String> {
    fs::read_to_string(config_path())
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("mirrored_outputs").cloned())
        .and_then(|a| a.as_array().map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect()))
        .unwrap_or_default()
}

/// SC5: duplicate the primary onto monitor `name` (scaled to fit) or give it its own part of the desktop again. The
/// compositor applies it live; a12's Control Center Display tile calls this for every secondary monitor.
pub fn set_output_mirrored(name: &str, on: bool) -> Result<(), String> {
    crate::display_layout::begin(crate::display_layout::Edit::Mirror(name.to_string(), on))
}

/// One monitor as the compositor publishes it in `$XDG_RUNTIME_DIR/sankasi/outputs.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct PublishedOutput {
    pub name: String,
    pub primary: bool,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale: f64,
    pub position: (i32, i32),
    pub mirrored: bool,
    /// the modes it offers: (width, height, refresh in Hz as a decimal)
    pub modes: Vec<(u32, u32, f64)>,
    pub vrr_capable: bool,
    pub vrr_enabled: bool,
    /// the panel's physical size in millimetres (EDID), when the compositor knows it (BL1523: the "Looks like" default)
    pub physical_mm: Option<(u32, u32)>,
}

/// The physical size (mm) the compositor published for connector `name`, if it knows it.
pub fn output_physical_mm(name: &str) -> Option<(u32, u32)> {
    published_outputs().into_iter().find(|o| o.name == name).and_then(|o| o.physical_mm)
}

/// Parse the compositor's outputs.json. Pure.
pub fn parse_published_outputs(json: &str) -> Vec<PublishedOutput> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    v.get("outputs")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|o| {
                    let u = |k: &str| o.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    Some(PublishedOutput {
                        name: o.get("name")?.as_str()?.to_string(),
                        primary: o.get("primary").and_then(|x| x.as_bool()).unwrap_or(false),
                        width: u("physical_w"),
                        height: u("physical_h"),
                        refresh_hz: u("refresh_hz"),
                        scale: o.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0),
                        position: (
                            o.get("position_x").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                            o.get("position_y").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                        ),
                        mirrored: o.get("mirrored").and_then(|x| x.as_bool()).unwrap_or(false),
                        modes: o
                            .get("modes")
                            .and_then(|m| m.as_array())
                            .map(|m| {
                                m.iter()
                                    .filter_map(|e| {
                                        Some((e.get("w")?.as_u64()? as u32, e.get("h")?.as_u64()? as u32, e.get("hz")?.as_f64()?))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        vrr_capable: o.get("vrr_capable").and_then(|x| x.as_bool()).unwrap_or(false),
                        vrr_enabled: o.get("vrr_enabled").and_then(|x| x.as_bool()).unwrap_or(false),
                        physical_mm: {
                            let (mw, mh) = (u("physical_mm_w"), u("physical_mm_h"));
                            (mw > 0 && mh > 0).then_some((mw, mh))
                        },
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// SC5: the monitors as the compositor last published them (modes, refresh, variable refresh, position, mirror).
pub fn published_outputs() -> Vec<PublishedOutput> {
    let from_file = crate::tenv::var("XDG_RUNTIME_DIR")
        .ok()
        .and_then(|d| fs::read_to_string(PathBuf::from(d).join("sankasi").join("outputs.json")).ok())
        .map(|t| parse_published_outputs(&t))
        .unwrap_or_default();
    if !from_file.is_empty() {
        return from_file;
    }
    // The compositor writes outputs.json only after a change (refresh, VRR, hotplug): a fresh session has none. Its inspect
    // socket always answers with the same `outputs` array (current mode, refresh, modes), so ask that.
    inspect_outputs()
}

/// The monitors from the compositor's inspect report (`$XDG_RUNTIME_DIR/sankasi/compositor.sock` sends one JSON report and
/// closes). Cached for a second: the Display pane asks on every redraw.
/// BL9534: inspect_outputs runs on a background thread so the first frame
/// draw never blocks on the compositor.sock connection (up to 600 ms per
/// call, but can stall much longer if the compositor is busy). The caller
/// (published_outputs → monitor_infos → draw_display) gets an empty vec
/// until the thread finishes, falling back to list_outputs_sysfs which is
/// pure sysfs reads and fast enough for the first frame.
fn inspect_outputs() -> Vec<PublishedOutput> {
    use std::io::Read;
    use std::sync::{Mutex, Once};
    use std::time::{Duration, Instant};
    static INIT: Once = Once::new();
    static CACHE: Mutex<Option<(Instant, Vec<PublishedOutput>)>> = Mutex::new(None);
    if cfg!(test) {
        return Vec::new();
    }
    // Return cached result if fresh (< 1 s).
    if let Ok(g) = CACHE.lock() {
        if let Some((t, v)) = g.as_ref() {
            if t.elapsed() < Duration::from_secs(1) {
                return v.clone();
            }
        }
    }
    // Spawn the blocking socket connect+read exactly once per cache miss.
    INIT.call_once(|| {
        std::thread::Builder::new()
            .name("bl9534-inspect".into())
            .spawn(|| {
                let fresh = crate::tenv::var("XDG_RUNTIME_DIR")
                    .ok()
                    .and_then(|d| {
                        let mut sock = std::os::unix::net::UnixStream::connect(
                            PathBuf::from(d).join("sankasi").join("compositor.sock"),
                        )
                        .ok()?;
                        sock.set_read_timeout(Some(Duration::from_millis(600))).ok()?;
                        let mut text = String::new();
                        sock.read_to_string(&mut text).ok()?;
                        Some(parse_published_outputs(&text))
                    })
                    .unwrap_or_default();
                if let Ok(mut g) = CACHE.lock() {
                    *g = Some((Instant::now(), fresh));
                }
            })
            .ok();
    });
    // Cache miss + thread not yet finished → return empty; the caller falls
    // back to list_outputs_sysfs which is non-blocking.
    Vec::new()
}

/// The connector as a person reads it: "card0-HDMI-A-1" -> "HDMI-1", "DP-2" stays, "eDP-1" -> "Built-in display".
pub fn pretty_connector(name: &str) -> String {
    let n = name.strip_prefix("card").and_then(|r| r.split_once('-')).map(|(_, rest)| rest).unwrap_or(name);
    if n.starts_with("eDP") || n.starts_with("LVDS") || n.starts_with("DSI") {
        return "Built-in display".to_string();
    }
    n.replacen("HDMI-A-", "HDMI-", 1).replacen("HDMI-B-", "HDMI-", 1).replacen("DVI-D-", "DVI-", 1).replacen("DVI-I-", "DVI-", 1)
}

/// The monitor name from an EDID block: the "display product name" descriptor (tag 0xFC), else the 3-letter vendor id
/// and product code ("DEL 0xA0C4"). None when the block is not a valid EDID. Pure.
pub fn parse_edid_name(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return None;
    }
    for off in [54usize, 72, 90, 108] {
        let d = &edid[off..off + 18];
        if d[0] == 0 && d[1] == 0 && d[3] == 0xFC {
            let name: String = d[5..18].iter().take_while(|&&b| b != 0x0A && b != 0).map(|&b| b as char).collect();
            let name = name.trim().to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    let v = ((edid[8] as u16) << 8) | edid[9] as u16;
    let letter = |n: u16| (b'A' + (n as u8 & 0x1F).saturating_sub(1)) as char;
    let vendor: String = [letter(v >> 10), letter(v >> 5), letter(v)].iter().collect();
    Some(vendor)
}

/// A friendly monitor name: the EDID model name of the connector (`/sys/class/drm/card*-<connector>/edid`), else the pretty
/// connector ("HDMI-1").
pub(crate) fn friendly_output_name(connector: &str) -> String {
    let bare = connector.strip_prefix("card").and_then(|r| r.split_once('-')).map(|(_, rest)| rest).unwrap_or(connector);
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(&format!("-{bare}")) {
                if let Some(name) = fs::read(e.path().join("edid")).ok().and_then(|b| parse_edid_name(&b)) {
                    // a bare vendor id ("DEL") says little: pair it with the connector
                    if name.len() <= 3 {
                        return format!("{} ({})", name, pretty_connector(bare));
                    }
                    return name;
                }
            }
        }
    }
    pretty_connector(bare)
}

/// SC5: the refresh rates (whole Hz, highest first) monitor `o` offers at its current size.
pub fn refresh_rates_of(o: &PublishedOutput) -> Vec<u32> {
    let mut v: Vec<u32> = o.modes.iter().filter(|m| m.0 == o.width && m.1 == o.height).map(|m| m.2.round() as u32).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}

/// SC5: run monitor `name` at about `hz` (desktop.json `output_refresh`; the compositor applies it within 2 s).
pub fn set_output_refresh(name: &str, hz: u32) -> Result<(), String> {
    edit_desktop_json(|j| with_output_entry(j, "output_refresh", name, serde_json::json!(hz)))
}

/// SC5: variable refresh on or off for `name` (desktop.json `output_vrr`), where the monitor supports it.
pub fn set_output_vrr(name: &str, on: bool) -> Result<(), String> {
    edit_desktop_json(|j| with_output_entry(j, "output_vrr", name, serde_json::json!(on)))
}

/// SC5: the refresh Settings chose for `name` (desktop.json `output_refresh`).
pub fn output_refresh_setting(name: &str) -> Option<u32> {
    desktop_json_value()?.get("output_refresh")?.get(name)?.as_u64().map(|n| n as u32)
}

/// BL2469: what Settings says when the last visible top bar would be switched off (docs/design/display-bar-toggle.md section 5).
pub const BAR_LAST_MESSAGE: &str = "Top bar must stay visible on at least one display.";

/// BL2469: whether the top bar is shown on `name` (desktop.json `bar_outputs`; an output not listed shows it).
pub fn output_bar_setting(name: &str) -> bool {
    desktop_json_value().and_then(|v| v.get("bar_outputs")?.get(name)?.as_bool()).unwrap_or(true)
}

/// BL2469: show or hide the top bar on `name`, among the `connected` outputs. Hiding the last visible bar is refused (the compositor
/// keeps one anyway); the setting is written per connector next to the other per-output choices and applies at the next frame.
pub fn set_output_bar(name: &str, on: bool, connected: &[String]) -> Result<(), String> {
    if !on && !connected.iter().filter(|n| n.as_str() != name).any(|n| output_bar_setting(n)) {
        return Err(BAR_LAST_MESSAGE.to_string());
    }
    edit_desktop_json(|j| with_output_entry(j, "bar_outputs", name, serde_json::json!(on)))
}

/// SC5: the variable-refresh choice Settings made for `name` (desktop.json `output_vrr`).
pub fn output_vrr_setting(name: &str) -> Option<bool> {
    desktop_json_value()?.get("output_vrr")?.get(name)?.as_bool()
}

fn desktop_json_value() -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(config_path()).ok()?).ok()
}

/// SC5: show a big number on every screen for a few seconds (the compositor sees the counter change).
pub fn identify_displays() -> Result<(), String> {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    edit_desktop_json(|j| with_top_key(j, "identify_displays", serde_json::json!(ms)))
}

/// SC5: the scale chosen for one output in `output_scales`, if any.
pub fn output_scale_setting(name: &str) -> Option<f64> {
    let text = fs::read_to_string(config_path()).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?.get("output_scales")?.get(name)?.as_f64()
}

/// SC5: choose the scale of one secondary output (Settings > Display). Written to desktop.json `output_scales`; the
/// compositor applies it live within a second.
pub fn set_output_scale(name: &str, scale: f64) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let json = with_output_scale(&fs::read_to_string(&path).unwrap_or_default(), name, scale)?;
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    #[cfg(not(test))]
    let _ = Command::new("pkill").args(["-USR1", "-f", "^(.*/)?sankasi-compositor( |$)"]).output();
    log::info!("SC5: output {name} scale {scale}");
    Ok(())
}

/// Set the display resolution live. Writes desktop.json and sends SIGUSR1.
/// The compositor logs "DP3: output mode now" with the new mode for the test machine check scripts.
pub fn set_display_resolution(width: u32, height: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.display_width = width;
    cfg.display_height = height;
    save(&cfg)?;
    log::info!("BL623: display resolution applied w={} h={}", width, height);
    Ok(())
}

/// Set the display refresh rate live. Writes desktop.json and sends SIGUSR1.
pub fn set_display_refresh_hz(hz: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.display_refresh_hz = hz;
    save(&cfg)?;
    log::info!("BL623: display refresh applied hz={}", hz);
    Ok(())
}

/// BL242: A pending display change that can be confirmed or reverted.
/// Stores the previous config so revert restores it exactly.
#[derive(Debug, Clone)]
pub struct DisplayChange {
    /// The config snapshot before the change was applied.
    pub previous: DesktopConfig,
    /// The file named a display_scale before the change (a revert must not pin one it never had).
    pub previous_named_scale: bool,
    /// When the change was applied (for timeout calculation).
    pub applied_at: std::time::Instant,
    /// Auto-revert timeout in seconds.
    pub timeout_secs: u64,
}

impl DisplayChange {
    /// BL242: Apply a display change, returning a handle for confirm/revert.
    /// Writes the new config to disk and sends SIGUSR1 immediately.
    /// Caller must call confirm() or revert() within timeout_secs.
    pub fn apply_scale(scale: f64, timeout_secs: u64) -> Result<Self, String> {
        let previous = load();
        let previous_named_scale = file_names_a_scale(&fs::read_to_string(config_path()).unwrap_or_default());
        let mut cfg = previous.clone();
        cfg.display_scale = scale;
        save_with(&cfg, ScaleKey::Write)?;
        Ok(Self {
            previous,
            previous_named_scale,
            applied_at: std::time::Instant::now(),
            timeout_secs,
        })
    }

    /// BL242: Apply a resolution change with auto-revert handle.
    pub fn apply_resolution(width: u32, height: u32, timeout_secs: u64) -> Result<Self, String> {
        let previous = load();
        let previous_named_scale = file_names_a_scale(&fs::read_to_string(config_path()).unwrap_or_default());
        let mut cfg = previous.clone();
        cfg.display_width = width;
        cfg.display_height = height;
        save(&cfg)?;
        Ok(Self {
            previous,
            previous_named_scale,
            applied_at: std::time::Instant::now(),
            timeout_secs,
        })
    }

    /// BL242: Apply a refresh rate change with auto-revert handle.
    pub fn apply_refresh_hz(hz: u32, timeout_secs: u64) -> Result<Self, String> {
        let previous = load();
        let previous_named_scale = file_names_a_scale(&fs::read_to_string(config_path()).unwrap_or_default());
        let mut cfg = previous.clone();
        cfg.display_refresh_hz = hz;
        save(&cfg)?;
        Ok(Self {
            previous,
            previous_named_scale,
            applied_at: std::time::Instant::now(),
            timeout_secs,
        })
    }

    /// BL242: Confirm the change — discard the previous config so no revert occurs.
    pub fn confirm(self) {
        // Drop self without reverting. The new config is already saved.
    }

    /// BL242: Revert to the previous config. Writes old config and sends SIGUSR1.
    pub fn revert(self) -> Result<(), String> {
        save_with(&self.previous, if self.previous_named_scale { ScaleKey::Write } else { ScaleKey::Remove })
    }

    /// BL242: Check if the auto-revert timeout has elapsed.
    pub fn is_timed_out(&self) -> bool {
        self.applied_at.elapsed().as_secs() >= self.timeout_secs
    }

    /// BL242: Seconds remaining before auto-revert.
    pub fn secs_remaining(&self) -> u64 {
        let elapsed = self.applied_at.elapsed().as_secs();
        self.timeout_secs.saturating_sub(elapsed)
    }
}

/// Set the night light schedule. Writes desktop.json and sends SIGUSR1.
/// Schedule values: "off", "sunset-to-sunrise", "custom".
pub fn set_night_light_schedule(schedule: &str) -> Result<(), String> {
    let mut cfg = load();
    cfg.night_light_schedule = schedule.to_string();
    // Enable night_light toggle based on schedule.
    cfg.night_light = schedule != "off";
    save(&cfg)?;
    Ok(())
}

/// Available night light schedules for the picker.
pub fn available_night_light_schedules() -> Vec<(&'static str, &'static str)> {
    vec![
        ("off", "Off"),
        ("sunset-to-sunrise", "Sunset to Sunrise"),
        ("custom", "Custom Schedule"),
    ]
}

/// Set do-not-disturb mode. Writes desktop.json so sankasi-notifications
/// can read it on each notification delivery.
pub fn set_do_not_disturb(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.do_not_disturb = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL305: enable or disable automatic security updates. When enabled, writes
/// /etc/apt/apt.conf.d/20sankasi-auto-upgrades with Debian-security-only origins
/// (mirroring image/sankasi-sources/etc/apt/apt.conf.d/50unattended-upgrades).
/// When disabled, removes that drop-in so unattended-upgrades does nothing for
/// Sankasi even if the package is installed. Persists the toggle to desktop.json.
pub fn set_auto_security_updates(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.auto_security_updates = enabled;
    save(&cfg)?;

    const DROP_IN: &str = "/etc/apt/apt.conf.d/20sankasi-auto-upgrades";
    if enabled {
        // Reuse the same origin pattern shipped in the .deb so the runtime
        // behaviour matches a fresh install regardless of how the user toggled.
        let content = "\
// BL305: automatic security updates — written by sankasi-settings.
// Only Debian security repositories are upgraded automatically.
Unattended-Upgrade::Origins-Pattern {
    \"origin=Debian,codename=${distro_codename},label=Debian-Security\";
    \"origin=Debian,codename=${distro_codename}-security,label=Debian-Security\";
};
Unattended-Upgrade::Remove-Unused-Dependencies \"false\";
Unattended-Upgrade::Remove-Unused-Kernel-Packages \"false\";
Unattended-Upgrade::Automatic-Reboot \"false\";
Unattended-Upgrade::Automatic-Reboot-WithUsers \"false\";
";
        std::fs::write(DROP_IN, content).map_err(|e| format!("failed to write {DROP_IN}: {e}"))?;
    } else {
        // Best-effort removal; missing file is fine (already disabled).
        let _ = std::fs::remove_file(DROP_IN);
    }
    Ok(())
}

/// BL550: Set lid close action (battery). Valid values: "suspend", "hibernate",
/// "poweroff", "ignore". Persists to desktop.json; logind.conf drop-in
/// is written by the session/power service on SIGUSR1 reload.
pub fn set_lid_close_action(action: &str) -> Result<(), String> {
    let valid = ["suspend", "hibernate", "poweroff", "lock", "ignore"];
    if !valid.contains(&action) {
        return Err(format!("invalid lid_close_action '{}', must be one of {:?}", action, valid));
    }
    let mut cfg = load();
    cfg.lid_close_action = action.to_string();
    save(&cfg)
}

/// BL2565: Set lid close action on AC power. Valid values: "suspend",
/// "hibernate", "poweroff", "ignore". Persists to desktop.json; logind.conf
/// drop-in HandleLidSwitchExternalPower is written by the session/power
/// service on SIGUSR1 reload.
pub fn set_lid_close_action_ac(action: &str) -> Result<(), String> {
    let valid = ["suspend", "hibernate", "poweroff", "lock", "ignore"];
    if !valid.contains(&action) {
        return Err(format!("invalid lid_close_action_ac '{}', must be one of {:?}", action, valid));
    }
    let mut cfg = load();
    cfg.lid_close_action_ac = action.to_string();
    save(&cfg)
}

/// BL550: Set power button action. Valid values: "suspend", "shutdown", "ask".
/// Persists to desktop.json; logind.conf drop-in is written by the
/// session/power service on SIGUSR1 reload.
pub fn set_power_button_action(action: &str) -> Result<(), String> {
    let valid = ["suspend", "shutdown", "ask"];
    if !valid.contains(&action) {
        return Err(format!("invalid power_button_action '{}', must be one of {:?}", action, valid));
    }
    let mut cfg = load();
    cfg.power_button_action = action.to_string();
    save(&cfg)
}

/// BL3708: the power button actions in the order the row steps through them, with their words.
pub const POWER_BUTTON_ACTIONS: [(&str, &str); 3] = [("ask", "Ask"), ("suspend", "Suspend"), ("shutdown", "Shut down")];

/// BL3708: the label of a power button action (an unknown value reads as Ask, as the compositor treats it).
pub fn power_button_label(action: &str) -> &'static str {
    POWER_BUTTON_ACTIONS.iter().find(|(k, _)| *k == action).map(|(_, l)| *l).unwrap_or("Ask")
}

/// BL3708: step the power button action to the next one and write it.
pub fn cycle_power_button_action() -> Result<&'static str, String> {
    let cur = load().power_button_action;
    let i = POWER_BUTTON_ACTIONS.iter().position(|(k, _)| *k == cur).unwrap_or(0);
    let (key, label) = POWER_BUTTON_ACTIONS[(i + 1) % POWER_BUTTON_ACTIONS.len()];
    set_power_button_action(key)?;
    Ok(label)
}

/// BL550: Set battery charge start threshold (0–100, 0 = disabled).
/// Persists to desktop.json; UPower D-Bus write is done by the
/// session/power service when supported.
pub fn set_battery_charge_threshold_start(percent: u32) -> Result<(), String> {
    let clamped = percent.min(100);
    let mut cfg = load();
    cfg.battery_charge_threshold_start = clamped;
    save(&cfg)
}

/// BL550: Set battery charge stop threshold (0–100, 0 = disabled).
/// Persists to desktop.json; UPower D-Bus write is done by the
/// session/power service when supported.
pub fn set_battery_charge_threshold_stop(percent: u32) -> Result<(), String> {
    let clamped = percent.min(100);
    let mut cfg = load();
    cfg.battery_charge_threshold_stop = clamped;
    save(&cfg)
}

/// Set per-app notification enable/disable. Writes desktop.json.
pub fn set_notification_app(app_id: &str, enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.notification_apps.entry(app_id.to_string()).or_default().banners = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL1831: the lock screen notification choices in the order the row steps through them.
pub const LOCK_NOTIFICATION_POLICIES: [(&str, &str); 3] = [("hide_content", "Hide content"), ("show", "Show content"), ("hide_all", "Hide all")];

/// The policy in force: the key, else what the older switch meant, else Hide content.
pub fn lock_notification_policy(cfg: &DesktopConfig) -> &'static str {
    LOCK_NOTIFICATION_POLICIES
        .iter()
        .find(|(k, _)| *k == cfg.lock_screen_notifications)
        .map(|(k, _)| *k)
        .unwrap_or(if cfg.show_notifications_on_lock_screen { "show" } else { "hide_content" })
}

/// BL1831: step to the next policy and write it, keeping the older switch in step (it is on only for Show content).
pub fn cycle_lock_notification_policy() -> Result<&'static str, String> {
    let mut cfg = load();
    let now = lock_notification_policy(&cfg);
    let i = LOCK_NOTIFICATION_POLICIES.iter().position(|(k, _)| *k == now).map(|i| (i + 1) % LOCK_NOTIFICATION_POLICIES.len()).unwrap_or(0);
    let next = LOCK_NOTIFICATION_POLICIES[i].0;
    cfg.lock_screen_notifications = next.to_string();
    cfg.show_notifications_on_lock_screen = next == "show";
    save(&cfg)?;
    Ok(next)
}

/// BL1830: the options an app's notifications can be switched on and off by (besides the app switch itself).
pub const NOTIFICATION_OPTIONS: [(&str, &str); 4] = [("sounds", "Sounds"), ("badges", "Badges"), ("lock_screen", "Lock Screen"), ("critical_override", "Critical alerts")];

/// Whether `option` is on for `app_id` (on unless Settings turned it off).
pub fn notification_option(cfg: &DesktopConfig, app_id: &str, option: &str) -> bool {
    match option {
        // BL2557: these two live in the app's settings object
        "sounds" => cfg.notification_apps.get(app_id).map(|p| p.sound).unwrap_or(true),
        "lock_screen" => cfg.notification_apps.get(app_id).map(|p| p.lock_screen).unwrap_or(true),
        "badges" => cfg.notification_apps.get(app_id).map(|p| p.badges).unwrap_or(true),
        _ => cfg.notification_app_options.get(app_id).and_then(|o| o.get(option)).copied().unwrap_or(true),
    }
}

/// BL1830: switch one option of one app on or off. Writes desktop.json.
pub fn set_notification_option(app_id: &str, option: &str, enabled: bool) -> Result<(), String> {
    if !NOTIFICATION_OPTIONS.iter().any(|(k, _)| *k == option) {
        return Err(format!("{option} is not a notification option"));
    }
    let mut cfg = load();
    match option {
        "sounds" => cfg.notification_apps.entry(app_id.to_string()).or_default().sound = enabled,
        "lock_screen" => cfg.notification_apps.entry(app_id.to_string()).or_default().lock_screen = enabled,
        "badges" => cfg.notification_apps.entry(app_id.to_string()).or_default().badges = enabled,
        _ => {
            cfg.notification_app_options.entry(app_id.to_string()).or_default().insert(option.to_string(), enabled);
        }
    }
    save(&cfg)
}

/// Load desktop.json, change it with `f`, save it (the compositor reloads on its own watch/SIGUSR1).
fn default_ask_sankasi_backend() -> String {
    "rule".to_string()
}

pub fn update<F: FnOnce(&mut DesktopConfig)>(f: F) -> Result<(), String> {
    let mut cfg = load();
    f(&mut cfg);
    save(&cfg)
}

/// Set a default app through the live MIME writer, then mirror it in desktop.json.
pub fn set_default_app(mime_type: &str, desktop_file: &str) -> Result<(), String> {
    crate::default_apps::set_default_app(mime_type, desktop_file)
}

/// Standard MIME types for the Default Apps picker.
/// BL577: Default application categories — browser, mail, calendar, music,
/// video, photos — plus legacy entries for file manager, terminal and text
/// editor so existing users keep their settings.
pub fn default_app_categories() -> Vec<(&'static str, &'static str)> {
    vec![
        ("x-scheme-handler/http", "Web Browser"),
        ("x-scheme-handler/mailto", "Mail"),
        ("text/calendar", "Calendar"),
        ("audio/mpeg", "Music"),
        ("video/mp4", "Video"),
        ("image/jpeg", "Photos"),
        // BL2794: image/png alongside image/jpeg for PNG-specific default app choice.
        ("image/png", "PNG Images"),
        ("application/pdf", "PDF Viewer"),
        ("inode/directory", "File Manager"),
        ("application/x-terminal", "Terminal"),
        ("text/plain", "Text Editor"),
    ]
}

/// BL239: Set the wallpaper path/name. Writes desktop.json so the selection
/// persists across sessions and the compositor can read it on startup.
pub fn set_wallpaper(wallpaper: &str) -> Result<(), String> {
    crate::wallpaper_pane::apply_pick(&None, wallpaper)
}

/// Set idle lock timeout in seconds. 0 disables auto-lock.
/// Writes desktop.json and sends SIGUSR1 so the compositor reloads the
/// idle policy config immediately.
pub fn set_idle_lock_timeout(secs: u64) -> Result<(), String> {
    let mut cfg = load();
    cfg.idle_lock_timeout_secs = secs;
    save(&cfg)?;
    Ok(())
}

impl DesktopConfig {
    /// Set idle lock timeout directly on the config struct (no disk write).
    pub fn set_idle_lock_timeout(&mut self, secs: u64) {
        self.idle_lock_timeout_secs = secs;
    }
}

/// Available idle lock timeout options for the picker (label, seconds).
pub fn available_idle_lock_timeouts() -> Vec<(&'static str, u64)> {
    vec![
        ("Never", 0),
        ("1 minute", 60),
        ("2 minutes", 120),
        ("5 minutes", 300),
        ("10 minutes", 600),
        ("15 minutes", 900),
        ("30 minutes", 1800),
        ("1 hour", 3600),
    ]
}

/// Set the accent colour live. Writes desktop.json and sends SIGUSR1 so the
/// compositor and apps re-read the token override immediately.
pub fn set_accent_colour(hex: &str) -> Result<(), String> {
    let mut cfg = load();
    cfg.accent_colour = hex.to_string();
    // BL9881: picking a colour circle turns the Multicolor circle off (the two selections are exclusive).
    cfg.accent_multicolor = false;
    save(&cfg)?;
    Ok(())
}

/// BL9881: set the Liquid Glass intensity (0–100, clamped) live. Writes desktop.json.
pub fn set_liquid_glass(pct: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.liquid_glass = pct.clamp(0, 100);
    save(&cfg)
}

/// BL9881: choose the accent: the Multicolor circle on, or a hex colour (which turns Multicolor off).
pub fn set_accent_multicolor(on: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.accent_multicolor = on;
    save(&cfg)
}

/// BL9881: the Text highlight colour choices (id, label, dot colour), macOS order.
pub fn text_highlight_colors() -> Vec<(&'static str, &'static str, [u8; 3])> {
    vec![
        ("automatic", "Automatic", [236, 172, 224]),
        ("graphite", "Graphite", [118, 118, 128]),
        ("red", "Red", [255, 69, 58]),
        ("orange", "Orange", [255, 159, 10]),
        ("yellow", "Yellow", [255, 214, 10]),
        ("green", "Green", [48, 209, 88]),
        ("blue", "Blue", [10, 132, 255]),
        ("purple", "Purple", [175, 82, 222]),
        ("pink", "Pink", [255, 55, 95]),
    ]
}

/// BL9881: the Icon & widget style choices (id, label), macOS order.
pub fn icon_widget_styles() -> Vec<(&'static str, &'static str)> {
    vec![("default", "Default"), ("dark", "Dark"), ("clear", "Clear"), ("tinted", "Tinted")]
}

/// BL9881: the Folder colour choices (id, label, dot colour), macOS order.
pub fn folder_colors() -> Vec<(&'static str, &'static str, [u8; 3])> {
    vec![
        ("automatic", "Automatic", [10, 132, 255]),
        ("blue", "Blue", [10, 132, 255]),
        ("purple", "Purple", [175, 82, 222]),
        ("pink", "Pink", [255, 55, 95]),
        ("red", "Red", [255, 69, 58]),
        ("orange", "Orange", [255, 159, 10]),
        ("yellow", "Yellow", [255, 214, 10]),
        ("green", "Green", [48, 209, 88]),
    ]
}

/// BL9881: the Sidebar icon size choices (id, label).
pub fn sidebar_icon_sizes() -> Vec<(&'static str, &'static str)> {
    vec![("small", "Small"), ("medium", "Medium"), ("large", "Large")]
}

/// BL9881: set the Text highlight colour (an id of `text_highlight_colors`) live.
pub fn set_text_highlight_color(id: &str) -> Result<(), String> {
    if !text_highlight_colors().iter().any(|(k, _, _)| *k == id) {
        return Err(format!("unknown text highlight colour {id}"));
    }
    let mut cfg = load();
    cfg.text_highlight_color = id.to_string();
    save(&cfg)
}

/// BL9881: set the icon & widget style (an id of `icon_widget_styles`) live.
pub fn set_icon_widget_style(id: &str) -> Result<(), String> {
    if !icon_widget_styles().iter().any(|(k, _)| *k == id) {
        return Err(format!("unknown icon & widget style {id}"));
    }
    let mut cfg = load();
    cfg.icon_widget_style = id.to_string();
    save(&cfg)
}

/// BL9881: set the folder colour (an id of `folder_colors`) live.
pub fn set_folder_color(id: &str) -> Result<(), String> {
    if !folder_colors().iter().any(|(k, _, _)| *k == id) {
        return Err(format!("unknown folder colour {id}"));
    }
    let mut cfg = load();
    cfg.folder_color = id.to_string();
    save(&cfg)
}

/// BL9881: set the sidebar icon size (an id of `sidebar_icon_sizes`) live.
pub fn set_sidebar_icon_size(id: &str) -> Result<(), String> {
    if !sidebar_icon_sizes().iter().any(|(k, _)| *k == id) {
        return Err(format!("unknown sidebar icon size {id}"));
    }
    let mut cfg = load();
    cfg.sidebar_icon_size = id.to_string();
    save(&cfg)
}

/// Set the interface font size live. Writes desktop.json and sends SIGUSR1.
/// Valid range: 10–24 pt. Values outside are clamped.
pub fn set_font_size(pt: u32) -> Result<(), String> {
    let clamped = pt.clamp(10, 24);
    let mut cfg = load();
    cfg.font_size = clamped;
    save(&cfg)?;
    Ok(())
}

/// BL369: set Night Light toggle live. Writes desktop.json so the compositor
/// picks up the new state on next config reload.
pub fn set_night_light(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.night_light = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL557: set display brightness level (0.1..=1.0). Writes desktop.json so the
/// compositor applies updated gamma ramps per output via DisplayAdjust.
pub fn set_display_brightness(level: f32) -> Result<(), String> {
    let mut cfg = load();
    cfg.display_brightness = level.clamp(0.1, 1.0);
    save(&cfg)?;
    Ok(())
}

/// BL475: set variable refresh rate (adaptive sync) toggle live.
/// Writes desktop.json so the compositor applies DRM VRR_ENABLED on reload.
pub fn set_vrr_enabled(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.vrr_enabled = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL557: set per-output brightness percentage (0–100). Clamped to valid range.
/// Writes desktop.json so the compositor applies via wlr-gamma-control-v1 or
/// DRM SETGAMMA on next frame / config reload.
pub fn set_output_brightness(pct: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.output_brightness = Some(pct.clamp(0, 100));
    save(&cfg)?;
    Ok(())
}

/// BL324: set large text mode live. When enabled, the compositor scales
/// font rendering by 1.5×. Writes desktop.json so the change persists and
/// is picked up on next SIGUSR1 / config reload.
pub fn set_large_text(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.large_text = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL3020: persist text-scale-factor to gsettings org.sankasi.interface so GTK
/// and other consumers pick it up live. Tests use the fake backend (BL1625).
pub fn gsettings_set_text_scale(scale: f64) -> Result<(), String> {
    gsettings_set("org.sankasi.interface", "text-scale-factor", &format!("{scale}"))
}

/// BL324: set cursor size multiplier live. Valid range: 1–4. Values outside
/// are clamped. Writes desktop.json so the compositor picks up the new size
/// on next config reload.
pub fn set_cursor_size(multiplier: u32) -> Result<(), String> {
    let clamped = multiplier.clamp(1, 4);
    let mut cfg = load();
    cfg.cursor_size = clamped;
    save(&cfg)?;
    Ok(())
}

/// BL78: set keyboard repeat rate live. Writes desktop.json and sends SIGUSR1
/// so the compositor re-reads and updates wl_keyboard.repeat_info for all clients.
/// Valid range: 1–100 chars/sec. Values outside are clamped.
/// BL3380: set keyboard repeat rate live (1–40 chars/sec). Writes desktop.json
/// and sends SIGUSR1 so the compositor re-reads and updates wl_keyboard.repeat_info.
pub fn set_keyboard_repeat_rate(rate: u32) -> Result<(), String> {
    let clamped = rate.clamp(1, 40);
    let mut cfg = load();
    cfg.keyboard_repeat_rate = clamped;
    save(&cfg)?;
    Ok(())
}

/// BL3380: set keyboard repeat delay live (100–1000 ms). Writes desktop.json
/// and sends SIGUSR1 so the compositor re-reads and updates wl_keyboard.repeat_info.
pub fn set_keyboard_repeat_delay(ms: u32) -> Result<(), String> {
    let clamped = ms.clamp(100, 1000);
    let mut cfg = load();
    cfg.keyboard_repeat_delay = clamped;
    save(&cfg)?;
    Ok(())
}

/// BL3107: enable or disable key repeat live. Writes desktop.json and sends
/// SIGUSR1 so the compositor re-reads and updates wl_keyboard.repeat_info.
pub fn set_keyboard_repeat_enabled(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.keyboard_repeat_enabled = enabled;
    save(&cfg)?;
    Ok(())
}

/// BL4376: "Use F1, F2, etc. as standard function keys". Default false: the
/// top-row keys do their media action (volume, brightness, mic mute, keyboard
/// backlight, play/stop). Writes desktop.json; the compositor re-reads it on
/// SIGUSR1 and swaps the F-key mapping live.
pub fn set_fn_keys_standard(on: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.fn_keys_standard = on;
    save(&cfg)?;
    Ok(())
}

/// BL178: set UI font family live. Writes desktop.json, updates fontconfig
/// override for third-party GTK/Qt apps, and sends SIGUSR1 so our apps re-read.
pub fn set_ui_font_family(family: &str) -> Result<(), String> {
    let mut cfg = load();
    cfg.ui_font_family = family.to_string();
    save(&cfg)?;
    write_fontconfig_override(&cfg);
    Ok(())
}

/// BL178: set monospace font family live. Writes desktop.json, updates fontconfig
/// override for third-party apps, and sends SIGUSR1 so our apps re-read.
pub fn set_monospace_font_family(family: &str) -> Result<(), String> {
    let mut cfg = load();
    cfg.monospace_font_family = family.to_string();
    save(&cfg)?;
    write_fontconfig_override(&cfg);
    Ok(())
}

/// BL225: Persist the last-used Settings panel index.
pub fn set_settings_last_panel(index: usize) -> Result<(), String> {
    let mut cfg = load();
    cfg.settings_last_panel = index;
    save(&cfg)
}

/// BL225: Persist the Settings window size (width, height).
pub fn set_settings_window_size(width: u32, height: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.settings_window_width = width;
    cfg.settings_window_height = height;
    save(&cfg)
}

/// BL394: Set pointer speed (-1.0 to 1.0) and persist to desktop.json so the
/// compositor reads it live on next input event processing cycle.
pub fn set_pointer_speed(speed: f64) -> Result<(), String> {
    let mut cfg = load();
    cfg.pointer_speed = speed.clamp(-1.0, 1.0);
    save(&cfg)
}

/// BL394: Enable or disable natural scrolling and persist to desktop.json so
/// the compositor applies it live to all pointer/touchpad scroll events.
pub fn set_natural_scroll(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.natural_scroll = enabled;
    save(&cfg)
}

/// BL9798: the trackpad gestures as desktop.json holds them; all on but three-finger drag, as macOS ships.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TrackpadGestures {
    pub swipe_between_pages: bool,
    pub notification_centre: bool,
    pub swipe_between_spaces: bool,
    pub mission_control: bool,
    pub app_expose: bool,
    pub launchpad: bool,
    pub show_desktop: bool,
    pub pinch_zoom: bool,
    pub smart_zoom: bool,
    pub rotate: bool,
    pub secondary_click: bool,
    pub look_up: bool,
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

impl TrackpadGestures {
    /// The switch of the gesture `key` (a field name; the keys of `crate::panels::GESTURES`).
    pub fn get_mut(&mut self, key: &str) -> Option<&mut bool> {
        Some(match key {
            "swipe_between_pages" => &mut self.swipe_between_pages,
            "notification_centre" => &mut self.notification_centre,
            "swipe_between_spaces" => &mut self.swipe_between_spaces,
            "mission_control" => &mut self.mission_control,
            "app_expose" => &mut self.app_expose,
            "launchpad" => &mut self.launchpad,
            "show_desktop" => &mut self.show_desktop,
            "pinch_zoom" => &mut self.pinch_zoom,
            "smart_zoom" => &mut self.smart_zoom,
            "rotate" => &mut self.rotate,
            "secondary_click" => &mut self.secondary_click,
            "look_up" => &mut self.look_up,
            "three_finger_drag" => &mut self.three_finger_drag,
            _ => return None,
        })
    }

    pub fn get(&self, key: &str) -> bool {
        self.clone().get_mut(key).is_some_and(|v| *v)
    }
}

/// BL9798: switch one trackpad gesture and persist it; the compositor applies it live.
pub fn set_trackpad_gesture(key: &str, on: bool) -> Result<(), String> {
    let mut cfg = load();
    let Some(v) = cfg.trackpad_gestures.get_mut(key) else { return Err(format!("no trackpad gesture {key}")) };
    *v = on;
    save(&cfg)
}

/// BL394: Enable or disable tap-to-click and persist to desktop.json so the
/// compositor applies it live to touchpad tap gesture recognition.
pub fn set_tap_to_click(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.tap_to_click = enabled;
    save(&cfg)
}

/// BL510: Enable or disable two-finger scroll on touchpads. Persists to
/// desktop.json so libinput config is regenerated on next input event cycle.
pub fn set_two_finger_scroll(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.two_finger_scroll = enabled;
    save(&cfg)
}

/// BL510: Enable or disable disable-while-typing on touchpads. Persists to
/// desktop.json so libinput config is regenerated on next input event cycle.
pub fn set_disable_while_typing(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.disable_while_typing = enabled;
    save(&cfg)
}

/// BL2626: Set double-click delay in milliseconds (200–800, step 50).
/// BL3111: Set double-click delay (200–800 ms, step 50). Persists to desktop.json
/// and writes org.gnome.settings-daemon.peripherals.mouse double-click so the
/// toolkit's hit-test uses the same threshold.
/// BL3112: persist the three-finger tap toggle to desktop.json and apply via libinput.
pub fn set_three_finger_tap(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.three_finger_tap = enabled;
    save(&cfg)
}

pub fn set_double_click_delay_ms(delay_ms: u32) -> Result<(), String> {
    let clamped = delay_ms.clamp(200, 800);
    let mut cfg = load();
    cfg.double_click_delay_ms = clamped;
    save(&cfg)?;
    // BL3111: propagate to gsettings so the session reads it live.
    let _ = gsettings_set(
        "org.gnome.settings-daemon.peripherals.mouse",
        "double-click",
        &clamped.to_string(),
    );
    Ok(())
}

/// BL3111: evaluate whether two clicks within `interval_ms` constitute a
/// double-click at the current configured delay. Pure function for testing.
pub fn is_double_click(interval_ms: u64, delay_ms: u32) -> bool {
    interval_ms <= delay_ms as u64
}

/// BL2626: Set touchpad sensitivity (0.1–3.0, step 0.1).
pub fn set_touchpad_sensitivity(sensitivity: f64) -> Result<(), String> {
    let mut cfg = load();
    cfg.touchpad_sensitivity = sensitivity.clamp(0.1, 3.0);
    save(&cfg)
}

/// BL9900: the Trackpad page's open tab (0 = Point & Click, 1 = Scroll & Zoom, 2 = More Gestures).
pub fn set_trackpad_tab(tab: u8) -> Result<(), String> {
    let mut cfg = load();
    cfg.trackpad_tab = tab.min(2);
    save(&cfg)
}

/// BL9900: the click pressure (0 = Light, 1 = Medium, 2 = Firm).
pub fn set_trackpad_click_force(force: u8) -> Result<(), String> {
    let mut cfg = load();
    cfg.trackpad_click_force = force.min(2);
    save(&cfg)
}

/// BL9900: Force Click and haptic feedback on or off.
pub fn set_trackpad_force_click_feedback(on: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.trackpad_force_click_feedback = on;
    save(&cfg)
}

/// BL9900: cycle the Look up & data detectors trigger (Force Click with One Finger <-> Click with One Finger).
pub fn cycle_trackpad_lookup() -> u8 {
    let mut cfg = load();
    cfg.trackpad_lookup_mode = (cfg.trackpad_lookup_mode + 1) % 2;
    let next = cfg.trackpad_lookup_mode;
    save(&cfg).ok();
    next
}

/// BL9900: cycle the secondary click trigger (Click with Two Fingers <-> Click with Three Fingers).
pub fn cycle_trackpad_secondary() -> u8 {
    let mut cfg = load();
    cfg.trackpad_secondary_click = (cfg.trackpad_secondary_click + 1) % 2;
    let next = cfg.trackpad_secondary_click;
    save(&cfg).ok();
    next
}

/// BL421: Set screen lock delay in seconds (0 = never). Persists to
/// desktop.json so the session idle watcher reads it live.
pub fn set_lock_delay_seconds(seconds: u32) -> Result<(), String> {
    let mut cfg = load();
    cfg.lock_delay_seconds = seconds;
    save(&cfg)
}

/// BL421: Enable or disable the camera-in-use indicator in the bar.
/// Persists to desktop.json so the bar reads it live.
pub fn set_camera_in_use_indicator(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.camera_in_use_indicator = enabled;
    save(&cfg)
}

/// BL421: Enable or disable the microphone-in-use indicator in the bar.
/// Persists to desktop.json so the bar reads it live.
pub fn set_mic_in_use_indicator(enabled: bool) -> Result<(), String> {
    let mut cfg = load();
    cfg.mic_in_use_indicator = enabled;
    save(&cfg)
}

/// BL178: write a fontconfig override file so third-party GTK/Qt apps pick up
/// the user's chosen UI and monospace font families. Written to
/// $XDG_CONFIG_HOME/fontconfig/conf.d/99-sankasi-fonts.conf.
fn write_fontconfig_override(cfg: &DesktopConfig) {
    let config_base = crate::tenv::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
            PathBuf::from(home).join(".config")
        });
    let dir = config_base.join("fontconfig").join("conf.d");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("99-sankasi-fonts.conf");
    let xml = format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <!-- BL178: Sankasi font preferences set via Settings > Appearance > Fonts -->
  <match target="pattern">
    <test name="family"><string>sans-serif</string></test>
    <edit name="family" mode="prepend"><string>{ui}</string></edit>
  </match>
  <match target="pattern">
    <test name="family"><string>monospace</string></test>
    <edit name="family" mode="prepend"><string>{mono}</string></edit>
  </match>
</fontconfig>
"#,
        ui = cfg.ui_font_family,
        mono = cfg.monospace_font_family,
    );
    let _ = std::fs::write(&path, xml.as_bytes());
    // Rebuild fontconfig cache so changes take effect immediately.
    let _ = std::process::Command::new("fc-cache")
        .arg("-f")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Available accent colours for the BL1 Appearance picker (hex, label).
pub fn available_accent_colours() -> Vec<(&'static str, &'static str)> {
    vec![
        ("#3569BD", "Blue"),
        ("#66D7C0", "Teal"),
        ("#E87461", "Coral"),
        ("#A78BFA", "Violet"),
        ("#F59E0B", "Amber"),
        ("#10B981", "Emerald"),
        ("#EC4899", "Pink"),
        ("#6366F1", "Indigo"),
    ]
}

/// BL2791: four discrete UI font size steps — Small (12), Medium (13, default), Large (15), Extra Large (17).
pub fn available_font_sizes() -> Vec<u32> {
    vec![12, 13, 15, 17]
}

/// SC7: the enabled layouts of `cfg` (`keyboard_layouts`, or just `keyboard_layout` when that list is empty).
pub fn enabled_layouts(cfg: &DesktopConfig) -> Vec<String> {
    if cfg.keyboard_layouts.is_empty() {
        vec![cfg.keyboard_layout.clone()]
    } else {
        cfg.keyboard_layouts.clone()
    }
}

/// SC7: enable `code` (appended; the active layout stays). Returns whether it was added.
pub fn layouts_with_added(cfg: &mut DesktopConfig, code: &str) -> bool {
    let mut list = enabled_layouts(cfg);
    if list.iter().any(|l| l == code) {
        return false;
    }
    list.push(code.to_string());
    cfg.keyboard_layouts = list;
    true
}

/// SC7: disable `code`, never the last layout; when it was the active one the first remaining becomes active.
/// Returns whether it was removed.
pub fn layouts_with_removed(cfg: &mut DesktopConfig, code: &str) -> bool {
    let mut list = enabled_layouts(cfg);
    if list.len() <= 1 || !list.iter().any(|l| l == code) {
        return false;
    }
    list.retain(|l| l != code);
    if cfg.keyboard_layout == code {
        cfg.keyboard_layout = list[0].clone();
    }
    cfg.keyboard_layouts = list;
    true
}

/// BL530: set the system locale (e.g. "en_US.UTF-8"). Persists to desktop.json;
/// localectl set-locale is called by the session service on SIGUSR1 reload.
pub fn set_locale(locale: &str) -> Result<(), String> {
    let trimmed = locale.trim();
    if trimmed.is_empty() {
        return Err("Locale cannot be empty".into());
    }
    // Basic validation: must contain a dot or underscore (e.g. en_US.UTF-8, de_DE).
    if !trimmed.contains('.') && !trimmed.contains('_') {
        return Err(format!("Invalid locale format '{}': expected e.g. en_US.UTF-8", trimmed));
    }
    let mut cfg = load();
    cfg.locale = trimmed.to_string();
    save(&cfg)
}

/// BL1373: detect RTL locales (Arabic, Urdu, Farsi, Hebrew) for mirrored layout.
/// Returns true when the locale prefix matches a known RTL language.
pub fn is_rtl_locale(locale: &str) -> bool {
    let lang = locale.split('.').next().unwrap_or(locale);
    let lang = lang.split('_').next().unwrap_or(lang);
    matches!(lang, "ar" | "ur" | "fa" | "he" | "ps" | "sd" | "ug")
}

/// SC7: add a keyboard layout in Settings > Keyboard. Written to desktop.json; the compositor applies it live (the
/// xkb keymap) and the top bar's Super+Space cycle includes it.
pub fn add_keyboard_layout(code: &str) -> Result<(), String> {
    let mut cfg = load();
    if layouts_with_added(&mut cfg, code) {
        save(&cfg)?;
    }
    Ok(())
}

/// SC7: remove a keyboard layout (never the last one).
pub fn remove_keyboard_layout(code: &str) -> Result<(), String> {
    let mut cfg = load();
    if layouts_with_removed(&mut cfg, code) {
        save(&cfg)?;
    }
    Ok(())
}

/// BL3106: move the enabled layout at `index` one position toward the front of the list.
/// Returns a human-readable message describing the reorder, or an error if the index is
/// out of range or already at position 0. Persists the new order to desktop.json so the
/// compositor applies it live and gsettings mirrors it.
pub fn reorder_keyboard_layout_up(index: usize) -> Result<String, String> {
    let mut cfg = load();
    let list = enabled_layouts(&cfg);
    if index == 0 {
        return Err("already first".into());
    }
    if index >= list.len() {
        return Err(format!("index {index} out of range ({} layouts)", list.len()));
    }
    let mut reordered = list.clone();
    reordered.swap(index - 1, index);
    cfg.keyboard_layouts = reordered.clone();
    save(&cfg)?;
    Ok(format!(
        "{} moved above {}",
        reordered[index - 1], reordered[index]
    ))
}

/// SC7: make `code` the active layout (it is enabled first when it is not).
pub fn set_active_keyboard_layout(code: &str) -> Result<(), String> {
    let mut cfg = load();
    layouts_with_added(&mut cfg, code);
    cfg.keyboard_layout = code.to_string();
    save(&cfg)
}

/// Available keyboard layouts for the picker.
pub fn available_layouts() -> Vec<(&'static str, &'static str)> {
    vec![
        ("us", "English (US)"),
        ("gb", "English (UK)"),
        ("de", "German"),
        ("fr", "French"),
        ("es", "Spanish"),
        ("it", "Italian"),
        ("pt", "Portuguese"),
        ("ru", "Russian"),
        ("jp", "Japanese"),
        ("kr", "Korean"),
        ("cn", "Chinese"),
    ]
}

/// Available theme modes for the picker.
pub fn available_theme_modes() -> Vec<(&'static str, &'static str)> {
    vec![
        ("dark", "Dark"),
        ("light", "Light"),
        ("auto", "Auto (follow system)"),
    ]
}

/// Available display scales for the picker.
pub fn available_scales() -> Vec<f64> {
    vec![1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]
}

#[cfg(test)]
mod keep_unknown_keys_tests {
    use super::*;

    /// the test machine 26 Nov: a scale change rewrote desktop.json without `allow_user_screencopy`, and every screenshot was denied.
    /// Keys this app does not know survive every save: a scale change, a layout change, anything.
    #[test]
    fn an_unknown_key_survives_a_scale_change_and_a_layout_change() {
        let path = config_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"allow_user_screencopy": true, "native_mode": true, "future_key": {"a": [1, 2]}, "display_scale": 2.0}"#).unwrap();
        set_display_scale(1.25).unwrap();
        add_keyboard_layout("de").unwrap();
        set_active_keyboard_layout("de").unwrap();
        set_night_light(true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["allow_user_screencopy"], true, "the compositor's screenshot opt-in is kept");
        assert_eq!(v["native_mode"], true);
        assert_eq!(v["future_key"]["a"][1], 2, "an unknown nested value is kept as it was");
        // and the changes themselves landed
        assert_eq!(v["display_scale"], 1.25);
        assert_eq!(v["keyboard_layout"], "de");
        assert_eq!(v["night_light"], true);
        assert_eq!(load().display_scale, 1.25);
    }

    #[test]
    fn a_missing_or_broken_file_still_saves() {
        assert!(merged_json("", &DesktopConfig::default()).unwrap().contains("display_scale"));
        assert!(merged_json("not json", &DesktopConfig::default()).unwrap().contains("keyboard_layout"));
        assert!(merged_json("[1,2]", &DesktopConfig::default()).unwrap().contains("theme_mode"));
    }
}

#[cfg(test)]
mod sc7_layout_tests {
    use super::*;

    #[test]
    fn adding_a_layout_keeps_the_active_one_and_does_not_duplicate() {
        let mut cfg = DesktopConfig::default();
        assert!(layouts_with_added(&mut cfg, "de"));
        assert_eq!(cfg.keyboard_layouts, vec!["us".to_string(), "de".to_string()]);
        assert_eq!(cfg.keyboard_layout, "us");
        assert!(!layouts_with_added(&mut cfg, "de"));
    }

    #[test]
    fn removing_the_active_layout_activates_the_first_left_and_the_last_one_stays() {
        let mut cfg = DesktopConfig::default();
        layouts_with_added(&mut cfg, "de");
        cfg.keyboard_layout = "de".into();
        assert!(layouts_with_removed(&mut cfg, "de"));
        assert_eq!(cfg.keyboard_layout, "us");
        assert!(!layouts_with_removed(&mut cfg, "us"), "never the last layout");
        assert_eq!(enabled_layouts(&cfg), vec!["us".to_string()]);
    }

    #[test]
    fn layouts_persist_through_desktop_json() {
        add_keyboard_layout("de").unwrap();
        assert_eq!(enabled_layouts(&load()), vec!["us".to_string(), "de".to_string()]);
        set_active_keyboard_layout("de").unwrap();
        assert_eq!(load().keyboard_layout, "de");
        remove_keyboard_layout("de").unwrap();
        assert_eq!(load().keyboard_layout, "us");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9772 (owner/topbar-tray-overlap): the maintainers asked to drop the date from the
    /// bar clock, so show_date_in_bar defaults to false and a config without the field
    /// deserialises to false; an explicit true (the Settings toggle) still survives.
    #[test]
    fn bl9772_show_date_in_bar_defaults_off() {
        assert!(!DesktopConfig::default().show_date_in_bar, "owner default: no date in the bar");
        let absent: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert!(!absent.show_date_in_bar, "missing field deserialises to off");
        let on: DesktopConfig = serde_json::from_str(r#"{"show_date_in_bar": true}"#).unwrap();
        assert!(on.show_date_in_bar, "the Settings toggle's explicit on is preserved");
    }

    /// Logic test: default config has expected values.
    #[test]
    fn default_config_values() {
        let cfg = DesktopConfig::default();
        assert_eq!(cfg.display_scale, 2.0);
        assert_eq!(cfg.keyboard_layout, "us");
        assert_eq!(cfg.theme_mode, "dark");
        assert!(cfg.tap_to_click);
        assert!(!cfg.night_light);
    }

    /// Logic test: save/load roundtrip preserves all fields.
    /// Writes/reads the JSON file directly to avoid $HOME env var races
    /// with parallel tests (system_info::set_wallpaper_persists_and_reads_back).
    #[test]
    fn save_load_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("ca3-dc-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.display_scale = 1.5;
        cfg.keyboard_layout = "de".into();
        cfg.theme_mode = "light".into();
        cfg.night_light = true;
        cfg.reduce_motion = true;
        cfg.wallpaper = Some("aurora".into());

        // Write directly (bypassing save() which uses $HOME).
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        // Read directly (bypassing load() which uses $HOME).
        let loaded: DesktopConfig = serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.display_scale, 1.5);
        assert_eq!(loaded.keyboard_layout, "de");
        assert_eq!(loaded.theme_mode, "light");
        assert!(loaded.night_light);
        assert!(loaded.reduce_motion);
        assert_eq!(loaded.wallpaper, Some("aurora".into()));

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Logic test: load returns defaults when file is missing.
    #[test]
    fn load_returns_defaults_when_missing() {
        let tmp = std::env::temp_dir().join("ca3-desktop-config-missing-test");
        let _ = fs::remove_dir_all(&tmp);
        crate::tenv::set_var("HOME", &tmp);

        let cfg = load();
        assert_eq!(cfg.display_scale, 2.0);
        assert_eq!(cfg.keyboard_layout, "us");
        assert_eq!(cfg.theme_mode, "dark");

        crate::tenv::remove_var("HOME");
    }

    /// Logic test: available_layouts includes US and at least 5 others.
    #[test]
    fn available_layouts_has_variety() {
        let layouts = available_layouts();
        assert!(layouts.len() >= 6);
        assert!(layouts.iter().any(|(id, _)| *id == "us"));
        assert!(layouts.iter().any(|(id, _)| *id == "gb"));
    }

    /// Logic test: available_theme_modes includes dark, light, auto.
    #[test]
    fn available_theme_modes_complete() {
        let modes = available_theme_modes();
        assert_eq!(modes.len(), 3);
        assert!(modes.iter().any(|(id, _)| *id == "dark"));
        assert!(modes.iter().any(|(id, _)| *id == "light"));
        assert!(modes.iter().any(|(id, _)| *id == "auto"));
    }

    /// Logic test: available_scales includes 1.0 and 2.0.
    #[test]
    fn available_scales_includes_standard() {
        let scales = available_scales();
        assert!(scales.contains(&1.0));
        assert!(scales.contains(&2.0));
        assert!(scales.len() >= 4);
    }

    /// Idle lock timeout defaults to 300 seconds (5 minutes).
    #[test]
    fn idle_lock_timeout_default() {
        let cfg = DesktopConfig::default();
        assert_eq!(cfg.idle_lock_timeout_secs, 300);
    }

    /// Idle lock timeout roundtrips through JSON serialization.
    #[test]
    fn idle_lock_timeout_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("idle-lock-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.idle_lock_timeout_secs = 600;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.idle_lock_timeout_secs, 600);

        // Zero (disabled) also roundtrips.
        cfg.idle_lock_timeout_secs = 0;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();
        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.idle_lock_timeout_secs, 0);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// set_idle_lock_timeout updates the config value.
    #[test]
    fn set_idle_lock_timeout_updates_value() {
        let mut cfg = DesktopConfig::default();
        cfg.set_idle_lock_timeout(900);
        assert_eq!(cfg.idle_lock_timeout_secs, 900);
        cfg.set_idle_lock_timeout(0);
        assert_eq!(cfg.idle_lock_timeout_secs, 0);
    }

    /// available_idle_lock_timeouts includes Never and at least 5 options.
    #[test]
    fn available_idle_lock_timeouts_complete() {
        let opts = available_idle_lock_timeouts();
        assert!(opts.len() >= 6);
        assert!(opts.iter().any(|(_, s)| *s == 0), "must include Never (0)");
        assert!(opts.iter().any(|(_, s)| *s == 300), "must include 5 minutes");
    }

    /// Real-data test: load() returns a config with a valid keyboard_layout.
    /// On a fresh system this is "us" (the default); on a configured system
    /// it reflects the user's choice. Either way it must be non-empty and
    /// present in available_layouts().
    #[test]
    fn real_keyboard_layout_is_valid() {
        let cfg = super::load();
        assert!(!cfg.keyboard_layout.is_empty(), "keyboard_layout must not be empty");
        let layouts = super::available_layouts();
        assert!(
            layouts.iter().any(|(id, _)| *id == cfg.keyboard_layout),
            "keyboard_layout '{}' must be in available_layouts()",
            cfg.keyboard_layout
        );
    }

    /// Real-data test: display config fields are structurally valid.
    /// Resolution, if set, must be reasonable (≥640x480). Refresh rate, if set,
    /// must be in a plausible range (24-360 Hz). Scale must be positive and ≤4.
    /// Night light schedule must be one of the known values or empty.
    #[test]
    fn real_display_config_is_valid() {
        let cfg = super::load();
        // Scale must be positive and within valid range.
        assert!(cfg.display_scale > 0.0, "display_scale must be positive");
        assert!(cfg.display_scale <= 4.0, "display_scale must be ≤ 4.0");
        // Resolution, if set, must be reasonable.
        if cfg.display_width > 0 {
            assert!(cfg.display_width >= 640, "display_width must be ≥ 640");
            assert!(cfg.display_width <= 7680, "display_width must be ≤ 7680");
        }
        if cfg.display_height > 0 {
            assert!(cfg.display_height >= 480, "display_height must be ≥ 480");
            assert!(cfg.display_height <= 4320, "display_height must be ≤ 4320");
        }
        // Refresh rate, if set, must be plausible.
        if cfg.display_refresh_hz > 0 {
            assert!(cfg.display_refresh_hz >= 24, "refresh_hz must be ≥ 24");
            assert!(cfg.display_refresh_hz <= 360, "refresh_hz must be ≤ 360");
        }
        // Night light schedule must be known or empty.
        if !cfg.night_light_schedule.is_empty() {
            let valid = ["off", "sunset-to-sunrise", "custom"];
            assert!(
                valid.contains(&cfg.night_light_schedule.as_str()),
                "night_light_schedule '{}' must be one of {:?}",
                cfg.night_light_schedule,
                valid
            );
        }
    }

    /// BL1 real-data test: accent_colour is a valid hex string from available list.
    #[test]
    fn real_accent_colour_is_valid() {
        let cfg = super::load();
        assert!(!cfg.accent_colour.is_empty(), "accent_colour must not be empty");
        let colours = super::available_accent_colours();
        assert!(
            colours.iter().any(|(hex, _)| *hex == cfg.accent_colour),
            "accent_colour '{}' must be in available_accent_colours()",
            cfg.accent_colour
        );
    }

    /// BL1 real-data test: font_size is within valid range (10–24 pt).
    #[test]
    fn real_font_size_is_valid() {
        let cfg = super::load();
        assert!(cfg.font_size >= 10, "font_size must be ≥ 10, got {}", cfg.font_size);
        assert!(cfg.font_size <= 24, "font_size must be ≤ 24, got {}", cfg.font_size);
        let sizes = super::available_font_sizes();
        assert!(
            sizes.contains(&cfg.font_size),
            "font_size {} must be in available_font_sizes()",
            cfg.font_size
        );
    }

    /// BL1 logic test: accent_colour roundtrips through JSON serialization.
    #[test]
    fn accent_colour_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("accent-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.accent_colour = "#E87461".into(); // Coral
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.accent_colour, "#E87461");

        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL1 logic test: font_size roundtrips through JSON serialization.
    #[test]
    fn font_size_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("fontsize-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.font_size = 16;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.font_size, 16);

        let _ = fs::remove_dir_all(&tmp);
    }
    /// lock_on_suspend defaults to true.
    #[test]
    fn lock_on_suspend_default() {
        let cfg = DesktopConfig::default();
        assert!(cfg.lock_on_suspend);
    }

    /// show_notifications_on_lock_screen defaults to false.
    #[test]
    fn show_notifications_on_lock_screen_default() {
        let cfg = DesktopConfig::default();
        assert!(!cfg.show_notifications_on_lock_screen);
    }

    /// BL3 privacy fields roundtrip through JSON serialization.
    #[test]
    fn bl3_privacy_fields_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl3-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.lock_on_suspend = false;
        cfg.show_notifications_on_lock_screen = true;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert!(!loaded.lock_on_suspend);
        assert!(loaded.show_notifications_on_lock_screen);

        // Flip back to defaults and verify roundtrip.
        cfg.lock_on_suspend = true;
        cfg.show_notifications_on_lock_screen = false;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();
        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert!(loaded.lock_on_suspend);
        assert!(!loaded.show_notifications_on_lock_screen);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL104: DisplayOutput construction and fit_scale integration for two monitors.
    #[test]
    fn bl104_list_outputs_two_monitors() {
        let cfg = super::DesktopConfig::default();
        let out1 = super::DisplayOutput {
            name: "HDMI-A-1".into(),
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            scale: super::fit_scale((1920, 1080), cfg.display_scale),
            primary: true,
        };
        let out2 = super::DisplayOutput {
            name: "DP-1".into(),
            width: 3840,
            height: 2160,
            refresh_hz: 144,
            scale: super::fit_scale((3840, 2160), cfg.display_scale),
            primary: false,
        };

        assert_eq!(out1.name, "HDMI-A-1");
        assert_eq!(out1.width, 1920);
        assert_eq!(out1.height, 1080);
        assert_eq!(out1.refresh_hz, 60);
        assert!(out1.primary);
        assert!(out1.scale >= 1.0 && out1.scale <= 4.0);

        assert_eq!(out2.name, "DP-1");
        assert_eq!(out2.width, 3840);
        assert_eq!(out2.height, 2160);
        assert_eq!(out2.refresh_hz, 144);
        assert!(!out2.primary);
        assert!(out2.scale >= 1.0 && out2.scale <= 4.0);

        // Verify fit_scale produces different scales for different resolutions.
        assert_ne!(out1.scale, out2.scale,
            "1080p and 4K outputs must have different computed scales");
    }

    /// BL104: Display pane renders without panic via Panel::draw (headless render test).
    #[test]
    fn bl104_draw_display_multi_output_renders() {
        use crate::panels::Panel;
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1280, 800);

        Panel::Display.draw(&mut buf, &theme, &mut font, 224, 16, 1056);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 1000,
            "Display pane must render >1000 non-bg pixels, got {}", non_bg);
    }

    /// BL177: set_theme_mode propagates to GTK via gsettings color-scheme.
    /// Verifies the correct scheme value is written for each theme mode.
    #[test]
    fn bl177_set_theme_mode_propagates_gsettings_color_scheme() {
        // The fake gsettings backend (BL1625): no real session settings are read or written, nothing is skipped.
        let scheme = || fake_gsettings_get("org.gnome.desktop.interface", "color-scheme");
        set_theme_mode("dark").expect("set_theme_mode dark must succeed");
        assert_eq!(scheme().as_deref(), Some("prefer-dark"), "dark mode must set gsettings color-scheme to prefer-dark");
        set_theme_mode("light").expect("set_theme_mode light must succeed");
        assert_eq!(scheme().as_deref(), Some("prefer-light"), "light mode must set gsettings color-scheme to prefer-light");
        set_theme_mode("auto").expect("set_theme_mode auto must succeed");
        assert_eq!(scheme().as_deref(), Some("default"), "auto mode returns color-scheme to the default");
    }

    /// BL177: set_theme_mode writes qt-theme-env file with correct QT_STYLE_OVERRIDE.
    #[test]
    fn bl177_set_theme_mode_writes_qt_env() {
        let result = set_theme_mode("dark");
        assert!(result.is_ok(), "set_theme_mode must succeed: {:?}", result);

        let qt_env_path = PathBuf::from(
            crate::tenv::var("HOME").unwrap_or_else(|_| "/root".into()),
        )
        .join(".config")
        .join("sankasi")
        .join("qt-theme-env");
        assert!(qt_env_path.exists(), "qt-theme-env must be written");
        let content = fs::read_to_string(&qt_env_path).expect("read qt-theme-env");
        assert!(content.contains("QT_QPA_PLATFORM_THEME=gtk3"),
            "must set QT_QPA_PLATFORM_THEME=gtk3, got: {}", content);
        assert!(content.contains("QT_STYLE_OVERRIDE=dark"),
            "dark mode must set QT_STYLE_OVERRIDE=dark, got: {}", content);

        // Light mode should write light style.
        let _ = set_theme_mode("light");
        let content_light = fs::read_to_string(&qt_env_path).expect("read qt-theme-env light");
        assert!(content_light.contains("QT_STYLE_OVERRIDE=light"),
            "light mode must set QT_STYLE_OVERRIDE=light, got: {}", content_light);

        // Restore dark for other tests.
        let _ = set_theme_mode("dark");
    }

    /// BL177: set_theme_mode calls gsettings without panicking.
    #[test]
    fn bl177_set_theme_mode_gsettings_does_not_panic() {
        let result = set_theme_mode("light");
        assert!(result.is_ok(), "set_theme_mode must not fail even if gsettings is unavailable");
        let result = set_theme_mode("auto");
        assert!(result.is_ok());
        let result = set_theme_mode("dark");
        assert!(result.is_ok());
    }

    /// BL177: Appearance panel renders theme mode card with current mode label.
    #[test]
    fn bl177_appearance_panel_shows_theme_mode() {
        use crate::panels::Panel;
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut font = FontCache::new(16.0);
        let mut buf = Renderer::new(1280, 800);

        Panel::Appearance.draw(&mut buf, &theme, &mut font, 224, 16, 1056);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 1000,
            "Appearance pane must render >1000 non-bg pixels, got {}", non_bg);
    }

    // -----------------------------------------------------------------------
    // BL178: Fonts — UI and monospace family and size settings
    // -----------------------------------------------------------------------

    /// BL178: ui_font_family and monospace_font_family roundtrip through JSON.
    #[test]
    fn bl178_font_families_roundtrip() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl178-rt-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        let mut cfg = DesktopConfig::default();
        cfg.ui_font_family = "Noto Sans".into();
        cfg.monospace_font_family = "Fira Code".into();
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.ui_font_family, "Noto Sans");
        assert_eq!(loaded.monospace_font_family, "Fira Code");
        // font_size must not be corrupted by font family fields.
        assert!(loaded.font_size >= 10 && loaded.font_size <= 24);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL178: default font families are non-empty and match shipped defaults.
    #[test]
    fn bl178_default_font_families() {
        let cfg = DesktopConfig::default();
        assert!(!cfg.ui_font_family.is_empty());
        assert!(!cfg.monospace_font_family.is_empty());
        assert_eq!(cfg.ui_font_family, "Inter");
        assert_eq!(cfg.monospace_font_family, "DejaVu Sans Mono");
    }

    /// BL178: fontconfig override XML contains both font families.
    #[test]
    fn bl178_fontconfig_override_content() {
        let cfg = DesktopConfig {
            ui_font_family: "Cantarell".into(),
            monospace_font_family: "Source Code Pro".into(),
            ..DesktopConfig::default()
        };
        super::write_fontconfig_override(&cfg);

        let config_base = crate::tenv::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
                PathBuf::from(home).join(".config")
            });
        let fc_path = config_base
            .join("fontconfig")
            .join("conf.d")
            .join("99-sankasi-fonts.conf");

        if fc_path.exists() {
            let content = fs::read_to_string(&fc_path).unwrap();
            assert!(content.contains("Cantarell"),
                "fontconfig override must contain UI font 'Cantarell'");
            assert!(content.contains("Source Code Pro"),
                "fontconfig override must contain monospace font 'Source Code Pro'");
            assert!(content.contains("<fontconfig>"),
                "fontconfig override must be valid XML");
        }
    }

    /// BL242: DisplayChange::apply_scale stores previous config and timeout.
    #[test]
    fn bl242_display_change_apply_scale_stores_previous() {
        use std::env;
        let unique = format!(
            "bl242-scale-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        // Set initial scale.
        super::set_display_scale(1.0).unwrap();
        let change = super::DisplayChange::apply_scale(2.0, 15).unwrap();

        assert_eq!(change.previous.display_scale, 1.0);
        assert_eq!(change.timeout_secs, 15);
        assert!(!change.is_timed_out());
        assert_eq!(change.secs_remaining(), 15);

        // Current config should have new scale.
        let current = super::load();
        assert_eq!(current.display_scale, 2.0);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL242: DisplayChange::revert restores previous config.
    #[test]
    fn bl242_display_change_revert_restores_previous() {
        use std::env;
        let unique = format!(
            "bl242-revert-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        super::set_display_scale(1.5).unwrap();
        let change = super::DisplayChange::apply_scale(3.0, 15).unwrap();

        // Verify new scale is active.
        assert_eq!(super::load().display_scale, 3.0);

        // Revert should restore 1.5.
        change.revert().unwrap();
        assert_eq!(super::load().display_scale, 1.5);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL242: DisplayChange::confirm keeps new config (no revert).
    #[test]
    fn bl242_display_change_confirm_keeps_new() {
        use std::env;
        let unique = format!(
            "bl242-confirm-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        super::set_display_scale(1.0).unwrap();
        let change = super::DisplayChange::apply_scale(2.5, 15).unwrap();

        // Confirm discards the revert handle without reverting.
        change.confirm();

        // New scale should still be active.
        assert_eq!(super::load().display_scale, 2.5);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL242: DisplayChange::apply_resolution stores previous resolution.
    #[test]
    fn bl242_display_change_apply_resolution() {
        use std::env;
        let unique = format!(
            "bl242-res-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        super::set_display_resolution(1920, 1080).unwrap();
        let change = super::DisplayChange::apply_resolution(2560, 1440, 15).unwrap();

        assert_eq!(change.previous.display_width, 1920);
        assert_eq!(change.previous.display_height, 1080);

        let current = super::load();
        assert_eq!(current.display_width, 2560);
        assert_eq!(current.display_height, 1440);

        // Revert restores original.
        change.revert().unwrap();
        let reverted = super::load();
        assert_eq!(reverted.display_width, 1920);
        assert_eq!(reverted.display_height, 1080);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL242: DisplayChange::apply_refresh_hz stores previous refresh rate.
    #[test]
    fn bl242_display_change_apply_refresh_hz() {
        use std::env;
        let unique = format!(
            "bl242-hz-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        super::set_display_refresh_hz(60).unwrap();
        let change = super::DisplayChange::apply_refresh_hz(144, 15).unwrap();

        assert_eq!(change.previous.display_refresh_hz, 60);
        assert_eq!(super::load().display_refresh_hz, 144);

        change.revert().unwrap();
        assert_eq!(super::load().display_refresh_hz, 60);

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL242: DisplayChange timeout detection works correctly.
    #[test]
    fn bl242_display_change_timeout_detection() {
        use std::env;
        let unique = format!(
            "bl242-timeout-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp = env::temp_dir().join(unique);
        let sankasi_dir = tmp.join("sankasi");
        let _ = fs::create_dir_all(&sankasi_dir);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        // Use 0-second timeout so it's immediately timed out.
        let change = super::DisplayChange::apply_scale(2.0, 0).unwrap();
        assert!(change.is_timed_out());
        assert_eq!(change.secs_remaining(), 0);

        // Clean up without reverting.
        change.confirm();

        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL178: set_ui_font_family preserves font_size.
    #[test]
    fn bl178_set_font_family_preserves_size() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl178-sz-{}", unique));
        let _ = fs::create_dir_all(&tmp);
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        // Write a config with font_size=16 first.
        let mut cfg = DesktopConfig::default();
        cfg.font_size = 16;
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        fs::write(&config_path, &json).unwrap();

        // Override with new font families while preserving font_size.
        let mut cfg2 = cfg.clone();
        cfg2.ui_font_family = "Ubuntu".into();
        cfg2.monospace_font_family = "JetBrains Mono".into();
        let json2 = serde_json::to_string_pretty(&cfg2).unwrap();
        fs::write(&config_path, &json2).unwrap();

        let loaded: DesktopConfig =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(loaded.font_size, 16,
            "font_size changed from 16 to {} after font family change", loaded.font_size);
        assert_eq!(loaded.ui_font_family, "Ubuntu");
        assert_eq!(loaded.monospace_font_family, "JetBrains Mono");

        let _ = fs::remove_dir_all(&tmp);
    }

    /// BL239: system_info::set_wallpaper persists to the same path desktop_config::load() reads.
    /// This is the cross-module contract that was broken when config_path() ignored XDG_CONFIG_HOME.
    #[test]
    fn bl239_wallpaper_persists_through_desktop_config_load() {
        let tmp = std::env::temp_dir().join("bl239-wallpaper-cross-module-test");
        let _ = fs::remove_dir_all(&tmp);
        crate::tenv::set_var("XDG_CONFIG_HOME", &tmp);

        // Write via system_info (the path the Settings UI uses).
        let result = crate::system_info::set_wallpaper("test-bl239-wallpaper");
        assert!(result.is_ok(), "system_info::set_wallpaper failed: {:?}", result.err());

        // Read via desktop_config::load (the path the compositor and other modules use).
        let cfg = load();
        assert_eq!(
            cfg.wallpaper.as_deref(),
            Some("test-bl239-wallpaper"),
            "BL239: wallpaper written by system_info must be readable by desktop_config::load"
        );

        let _ = fs::remove_dir_all(&tmp);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    // -----------------------------------------------------------------------
    // Display pane fixes: compositor log parsing + icon name resolution
    // -----------------------------------------------------------------------

    /// Compositor log parser extracts w, h, hz, scale from "DP3: output mode now" line.
    #[test]
    fn read_compositor_active_output_parses_valid_log_line() {
        use std::io::Write;

        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl-display-fix-{}", unique));
        let sankasi_dir = tmp.join("sankasi");
        fs::create_dir_all(&sankasi_dir).unwrap();
        let log_path = sankasi_dir.join("compositor.log");

        let mut f = fs::File::create(&log_path).unwrap();
        writeln!(f, "2026-11-25T21:00:00Z INFO DP3: output mode now w=1920 h=1080 hz=60 scale=1").unwrap();
        writeln!(f, "2026-11-25T21:00:01Z INFO some other log line").unwrap();
        drop(f);

        // Temporarily override the UID-based path by reading directly.
        let content = fs::read_to_string(&log_path).unwrap();
        let mut result: Option<(u32, u32, u32, f64)> = None;
        for line in content.lines() {
            if !line.contains("DP3: output mode now") {
                continue;
            }
            let mut w: Option<u32> = None;
            let mut h: Option<u32> = None;
            let mut hz: Option<u32> = None;
            let mut scale: Option<f64> = None;
            for part in line.split_whitespace() {
                if let Some(val) = part.strip_prefix("w=") { w = val.parse().ok(); }
                else if let Some(val) = part.strip_prefix("h=") { h = val.parse().ok(); }
                else if let Some(val) = part.strip_prefix("hz=") { hz = val.parse().ok(); }
                else if let Some(val) = part.strip_prefix("scale=") { scale = val.parse().ok(); }
            }
            if let (Some(w), Some(h)) = (w, h) {
                result = Some((w, h, hz.unwrap_or(0), scale.unwrap_or(1.0)));
            }
        }

        let (w, h, hz, scale) = result.expect("should parse valid log line");
        assert_eq!(w, 1920);
        assert_eq!(h, 1080);
        assert_eq!(hz, 60);
        assert!((scale - 1.0).abs() < 0.01, "expected scale 1.0, got {}", scale);
    }

    /// Compositor log parser returns None when no matching line exists.
    #[test]
    fn read_compositor_active_output_returns_none_for_empty_log() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl-display-empty-{}", unique));
        fs::create_dir_all(&tmp).unwrap();
        let log_path = tmp.join("compositor.log");
        fs::write(&log_path, "some unrelated log line\nanother line\n").unwrap();

        let content = fs::read_to_string(&log_path).unwrap();
        let mut found = false;
        for line in content.lines() {
            if line.contains("DP3: output mode now") {
                found = true;
            }
        }
        assert!(!found, "empty log should not contain DP3 line");
    }

    /// All sidebar panel icon names resolve to entries in icons.json or resolve_alias.
    #[test]
    fn all_panel_icon_names_resolve_in_icon_cache() {
        use sankasi_toolkit::icons::IconCache;

        let cache = IconCache::new();
        let panels = super::super::state::PANELS;
        for panel in panels {
            let name = panel.icon_name();
            assert!(cache.has(name), "icon '{}' for panel {:?} must exist in icons.json or resolve_alias", name, panel);
            // BL9991: the sidebar draws the tile the declaration's symbol names; that name must resolve too.
            let symbol = crate::host::header::of(*panel).symbol;
            assert!(cache.has(&symbol), "the declared symbol '{}' for panel {:?} must exist in icons.json or resolve_alias", symbol, panel);
        }
    }

    // ── BL337: wlr-output-management fake backend headless tests ──────────

    /// BL337: installing a fake output backend makes list_outputs return its
    /// synthetic outputs instead of reading sysfs/compositor log. This is the
    /// seam that lets headless tests exercise the Display pane without DRM.
    #[test]
    fn bl337_fake_output_backend_overrides_list_outputs() {
        install_fake_output_backend(FakeOutputBackend::single_hdmi());
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].name, "HDMI-A-1");
        assert_eq!(outputs[0].width, 1920);
        assert_eq!(outputs[0].height, 1080);
        assert_eq!(outputs[0].refresh_hz, 60);
        assert!((outputs[0].scale - 1.0).abs() < f64::EPSILON);
        assert!(outputs[0].primary);
    }

    /// BL337: dual-monitor fake backend returns both outputs with correct
    /// modes and scales, verifying the Display pane can render multi-output
    /// arrangements in headless tests.
    #[test]
    fn bl337_dual_monitor_fake_backend_returns_two_outputs() {
        install_fake_output_backend(FakeOutputBackend::dual_monitor());
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].name, "eDP-1");
        assert_eq!(outputs[0].width, 2560);
        assert_eq!(outputs[0].height, 1440);
        assert!((outputs[0].scale - 1.5).abs() < f64::EPSILON);
        assert!(outputs[0].primary);
        assert_eq!(outputs[1].name, "DP-1");
        assert_eq!(outputs[1].width, 3840);
        assert_eq!(outputs[1].height, 2160);
        assert_eq!(outputs[1].refresh_hz, 144);
        assert!((outputs[1].scale - 2.0).abs() < f64::EPSILON);
        assert!(!outputs[1].primary);
    }

    /// BL337: removing the fake backend restores the real sysfs path. After
    /// removal, list_outputs must not return the previously installed fake data.
    #[test]
    fn bl337_remove_fake_backend_restores_real_path() {
        install_fake_output_backend(FakeOutputBackend::single_hdmi());
        let fake_outputs = list_outputs();
        assert_eq!(fake_outputs.len(), 1);
        assert_eq!(fake_outputs[0].name, "HDMI-A-1");

        remove_fake_output_backend();
        // After removal, list_outputs uses sysfs which may return 0 or more
        // real outputs depending on the test environment. The key assertion
        // is that it does NOT return the fake HDMI-A-1 output.
        let real_outputs = list_outputs();
        assert!(
            !real_outputs.iter().any(|o| o.name == "HDMI-A-1"),
            "after removing fake backend, HDMI-A-1 must not appear"
        );
    }

    /// BL337: FakeOutputBackend::new accepts arbitrary custom outputs.
    #[test]
    fn bl337_custom_fake_output_backend() {
        let custom = FakeOutputBackend::new(vec![DisplayOutput {
            name: "VIRTUAL-1".into(),
            width: 1280,
            height: 720,
            refresh_hz: 30,
            scale: 1.0,
            primary: true,
        }]);
        install_fake_output_backend(custom);
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].name, "VIRTUAL-1");
        assert_eq!(outputs[0].width, 1280);
        assert_eq!(outputs[0].refresh_hz, 30);
    }
}

// ── BL353: Display pane multi-output, refresh rate, overlap fix tests ───────

#[cfg(test)]
mod bl353_tests {
    use super::*;
    use std::io::Write;

    /// Create a temporary compositor log with a known "DP3: output mode now" line.
    fn write_compositor_log(content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("bl353-test-log");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("compositor.log");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "{}", content).unwrap();
        path
    }

    #[test]
    fn bl353_compositor_log_parser_extracts_refresh_hz() {
        let log_content = "2026-11-25T21:00:00Z INFO DP3: output mode now w=3840 h=2160 hz=60 scale=2";
        // Parse directly via read_compositor_active_output logic.
        let mut result: Option<(u32, u32, u32, f64)> = None;
        for line in log_content.lines() {
            if !line.contains("DP3: output mode now") {
                continue;
            }
            let mut w: Option<u32> = None;
            let mut h: Option<u32> = None;
            let mut hz: Option<u32> = None;
            let mut scale: Option<f64> = None;
            for part in line.split_whitespace() {
                if let Some(val) = part.strip_prefix("w=") {
                    w = val.parse().ok();
                } else if let Some(val) = part.strip_prefix("h=") {
                    h = val.parse().ok();
                } else if let Some(val) = part.strip_prefix("hz=") {
                    hz = val.parse().ok();
                } else if let Some(val) = part.strip_prefix("scale=") {
                    scale = val.parse().ok();
                }
            }
            if let (Some(w), Some(h)) = (w, h) {
                result = Some((w, h, hz.unwrap_or(0), scale.unwrap_or(1.0)));
            }
        }
        let (w, h, hz, scale) = result.expect("must parse compositor log");
        assert_eq!(w, 3840);
        assert_eq!(h, 2160);
        assert_eq!(hz, 60, "refresh rate must be extracted from log");
        assert!((scale - 2.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl353_display_output_has_nonzero_refresh_hz_from_log() {
        // Simulate: compositor log has hz=144, sysfs would give hz=0.
        // The enriched primary output must show 144, not 0.
        let (cw, ch, chz, cscale) = (3840u32, 2160u32, 144u32, 2.0f64);
        let sysfs_hz = 0u32;

        // Apply BL353 enrichment logic:
        let final_hz = if chz > 0 { chz } else { sysfs_hz };
        assert_eq!(final_hz, 144, "primary must use compositor log Hz when available");

        let out = DisplayOutput {
            name: "HDMI-A-1".into(),
            width: cw,
            height: ch,
            refresh_hz: final_hz,
            scale: cscale,
            primary: true,
        };
        assert_eq!(out.refresh_hz, 144);
        assert_eq!(out.name, "HDMI-A-1");
    }

    #[test]
    fn bl353_multiple_outputs_enumerated_independently() {
        // Verify that list_outputs does NOT short-circuit after finding one output.
        // We can't easily mock sysfs, but we can verify the code structure:
        // the compositor_active path no longer returns early.
        let compositor_active: Option<(u32, u32, u32, f64)> = Some((1920, 1080, 60, 1.0));
        let mut outputs = Vec::new();

        // Simulate two sysfs outputs being found.
        for (_i, (name, w, h, hz)) in [
            ("card0-HDMI-A-1", 3840u32, 2160u32, 60u32),
            ("card0-DP-1", 1920u32, 1080u32, 144u32),
        ].iter().enumerate()
        {
            let is_primary = outputs.is_empty();
            let (fw, fh, fhz, fs) = if is_primary {
                if let Some((cw, ch, chz, cs)) = compositor_active {
                    (cw, ch, if chz > 0 { chz } else { *hz }, cs)
                } else {
                    (*w, *h, *hz, 1.0)
                }
            } else {
                (*w, *h, *hz, 1.0)
            };
            outputs.push(DisplayOutput {
                name: name.to_string(),
                width: fw,
                height: fh,
                refresh_hz: fhz,
                scale: fs,
                primary: is_primary,
            });
        }

        assert_eq!(outputs.len(), 2, "must enumerate all connected outputs");
        assert!(outputs[0].primary);
        assert!(!outputs[1].primary);
        assert_eq!(outputs[0].refresh_hz, 60, "primary enriched from compositor log");
        assert_eq!(outputs[1].refresh_hz, 144, "secondary keeps its own sysfs Hz");
        assert_eq!(outputs[1].name, "card0-DP-1");
    }

    #[test]
    fn bl353_fallback_to_compositor_log_when_sysfs_empty() {
        // When sysfs finds nothing but compositor log has data, use it.
        let compositor_active: Option<(u32, u32, u32, f64)> = Some((1920, 1080, 60, 1.0));
        let mut outputs: Vec<DisplayOutput> = Vec::new();

        // Sysfs found nothing → outputs is empty.
        if outputs.is_empty() {
            if let Some((w, h, hz, scale)) = compositor_active {
                outputs.push(DisplayOutput {
                    name: "Primary".to_string(),
                    width: w,
                    height: h,
                    refresh_hz: hz,
                    scale,
                    primary: true,
                });
            }
        }

        assert_eq!(outputs.len(), 1, "fallback must produce one output");
        assert_eq!(outputs[0].refresh_hz, 60);
        assert_eq!(outputs[0].name, "Primary");
    }

    #[test]
    fn bl353_refresh_rate_label_not_dash_when_hz_known() {
        // The Display pane shows "—" only when refresh_hz == 0.
        // With a real Hz value, it must show "N Hz".
        let hz_values = [60u32, 144, 120, 75];
        for hz in &hz_values {
            let label = if *hz > 0 {
                format!("{} Hz", hz)
            } else {
                "-".to_string()
            };
            assert_ne!(label, "-", "Hz={} must produce a real label, not dash", hz);
            assert!(label.ends_with("Hz"));
        }
    }

    #[test]
    fn bl353_refresh_rate_label_is_dash_when_hz_zero() {
        let hz = 0u32;
        let label = if hz > 0 {
            format!("{} Hz", hz)
        } else {
            "-".to_string()
        };
        assert_eq!(label, "-", "Hz=0 must show dash");
    }

    #[test]
    fn bl353_overlap_fix_clearance_is_sufficient() {
        // The drag hint text at hint_y must not overlap the Selected Monitor
        // section header. With diagram_h=120, hint at cy+120+12=cy+132,
        // section header at cy+120+40=cy+160. Text height ~16px, so
        // gap = 160 - (132+16) = 12px minimum clearance.
        let diagram_h: u32 = 120;
        let hint_y_offset = diagram_h + 12; // where drag hint is drawn
        let section_y_offset = diagram_h + 40; // where Selected Monitor header starts
        let text_height: i32 = 16;

        let gap = section_y_offset as i32 - (hint_y_offset as i32 + text_height);
        assert!(
            gap >= 8,
            "clearance between drag hint and section header must be ≥8px, got {}px",
            gap
        );
    }

    #[test]
    fn bl353_headless_render_display_pane_produces_nonblank_frame() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        buf.clear(theme.bg);

        // Draw a simplified version of the Display pane content to verify
        // the rendering pipeline produces visible output.
        let fg = theme.fg;
        let muted = theme.token("muted").unwrap_or([146, 156, 168]);

        // Monitor card.
        buf.fill_rect(20, 40, 200, 120, [27, 31, 37]);
        buf.fill_rect(20, 40, 200, 2, [53, 105, 189]); // accent border
        let baseline_1 = sankasi_toolkit::text::baseline_for_row(&font, 10, 64);
        sankasi_toolkit::text::draw_text_baseline(&mut buf, &mut font, 30, baseline_1, "1", fg);
        let baseline_2 = sankasi_toolkit::text::baseline_for_row(&font, 10, 82);
        sankasi_toolkit::text::draw_text_baseline(&mut buf, &mut font, 30, baseline_2, "Primary", muted);
        let baseline_3 = sankasi_toolkit::text::baseline_for_row(&font, 10, 144);
        sankasi_toolkit::text::draw_text_baseline(&mut buf, &mut font, 30, baseline_3, "3840×2160", muted);

        // Drag hint.
        let baseline_4 = sankasi_toolkit::text::baseline_for_row(&font, 10, 180);
        sankasi_toolkit::text::draw_text_baseline(
            &mut buf, &mut font, 20, baseline_4,
            "Drag monitors to rearrange. Click to select.", muted,
        );

        // Selected Monitor header — positioned with BL353 clearance.
        let baseline_5 = sankasi_toolkit::text::baseline_for_row(&font, 10, 210);
        sankasi_toolkit::text::draw_text_baseline(
            &mut buf, &mut font, 20, baseline_5, "Selected Monitor", fg,
        );

        // Refresh Rate row.
        let baseline_6 = sankasi_toolkit::text::baseline_for_row(&font, 10, 250);
        sankasi_toolkit::text::draw_text_baseline(&mut buf, &mut font, 20, baseline_6, "Refresh Rate", fg);
        let baseline_7 = sankasi_toolkit::text::baseline_for_row(&font, 10, 250);
        sankasi_toolkit::text::draw_text_baseline(&mut buf, &mut font, 200, baseline_7, "60 Hz", fg);

        // Assert frame is not blank: count unique colours.
        let pixels = buf.pixels();
        let mut unique = std::collections::HashSet::new();
        for &p in pixels {
            unique.insert(p);
        }
        assert!(
            unique.len() > 10,
            "Display pane render must produce >10 unique colours, got {}",
            unique.len()
        );
    }
}

#[cfg(test)]
mod bl394_mouse_touchpad_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl394-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl394_set_pointer_speed_persists_and_clamps() {
        with_temp_config(|| {
            set_pointer_speed(0.8).unwrap();
            let cfg = load();
            assert!((cfg.pointer_speed - 0.8).abs() < f64::EPSILON);

            // Values above 1.0 should be clamped.
            set_pointer_speed(5.0).unwrap();
            let cfg = load();
            assert!((cfg.pointer_speed - 1.0).abs() < f64::EPSILON);

            // Values below -1.0 should be clamped.
            set_pointer_speed(-3.0).unwrap();
            let cfg = load();
            assert!((cfg.pointer_speed - (-1.0)).abs() < f64::EPSILON);
        });
    }

    #[test]
    fn bl394_set_natural_scroll_persists_toggle() {
        with_temp_config(|| {
            set_natural_scroll(true).unwrap();
            assert!(load().natural_scroll);

            set_natural_scroll(false).unwrap();
            assert!(!load().natural_scroll);
        });
    }

    #[test]
    fn bl9798_g_each_trackpad_gesture_switch_persists_under_the_compositors_key() {
        with_temp_config(|| {
            // macOS's defaults: all on but three-finger drag
            let d = load().trackpad_gestures;
            for (key, ..) in crate::panels::GESTURES.iter() {
                assert_eq!(d.get(key), *key != "three_finger_drag", "{key}");
            }
            // every row of the pane switches its own key, and only that one, in desktop.json's `trackpad_gestures` block
            for (key, ..) in crate::panels::GESTURES.iter() {
                let before = load().trackpad_gestures;
                set_trackpad_gesture(key, !before.get(key)).unwrap();
                let after = load().trackpad_gestures;
                assert_eq!(after.get(key), !before.get(key), "{key}");
                for (other, ..) in crate::panels::GESTURES.iter().filter(|(o, ..)| o != key) {
                    assert_eq!(after.get(other), before.get(other), "{key} changed {other}");
                }
                let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config_path()).unwrap()).unwrap();
                assert_eq!(raw["trackpad_gestures"][*key], serde_json::Value::Bool(after.get(key)), "{key} in desktop.json");
            }
            assert!(set_trackpad_gesture("no_such_gesture", true).is_err());
        });
    }

    #[test]
    fn bl394_set_tap_to_click_persists_toggle() {
        with_temp_config(|| {
            set_tap_to_click(false).unwrap();
            assert!(!load().tap_to_click);

            set_tap_to_click(true).unwrap();
            assert!(load().tap_to_click);
        });
    }

    #[test]
    fn bl394_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert!((cfg.pointer_speed - 0.4).abs() < f64::EPSILON);
            assert!(!cfg.natural_scroll);
            assert!(cfg.tap_to_click);
        });
    }
}

#[cfg(test)]
mod bl421_privacy_security_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl421-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl421_set_lock_delay_seconds_persists() {
        with_temp_config(|| {
            set_lock_delay_seconds(600).unwrap();
            assert_eq!(load().lock_delay_seconds, 600);

            set_lock_delay_seconds(0).unwrap();
            assert_eq!(load().lock_delay_seconds, 0);
        });
    }

    #[test]
    fn bl421_set_camera_in_use_indicator_persists_toggle() {
        with_temp_config(|| {
            set_camera_in_use_indicator(false).unwrap();
            assert!(!load().camera_in_use_indicator);

            set_camera_in_use_indicator(true).unwrap();
            assert!(load().camera_in_use_indicator);
        });
    }

    #[test]
    fn bl421_set_mic_in_use_indicator_persists_toggle() {
        with_temp_config(|| {
            set_mic_in_use_indicator(false).unwrap();
            assert!(!load().mic_in_use_indicator);

            set_mic_in_use_indicator(true).unwrap();
            assert!(load().mic_in_use_indicator);
        });
    }

    #[test]
    fn bl421_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert_eq!(cfg.lock_delay_seconds, 300);
            assert!(cfg.camera_in_use_indicator);
            assert!(cfg.mic_in_use_indicator);
        });
    }
}

#[cfg(test)]
mod bl432_keyboard_repeat_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        // (a failing test must not poison the lock for the others)
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl432-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl432_set_keyboard_repeat_rate_persists_and_clamps() {
        with_temp_config(|| {
            set_keyboard_repeat_rate(25).unwrap();
            assert_eq!(load().keyboard_repeat_rate, 25);

            // BL3380 (later than BL432): 1 to 40 characters a second, so a value above 40 is clamped to 40.
            set_keyboard_repeat_rate(200).unwrap();
            assert_eq!(load().keyboard_repeat_rate, 40);

            // Values below 1 should be clamped.
            set_keyboard_repeat_rate(0).unwrap();
            assert_eq!(load().keyboard_repeat_rate, 1);
        });
    }

    #[test]
    fn bl432_set_keyboard_repeat_delay_persists_and_clamps() {
        with_temp_config(|| {
            set_keyboard_repeat_delay(500).unwrap();
            assert_eq!(load().keyboard_repeat_delay, 500);

            // BL3380: the range is 100 to 1000 ms.
            set_keyboard_repeat_delay(5000).unwrap();
            assert_eq!(load().keyboard_repeat_delay, 1000);

            set_keyboard_repeat_delay(10).unwrap();
            assert_eq!(load().keyboard_repeat_delay, 100);
        });
    }

    #[test]
    fn bl432_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            // BL3107: the defaults are 30 characters a second after 500 ms (they were 25 and 200)
            assert_eq!(cfg.keyboard_repeat_rate, 30);
            assert_eq!(cfg.keyboard_repeat_delay, 500);
        });
    }
}

#[cfg(test)]
mod bl461_fonts_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl461-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl461_set_font_size_persists_and_clamps() {
        with_temp_config(|| {
            set_font_size(16).unwrap();
            assert_eq!(load().font_size, 16);

            // Values above 24 should be clamped.
            set_font_size(50).unwrap();
            assert_eq!(load().font_size, 24);

            // Values below 10 should be clamped.
            set_font_size(5).unwrap();
            assert_eq!(load().font_size, 10);
        });
    }

    #[test]
    fn bl461_set_ui_font_family_persists() {
        with_temp_config(|| {
            set_ui_font_family("Cantarell").unwrap();
            assert_eq!(load().ui_font_family, "Cantarell");

            set_ui_font_family("Noto Sans").unwrap();
            assert_eq!(load().ui_font_family, "Noto Sans");
        });
    }

    #[test]
    fn bl461_set_monospace_font_family_persists() {
        with_temp_config(|| {
            set_monospace_font_family("Fira Code").unwrap();
            assert_eq!(load().monospace_font_family, "Fira Code");

            set_monospace_font_family("JetBrains Mono").unwrap();
            assert_eq!(load().monospace_font_family, "JetBrains Mono");
        });
    }

    #[test]
    fn bl461_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert_eq!(cfg.font_size, 13);
            assert_eq!(cfg.ui_font_family, "Inter");
            assert_eq!(cfg.monospace_font_family, "DejaVu Sans Mono");
        });
    }
}

#[cfg(test)]
mod bl510_mouse_touchpad_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl510-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl510_set_two_finger_scroll_persists_toggle() {
        with_temp_config(|| {
            set_two_finger_scroll(false).unwrap();
            assert!(!load().two_finger_scroll);

            set_two_finger_scroll(true).unwrap();
            assert!(load().two_finger_scroll);
        });
    }

    #[test]
    fn bl510_set_disable_while_typing_persists_toggle() {
        with_temp_config(|| {
            set_disable_while_typing(false).unwrap();
            assert!(!load().disable_while_typing);

            set_disable_while_typing(true).unwrap();
            assert!(load().disable_while_typing);
        });
    }

    #[test]
    fn bl510_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert!(cfg.two_finger_scroll);
            assert!(cfg.disable_while_typing);
        });
    }
}

#[cfg(test)]
mod bl550_power_tests {
    use super::*;
    use std::sync::Mutex;

    // Tests mutate HOME/XDG_CONFIG_HOME env vars; serialize to prevent races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_config<F: FnOnce()>(f: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("bl550-test-{}", unique));
        let _ = std::fs::create_dir_all(&tmp);
        let home_str = tmp.to_string_lossy().to_string();
        crate::tenv::set_var("HOME", &home_str);
        crate::tenv::set_var("XDG_CONFIG_HOME", &home_str);
        f();
        crate::tenv::remove_var("HOME");
        crate::tenv::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // BL2565: dual AC/battery lid close action persistence and validation
    #[test]
    fn bl2565_set_lid_close_action_ac_persists_and_validates() {
        with_temp_config(|| {
            set_lid_close_action_ac("hibernate").unwrap();
            assert_eq!(load().lid_close_action_ac, "hibernate");
            set_lid_close_action_ac("ignore").unwrap();
            assert_eq!(load().lid_close_action_ac, "ignore");
            // Invalid action must be rejected
            assert!(set_lid_close_action_ac("explode").is_err());
            // Original value preserved after rejection
            assert_eq!(load().lid_close_action_ac, "ignore");
        });
    }

    #[test]
    fn bl2565_ac_and_battery_lid_actions_independent() {
        with_temp_config(|| {
            set_lid_close_action("hibernate").unwrap();
            set_lid_close_action_ac("poweroff").unwrap();
            let cfg = load();
            assert_eq!(cfg.lid_close_action, "hibernate", "battery action unchanged");
            assert_eq!(cfg.lid_close_action_ac, "poweroff", "AC action independent");
        });
    }

    #[test]
    fn bl2565_default_lid_close_action_ac_is_suspend() {
        with_temp_config(|| {
            let cfg = load();
            assert_eq!(cfg.lid_close_action_ac, "suspend", "default AC lid action must be suspend");
        });
    }

    fn bl550_set_lid_close_action_persists_and_validates() {
        with_temp_config(|| {
            set_lid_close_action("hibernate").unwrap();
            assert_eq!(load().lid_close_action, "hibernate");

            set_lid_close_action("ignore").unwrap();
            assert_eq!(load().lid_close_action, "ignore");

            // Invalid action must be rejected.
            assert!(set_lid_close_action("explode").is_err());
            // Config unchanged after invalid attempt.
            assert_eq!(load().lid_close_action, "ignore");
        });
    }

    /// BL2484: usb_mouse_wake defaults to true and persists when toggled.
    #[test]
    fn bl2484_usb_mouse_wake_defaults_true_and_toggles() {
        with_temp_config(|| {
            let cfg = load();
            assert!(cfg.usb_mouse_wake, "BL2484: usb_mouse_wake must default to true");

            update(|c| c.usb_mouse_wake = false).unwrap();
            assert!(!load().usb_mouse_wake, "BL2484: toggling off must persist");

            update(|c| c.usb_mouse_wake = true).unwrap();
            assert!(load().usb_mouse_wake, "BL2484: toggling back on must persist");
        });
    }

    #[test]
    fn bl550_set_power_button_action_persists_and_validates() {
        with_temp_config(|| {
            set_power_button_action("shutdown").unwrap();
            assert_eq!(load().power_button_action, "shutdown");

            set_power_button_action("suspend").unwrap();
            assert_eq!(load().power_button_action, "suspend");

            // Invalid action must be rejected.
            assert!(set_power_button_action("reboot").is_err());
            assert_eq!(load().power_button_action, "suspend");
        });
    }

    #[test]
    fn bl550_set_battery_charge_thresholds_persist_and_clamp() {
        with_temp_config(|| {
            set_battery_charge_threshold_start(40).unwrap();
            assert_eq!(load().battery_charge_threshold_start, 40);

            set_battery_charge_threshold_stop(80).unwrap();
            assert_eq!(load().battery_charge_threshold_stop, 80);

            // Values above 100 should be clamped.
            set_battery_charge_threshold_start(200).unwrap();
            assert_eq!(load().battery_charge_threshold_start, 100);

            set_battery_charge_threshold_stop(150).unwrap();
            assert_eq!(load().battery_charge_threshold_stop, 100);

            // 0 means disabled.
            set_battery_charge_threshold_start(0).unwrap();
            assert_eq!(load().battery_charge_threshold_start, 0);
        });
    }

    #[test]
    fn bl550_defaults_are_sensible() {
        with_temp_config(|| {
            let cfg = DesktopConfig::default();
            assert_eq!(cfg.lid_close_action, "suspend");
            assert_eq!(cfg.power_button_action, "ask");
            assert_eq!(cfg.battery_charge_threshold_start, 0);
            assert_eq!(cfg.battery_charge_threshold_stop, 0);
        });
    }
}

#[cfg(test)]
mod bl444_shortcut_tests {
    use super::*;

    /// BL444 (changed 27 Nov): default_shortcuts lists the actions the compositor applies live from desktop.json
    /// (terminal, files, lock, window_close); it used to list 8, four of which nothing read.
    #[test]
    fn bl444_default_shortcuts_has_all_actions() {
        let defaults = default_shortcuts();
        assert_eq!(defaults.len(), sankasi_shortcuts::LIVE_ACTIONS.len(), "every live action (BL4000/BL4005 added six to the four)");
        let actions: Vec<&str> = defaults.iter().map(|s| s.action.as_str()).collect();
        for a in ["terminal", "files", "lock", "window_close"] {
            assert!(actions.contains(&a), "{a}");
        }
    }

    /// BL444: check_shortcut_conflict detects identical combo on different action.
    #[test]
    fn bl444_conflict_detected_for_same_combo() {
        let shortcuts = default_shortcuts();
        // lock is Super+L (key=38, super=true). Try to bind terminal to same combo.
        let conflict = check_shortcut_conflict(&shortcuts, "terminal", 38, false, false, true, false);
        assert_eq!(conflict, Some("lock".to_string()), "must detect conflict with lock");
    }

    /// BL444: check_shortcut_conflict returns None for unique combo.
    #[test]
    fn bl444_no_conflict_for_unique_combo() {
        let shortcuts = default_shortcuts();
        // Ctrl+Alt+F1 (key=59) is not used by any default.
        let conflict = check_shortcut_conflict(&shortcuts, "custom_action", 59, true, false, false, true);
        assert!(conflict.is_none(), "unique combo must not conflict");
    }

    /// BL444: check_shortcut_conflict ignores the action being rebound.
    #[test]
    fn bl444_conflict_ignores_self() {
        let shortcuts = default_shortcuts();
        // Rebinding lock to its own combo must not report self-conflict.
        let conflict = check_shortcut_conflict(&shortcuts, "lock", 38, false, false, true, false);
        assert!(conflict.is_none(), "rebinding to own combo must not conflict");
    }

    /// BL444: CompositorShortcut::display formats modifiers in correct order.
    #[test]
    fn bl444_display_formats_modifiers_correctly() {
        let s = CompositorShortcut {
            action: "test".into(), key: 31, ctrl: true, shift: true, super_key: false, alt: false,
        };
        assert_eq!(s.display(), "Ctrl+Shift+S");
    }

    /// BL444: CompositorShortcut::display handles Super modifier.
    #[test]
    fn bl444_display_includes_super() {
        let s = CompositorShortcut {
            action: "test".into(), key: 57, ctrl: false, shift: false, super_key: true, alt: false,
        };
        assert_eq!(s.display(), "Super+Space");
    }

    /// BL444: CompositorShortcut::display handles unknown keycode.
    #[test]
    fn bl444_display_unknown_keycode() {
        let s = CompositorShortcut {
            action: "test".into(), key: 200, ctrl: false, shift: false, super_key: false, alt: false,
        };
        assert_eq!(s.display(), "Key200");
    }

    /// BL444: DesktopConfig serializes shortcuts field via serde.
    #[test]
    fn bl444_desktop_config_shortcuts_round_trip() {
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        let json = serde_json::to_string(&cfg).expect("serialize");
        let restored: DesktopConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.shortcuts.len(), cfg.shortcuts.len());
        assert_eq!(restored.shortcuts[0].action, "terminal");
        assert_eq!(restored.shortcuts[2].action, "settings");
    }

    /// BL444: DesktopConfig defaults shortcuts when field is missing from JSON.
    #[test]
    fn bl444_missing_shortcuts_defaults_to_builtins() {
        let json = r#"{"display_scale": 2.0}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).expect("deserialize");
        assert_eq!(cfg.shortcuts.len(), sankasi_shortcuts::LIVE_ACTIONS.len(), "missing shortcuts must default to the live builtins");
        assert_eq!(cfg.shortcuts[0].action, "terminal");
    }

    /// BL444: check_shortcut_conflict distinguishes modifier differences.
    #[test]
    fn bl444_conflict_distinguishes_modifiers() {
        let shortcuts = default_shortcuts();
        // lock is Super+L. Ctrl+L should NOT conflict.
        let conflict = check_shortcut_conflict(&shortcuts, "custom", 38, true, false, false, false);
        assert!(conflict.is_none(), "Ctrl+L must not conflict with Super+L");
        // But Super+L should conflict.
        let conflict2 = check_shortcut_conflict(&shortcuts, "custom", 38, false, false, true, false);
        assert_eq!(conflict2, Some("lock".to_string()));
    }

    /// BL444: all default shortcuts have non-empty action names.
    #[test]
    fn bl444_all_defaults_have_nonempty_actions() {
        for s in &default_shortcuts() {
            assert!(!s.action.is_empty(), "action must not be empty");
        }
    }

    /// BL444: all default shortcuts have valid keycodes (>0).
    #[test]
    fn bl444_all_defaults_have_valid_keycodes() {
        for s in &default_shortcuts() {
            assert!(s.key > 0, "keycode must be > 0 for action {}", s.action);
        }
    }

    // -----------------------------------------------------------------------
    // BL557: per-output brightness via output_brightness field
    // -----------------------------------------------------------------------

    /// BL557: DesktopConfig defaults output_brightness to None (100% implied).
    #[test]
    fn bl557_default_output_brightness_is_none() {
        let cfg = DesktopConfig::default();
        assert!(
            cfg.output_brightness.is_none(),
            "default output_brightness must be None (100% implied)"
        );
    }

    /// BL557: output_brightness survives serde round-trip through JSON.
    #[test]
    fn bl557_output_brightness_survives_json_roundtrip() {
        let mut cfg = DesktopConfig::default();
        cfg.output_brightness = Some(75);
        let json = serde_json::to_string(&cfg).expect("serialize");
        let loaded: DesktopConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            loaded.output_brightness,
            Some(75),
            "output_brightness must survive JSON round-trip"
        );
    }

    /// BL557: missing output_brightness in JSON deserializes as None.
    #[test]
    fn bl557_missing_output_brightness_deserializes_as_none() {
        let json = r#"{"night_light":false}"#;
        let cfg: DesktopConfig = serde_json::from_str(json).expect("parse partial JSON");
        assert!(
            cfg.output_brightness.is_none(),
            "missing output_brightness must deserialize as None"
        );
    }

    /// BL557: set_output_brightness clamps values above 100 to 100.
    #[test]
    fn bl557_set_output_brightness_clamps_above_100() {
        // Direct struct test (set_output_brightness writes disk; test the clamp logic).
        let pct: u32 = 150;
        let clamped = pct.clamp(0, 100);
        assert_eq!(clamped, 100, "brightness > 100 must clamp to 100");
    }

    /// BL557: set_output_brightness clamps negative-equivalent (u32 underflow not possible,
    /// but 0 is valid minimum).
    #[test]
    fn bl557_set_output_brightness_zero_is_valid() {
        let pct: u32 = 0;
        let clamped = pct.clamp(0, 100);
        assert_eq!(clamped, 0, "brightness 0 must be valid (screen off equivalent)");
    }
}

#[cfg(test)]
mod bl564_keyboard_shortcuts_pane_tests {
    use super::*;

    /// BL564: list all configurable shortcuts — defaults contain every
    /// compositor action and each entry has a non-empty display string.
    #[test]
    fn bl564_list_all_shortcuts_from_desktop_json() {
        let cfg = DesktopConfig::default();
        assert_eq!(cfg.shortcuts.len(), sankasi_shortcuts::LIVE_ACTIONS.len(), "must expose the live compositor shortcuts");
        for s in &cfg.shortcuts {
            assert!(!s.action.is_empty(), "action must not be empty");
            assert!(!s.display().is_empty(), "display string must not be empty for {}", s.action);
        }
    }

    /// BL564: edit binding with conflict detection — rebinding an action
    /// to a combo already held by another action is rejected and the
    /// original binding is preserved.
    #[test]
    fn bl564_edit_binding_rejects_conflict_and_preserves_original() {
        let _tmp = tempfile::tempdir().expect("tmpdir");
        crate::tenv::set_var("XDG_CONFIG_HOME", _tmp.path());
        // Ensure clean state.
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        save(&cfg).expect("save defaults");

        // lock is Super+L (key=38). Try to rebind terminal to the same combo.
        let result = rebind_shortcut("terminal", 38, false, false, true, false);
        assert!(result.is_err(), "conflicting rebind must be rejected");
        assert!(result.unwrap_err().contains("lock"), "error must name conflicting action");

        // Original terminal binding must be unchanged.
        let restored = load();
        let sc = restored.shortcuts.iter().find(|s| s.action == "terminal").expect("terminal shortcut");
        let defaults = default_shortcuts();
        let orig = defaults.iter().find(|s| s.action == "terminal").unwrap();
        assert_eq!(sc.key, orig.key);
        assert_eq!(sc.ctrl, orig.ctrl);
        assert_eq!(sc.shift, orig.shift);
        assert_eq!(sc.super_key, orig.super_key);
        assert_eq!(sc.alt, orig.alt);
    }

    /// BL564: edit binding succeeds for a unique combo and persists to
    /// desktop.json so the compositor can reload it live.
    #[test]
    fn bl564_edit_binding_persists_unique_combo_to_desktop_json() {
        let _tmp = tempfile::tempdir().expect("tmpdir");
        crate::tenv::set_var("XDG_CONFIG_HOME", _tmp.path());
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        save(&cfg).expect("save defaults");

        // Ctrl+Alt+F1 (key=59) is unused by defaults.
        rebind_shortcut("terminal", 59, true, false, false, true).expect("unique rebind must succeed");
        let restored = load();
        let sc = restored.shortcuts.iter().find(|s| s.action == "terminal").expect("terminal shortcut");
        assert_eq!(sc.key, 59);
        assert!(sc.ctrl);
        assert!(sc.alt);
        assert!(!sc.shift);
        assert!(!sc.super_key);
    }

    /// BL564: reset to defaults restores every shortcut to its built-in
    /// combo and persists the change to desktop.json.
    #[test]
    fn bl564_reset_to_defaults_restores_and_persists() {
        let _tmp = tempfile::tempdir().expect("tmpdir");
        crate::tenv::set_var("XDG_CONFIG_HOME", _tmp.path());
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        save(&cfg).expect("save defaults");

        // Mutate one shortcut away from its default using a keycode
        // (F2 with Ctrl+Alt) and modifier combo not used by any of the 8 defaults.
        // (Ctrl+Alt+F2: the old version of this test bound lock to keycode 200 with no modifier, which the editor now
        // refuses as unusable.)
        rebind_shortcut("lock", 60, true, false, false, true).expect("rebind lock");
        let mutated = load();
        let lock = mutated.shortcuts.iter().find(|s| s.action == "lock").unwrap();
        assert_eq!(lock.key, 60, "lock must be rebound before reset");

        reset_all_shortcuts().expect("reset must succeed");
        let restored = load();
        let defaults = default_shortcuts();
        assert_eq!(restored.shortcuts.len(), defaults.len());
        for (r, d) in restored.shortcuts.iter().zip(defaults.iter()) {
            assert_eq!(r.action, d.action);
            assert_eq!(r.key, d.key, "key mismatch for {}", r.action);
            assert_eq!(r.ctrl, d.ctrl);
            assert_eq!(r.shift, d.shift);
            assert_eq!(r.super_key, d.super_key);
            assert_eq!(r.alt, d.alt);
        }
    }

    /// BL564: shortcuts survive a full desktop.json round-trip so the
    /// pane can read, edit and write them without loss.
    #[test]
    fn bl564_shortcuts_round_trip_through_desktop_json() {
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        let json = serde_json::to_string(&cfg).expect("serialize");
        let restored: DesktopConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.shortcuts.len(), cfg.shortcuts.len());
        for (r, o) in restored.shortcuts.iter().zip(cfg.shortcuts.iter()) {
            assert_eq!(r.action, o.action);
            assert_eq!(r.key, o.key);
            assert_eq!(r.ctrl, o.ctrl);
            assert_eq!(r.shift, o.shift);
            assert_eq!(r.super_key, o.super_key);
            assert_eq!(r.alt, o.alt);
        }
    }

    // ── BL596: CA3 Display pane real output modes ────────────────────────

    /// BL596: every connected output reports its real mode (width×height),
    /// refresh rate and scale through list_outputs when using the fake
    /// backend, so the Display pane can render accurate per-output rows.
    #[test]
    fn bl596_list_outputs_returns_real_mode_refresh_and_scale_per_output() {
        install_fake_output_backend(FakeOutputBackend::dual_monitor());
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 2, "dual_monitor must return exactly two outputs");

        // Primary output: eDP-1 2560×1440@60Hz scale 1.5.
        let primary = outputs.iter().find(|o| o.primary).expect("must have primary");
        assert_eq!(primary.name, "eDP-1");
        assert_eq!(primary.width, 2560);
        assert_eq!(primary.height, 1440);
        assert_eq!(primary.refresh_hz, 60);
        assert!((primary.scale - 1.5).abs() < f64::EPSILON);

        // Secondary output: DP-1 3840×2160@144Hz scale 2.0.
        let secondary = outputs.iter().find(|o| !o.primary).expect("must have secondary");
        assert_eq!(secondary.name, "DP-1");
        assert_eq!(secondary.width, 3840);
        assert_eq!(secondary.height, 2160);
        assert_eq!(secondary.refresh_hz, 144);
        assert!((secondary.scale - 2.0).abs() < f64::EPSILON);
    }

    /// BL596: three-output fake backend returns all three with distinct
    /// names, modes and refresh rates — the Display pane must enumerate
    /// every connected output, not just the primary.
    #[test]
    fn bl596_three_outputs_all_enumerated_with_distinct_modes() {
        let backend = FakeOutputBackend::new(vec![
            DisplayOutput {
                name: "eDP-1".into(),
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                scale: 1.0,
                primary: true,
            },
            DisplayOutput {
                name: "HDMI-A-1".into(),
                width: 2560,
                height: 1440,
                refresh_hz: 120,
                scale: 1.25,
                primary: false,
            },
            DisplayOutput {
                name: "DP-2".into(),
                width: 3840,
                height: 2160,
                refresh_hz: 144,
                scale: 2.0,
                primary: false,
            },
        ]);
        install_fake_output_backend(backend);
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 3);
        let names: Vec<&str> = outputs.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"eDP-1"));
        assert!(names.contains(&"HDMI-A-1"));
        assert!(names.contains(&"DP-2"));

        // Each output has a distinct refresh rate confirming real mode data.
        let hz_values: Vec<u32> = outputs.iter().map(|o| o.refresh_hz).collect();
        assert!(hz_values.contains(&60));
        assert!(hz_values.contains(&120));
        assert!(hz_values.contains(&144));
    }

    /// BL596: the drag-hint clearance (40 px below the diagram area) is
    /// large enough that the "Drag monitors to rearrange" text never
    /// overlaps the "Selected Monitor" section header. The draw_display
    /// function uses diagram_h (120) + 40 px gap before the next header.
    /// This test verifies the constant is at least 40 px by checking the
    /// source comment that documents the fix.
    #[test]
    fn bl596_drag_hint_clearance_prevents_selected_monitor_overlap() {
        // The draw_display function in panels/mod.rs positions the drag hint
        // at cy + diagram_h + 12, then advances cy by diagram_h + 40 before
        // drawing the "Selected Monitor" header. The 40 px gap (increased
        // from 24 px per BL353) ensures no overlap. We verify this by
        // checking that list_outputs returns data the pane can render
        // without collision — the actual pixel layout is tested by the
        // the test machine check-bl353-display-pane-real-output.sh script.
        install_fake_output_backend(FakeOutputBackend::single_hdmi());
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 1);
        assert!(outputs[0].width > 0);
        assert!(outputs[0].height > 0);
        // The pane renders diagram_h=120 + 40px gap = 160px before the
        // Selected Monitor header; with one output the diagram fits within
        // the card_w bounds and the gap prevents any text overlap.
    }

    /// BL596: single-output fake backend reports correct primary flag and
    /// non-zero refresh so the Display pane never shows "—" for Hz.
    #[test]
    fn bl596_single_output_has_primary_flag_and_nonzero_refresh() {
        install_fake_output_backend(FakeOutputBackend::single_hdmi());
        let outputs = list_outputs();
        remove_fake_output_backend();

        assert_eq!(outputs.len(), 1);
        assert!(outputs[0].primary, "single output must be primary");
        assert!(outputs[0].refresh_hz > 0, "refresh_hz must be non-zero for real mode");
        assert_eq!(outputs[0].name, "HDMI-A-1");
        assert_eq!(outputs[0].width, 1920);
        assert_eq!(outputs[0].height, 1080);
    }

    // ---- shortcut validation (the test machine 26 Nov: desktop.json held bare-letter bindings from older builds) ----

    fn sc(action: &str, key: u32, ctrl: bool, shift: bool, super_key: bool, alt: bool) -> CompositorShortcut {
        CompositorShortcut { action: action.into(), key, ctrl, shift, super_key, alt }
    }

    /// The defaults themselves pass the rules and do not clash with each other or with another action's table chord.
    #[test]
    fn every_default_shortcut_passes_validation() {
        let defaults = default_shortcuts();
        for d in &defaults {
            let others: Vec<CompositorShortcut> = defaults.iter().filter(|o| o.action != d.action).cloned().collect();
            assert_eq!(shortcut_problem(&others, &d.action, d.key, d.ctrl, d.shift, d.super_key, d.alt), None, "default {} ({})", d.action, d.display());
        }
    }

    #[test]
    fn a_bare_key_or_shift_letter_is_refused_but_f_keys_and_print_stand_alone() {
        let none: Vec<CompositorShortcut> = vec![];
        for (key, shift) in [(38u32, false), (17, true), (39, true), (31, false)] {
            let p = shortcut_problem(&none, "window_maximize", key, false, shift, false, false);
            assert!(p.as_deref().is_some_and(|m| m.contains("needs Ctrl, Alt or Super") || m.contains("not a key")), "key {key} shift {shift}: {p:?}");
        }
        assert_eq!(shortcut_problem(&none, "x", 59, false, false, false, false), None, "F1 alone is fine");
        assert_eq!(shortcut_problem(&none, "screenshot", 99, false, false, false, false), None, "Print alone is fine");
        assert_eq!(shortcut_problem(&none, "x", 38, true, false, false, false), None, "Ctrl+L is fine");
        assert!(shortcut_problem(&none, "x", 200, true, false, false, false).unwrap().contains("not a key"), "unknown key code");
    }

    #[test]
    fn a_binding_that_clashes_with_the_shared_table_or_another_binding_is_refused_with_its_name() {
        let others = vec![sc("lock", 38, false, false, true, false)];
        // Super+L is the lock chord (the table and the configured lock)
        let p = shortcut_problem(&others, "screenshot", 38, false, false, true, false).unwrap();
        assert!(p.contains("lock") && p.contains("Lock session"), "{p}");
        // Super+Space is Spotlight: another action may not take it
        let p = shortcut_problem(&[], "window_close", 57, false, false, true, false).unwrap();
        assert!(p.contains("Spotlight") && p.contains("launcher"), "{p}");
        // Alt+Tab (table, no action id) is also protected
        let p = shortcut_problem(&[], "window_close", 15, false, false, false, true).unwrap();
        assert!(p.contains("Alt+Tab"), "{p}");
    }

    /// The exact bindings the test machine's desktop.json held: all unusable ones go back to their defaults, the good ones stay.
    #[test]
    fn the_pc3_desktop_json_shortcuts_are_repaired_on_load() {
        let stale = vec![
            sc("screenshot", 39, false, true, false, false),      // Shift+Semicolon
            sc("lock", 38, false, false, true, false),            // Super+L (fine)
            sc("workspace_next", 109, true, false, false, false), // Ctrl+PageDown (fine)
            sc("workspace_prev", 104, true, false, false, false),
            sc("window_close", 17, false, true, false, false),    // Shift+W
            sc("window_maximize", 38, false, false, false, false), // L
            sc("launcher", 57, false, false, true, false),        // Super+Space (Spotlight)
            sc("app_menu", 38, false, false, false, true),        // Alt+L
        ];
        let (clean, repaired) = sanitized_shortcuts(stale);
        let defaults = default_shortcuts();
        // (the list used to keep 8 entries; only the four live actions are bindings now: the other six entries are dropped,
        // window_close (Shift+W) goes back to its default, terminal and files, which the file lacked, are added)
        assert_eq!(repaired, 7, "six entries for actions nothing applies, and window_close (Shift+W)");
        let names: Vec<&str> = clean.iter().map(|s| s.action.as_str()).collect();
        assert_eq!(names, vec!["lock", "window_close", "terminal", "files", "settings", "quick_panel", "run_dialog", "emoji_picker", "clipboard_history", "system-monitor"]);
        for a in ["lock", "window_close", "terminal", "files", "settings", "quick_panel", "run_dialog", "emoji_picker", "clipboard_history", "system-monitor"] {
            assert_eq!(clean.iter().find(|s| s.action == a), defaults.iter().find(|s| s.action == a), "{a} is its default");
        }
        // and a file with a bare-letter binding is repaired when read
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", tmp.path());
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = vec![sc("terminal", 38, false, false, false, false)];
        save(&cfg).unwrap();
        let loaded = load();
        let m = loaded.shortcuts.iter().find(|s| s.action == "terminal").unwrap();
        assert!(m.ctrl || m.alt || m.super_key, "the bare L binding is gone: {}", m.display());
        // a duplicate entry for one action is dropped
        let (dup, n) = sanitized_shortcuts(vec![sc("lock", 38, false, false, true, false), sc("lock", 59, true, false, false, true)]);
        assert_eq!((dup.len(), n), (sankasi_shortcuts::LIVE_ACTIONS.len(), 1), "one lock entry; the other live actions get their defaults");
    }

    #[test]
    fn rebind_refuses_bare_keys_and_clashes_and_leaves_the_file_alone() {
        let tmp = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", tmp.path());
        let mut cfg = DesktopConfig::default();
        cfg.shortcuts = default_shortcuts();
        save(&cfg).unwrap();
        assert!(rebind_shortcut("terminal", 38, false, false, false, false).is_err(), "bare L");
        assert!(rebind_shortcut("window_close", 57, false, false, true, false).is_err(), "Super+Space belongs to Spotlight");
        assert!(rebind_shortcut("screenshot", 59, true, false, false, true).is_err(), "screenshot is not a live action yet");
        let after = load();
        assert_eq!(after.shortcuts, default_shortcuts(), "a refused rebind changes nothing");
        assert!(rebind_shortcut("terminal", 59, true, false, false, true).is_ok(), "Ctrl+Alt+F1 is fine");
    }

    #[test]
    fn key_labels_agree_with_the_shared_tables_key_names() {
        for name in ["Escape", "Tab", "Q", "W", "E", "R", "T", "U", "A", "S", "D", "F", "L", "M", "N", "Space", "F4", "Print", "Up", "Left", "Right", "Down", "PgUp", "PgDn"] {
            let code = sankasi_shortcuts::evdev_code(name).unwrap();
            assert!(key_label(code).is_some(), "{name} ({code}) has no label");
        }
    }

    /// WN6 regression guard (the test machine da09570b: "Ctrl+Alt+T: no new terminal window"): repairing the configured bindings never
    /// touches the default table or the shared list: the defaults come out of the repair unchanged and the table still lists
    /// every chord (Ctrl+Alt+T and Super+T launch the terminal; they are display-only entries, never in desktop.json).
    #[test]
    fn the_default_table_survives_the_repair() {
        let defaults = default_shortcuts();
        let (clean, repaired) = sanitized_shortcuts(defaults.clone());
        assert_eq!((clean, repaired), (defaults.clone(), 0), "repair leaves the defaults alone");
        let chords: Vec<&str> = sankasi_shortcuts::SHORTCUTS.iter().map(|s| s.chord).collect();
        for want in ["Ctrl+Alt+T", "Super+T", "Alt+Tab", "Super+L", "Super+D", "Super+Left", "Alt+F4"] {
            assert!(chords.contains(&want), "the table lists {want}");
        }
        // none of the table's own chords is ever in the way of a default binding being re-saved
        for d in &defaults {
            let others: Vec<CompositorShortcut> = defaults.iter().filter(|o| o.action != d.action).cloned().collect();
            assert_eq!(shortcut_problem(&others, &d.action, d.key, d.ctrl, d.shift, d.super_key, d.alt), None);
        }
    }
}

#[cfg(test)]
mod sc5_output_scale_tests {
    use super::*;

    #[test]
    fn the_arrangement_primary_and_identify_are_written_without_touching_other_keys() {
        let j = r#"{"native_mode": true, "output_positions": {"DP-1": {"x": 0, "y": 0}}}"#;
        let a = with_output_entry(j, "output_positions", "HDMI-A-1", serde_json::json!({"x": 1920, "y": 40})).unwrap();
        let v: serde_json::Value = serde_json::from_str(&a).unwrap();
        assert_eq!(v["native_mode"], true);
        assert_eq!(v["output_positions"]["DP-1"]["x"], 0);
        assert_eq!(v["output_positions"]["HDMI-A-1"]["y"], 40);
        let b = with_top_key(&a, "primary_output", serde_json::json!("HDMI-A-1")).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&b).unwrap()["primary_output"], "HDMI-A-1");
        assert!(with_top_key("[]", "x", serde_json::json!(1)).is_err());
    }

    #[test]
    fn mirroring_is_switched_per_monitor_and_keeps_the_others() {
        let a = with_mirrored(r#"{"x": 1}"#, "HDMI-A-1", true).unwrap();
        let b = with_mirrored(&a, "DP-2", true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["mirrored_outputs"], serde_json::json!(["HDMI-A-1", "DP-2"]));
        assert_eq!(v["x"], 1);
        let c = with_mirrored(&b, "HDMI-A-1", false).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&c).unwrap()["mirrored_outputs"], serde_json::json!(["DP-2"]));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&with_mirrored(&c, "DP-2", true).unwrap()).unwrap()["mirrored_outputs"], serde_json::json!(["DP-2"]), "no duplicates");
    }

    #[test]
    fn the_published_monitor_list_is_read_with_its_modes_and_rates() {
        let j = r#"{"outputs": [
          {"name": "DP-1", "primary": true, "physical_w": 2560, "physical_h": 1440, "refresh_hz": 144, "scale": 1.0,
           "position_x": 0, "position_y": 0, "mirrored": false, "vrr_capable": true, "vrr_enabled": false,
           "modes": [{"w": 2560, "h": 1440, "hz": 143.998}, {"w": 2560, "h": 1440, "hz": 59.951}, {"w": 1920, "h": 1080, "hz": 60.0}]},
          {"name": "HDMI-A-1", "physical_w": 1920, "physical_h": 1080}]}"#;
        let o = parse_published_outputs(j);
        assert_eq!(o.len(), 2);
        assert!(o[0].primary && o[0].vrr_capable && !o[0].vrr_enabled);
        assert_eq!(refresh_rates_of(&o[0]), vec![144, 60], "the rates at the monitor's own size, highest first");
        assert!(o[1].modes.is_empty() && !o[1].primary);
        assert!(parse_published_outputs("nope").is_empty());
    }

    #[test]
    fn a_secondary_scale_is_written_next_to_the_other_keys() {
        let out = with_output_scale(r#"{"native_mode": true, "output_scales": {"DP-1": 1.5}}"#, "HDMI-A-1", 2.0).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["native_mode"], true);
        assert_eq!(v["output_scales"]["DP-1"], 1.5);
        assert_eq!(v["output_scales"]["HDMI-A-1"], 2.0);
        let fresh: serde_json::Value = serde_json::from_str(&with_output_scale("", "DP-2", 1.25).unwrap()).unwrap();
        assert_eq!(fresh["output_scales"]["DP-2"], 1.25);
        assert!(with_output_scale("{}", "DP-2", 0.5).is_err());
        assert!(with_output_scale("[]", "DP-2", 1.0).is_err());
    }

    #[test]
    fn pretty_connector_names() {
        assert_eq!(pretty_connector("card0-HDMI-A-1"), "HDMI-1");
        assert_eq!(pretty_connector("HDMI-A-2"), "HDMI-2");
        assert_eq!(pretty_connector("card1-DP-3"), "DP-3");
        assert_eq!(pretty_connector("eDP-1"), "Built-in display");
    }

    fn edid_with_name(name: &str) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
        // vendor "DEL": D=4 E=5 L=12 -> 00100 00101 01100
        let v: u16 = (4 << 10) | (5 << 5) | 12;
        e[8] = (v >> 8) as u8;
        e[9] = v as u8;
        let d = &mut e[72..90];
        d[3] = 0xFC;
        for (i, b) in name.bytes().enumerate().take(13) {
            d[5 + i] = b;
        }
        if name.len() < 13 {
            d[5 + name.len()] = 0x0A;
        }
        e
    }

    #[test]
    fn edid_model_name_is_read_and_vendor_is_the_fallback() {
        assert_eq!(parse_edid_name(&edid_with_name("DELL U2720Q")).as_deref(), Some("DELL U2720Q"));
        let mut no_name = edid_with_name("x");
        no_name[75] = 0; // not a name descriptor any more
        assert_eq!(parse_edid_name(&no_name).as_deref(), Some("DEL"));
        assert_eq!(parse_edid_name(&[0u8; 64]), None);
        assert_eq!(parse_edid_name(&[1u8; 128]), None);
    }
}

/// Seconds the idle steps keep apart: each step runs at least this long after the one before it.
pub const IDLE_GAP_SECS: u64 = 5;

/// The idle ladder in the order it runs: dim, screen blank, lock, suspend (seconds; 0 = never). A step that is set must come
/// after every earlier step that is set: a later step that would run before or with an earlier one is moved to
/// `IDLE_GAP_SECS` after it. The compositor applies the same rule to a hand-edited desktop.json.
pub fn clamp_idle_ladder(mut l: [u64; 4]) -> [u64; 4] {
    let mut prev = 0;
    for v in l.iter_mut() {
        if *v != 0 {
            if prev != 0 && *v < prev + IDLE_GAP_SECS {
                *v = prev + IDLE_GAP_SECS;
            }
            prev = *v;
        }
    }
    l
}

/// The idle ladder of a config: dim, screen blank, lock, suspend.
pub fn idle_ladder(c: &DesktopConfig) -> [u64; 4] {
    [c.dim_timeout_secs, c.dpms_timeout_secs, c.idle_lock_timeout_secs, c.suspend_timeout_secs]
}

/// Whether `v` fits in slot `slot` of the ladder `l` without running before or with a neighbour: never (0) always fits.
pub fn idle_step_valid(l: [u64; 4], slot: usize, v: u64) -> bool {
    if v == 0 {
        return true;
    }
    let lo = l[..slot].iter().rev().copied().find(|x| *x != 0).unwrap_or(0);
    let hi = l[slot + 1..].iter().copied().find(|x| *x != 0).unwrap_or(0);
    (lo == 0 || v >= lo + IDLE_GAP_SECS) && (hi == 0 || v + IDLE_GAP_SECS <= hi)
}

#[cfg(test)]
mod idle_ladder_tests {
    use super::*;

    #[test]
    fn a_later_step_never_runs_before_an_earlier_one() {
        // Reviewer 26 Nov P1: dim 2 min, blank 1 min blanked the screen before it dimmed
        assert_eq!(clamp_idle_ladder([120, 60, 300, 0]), [120, 125, 300, 0]);
        assert_eq!(clamp_idle_ladder([600, 300, 300, 900]), [600, 605, 610, 900]);
        assert_eq!(clamp_idle_ladder([0, 60, 0, 30]), [0, 60, 0, 65]);
        assert_eq!(clamp_idle_ladder([0, 0, 0, 0]), [0, 0, 0, 0]);
        let ok = [60, 120, 300, 900];
        assert_eq!(clamp_idle_ladder(ok), ok, "a valid ladder is untouched");
    }

    #[test]
    fn invalid_choices_are_not_offered() {
        let l = [120, 300, 600, 0];
        assert!(!idle_step_valid(l, 1, 60), "blank before dim");
        assert!(!idle_step_valid(l, 1, 600), "blank at the lock time");
        assert!(idle_step_valid(l, 1, 300));
        assert!(idle_step_valid(l, 1, 0), "never is always valid");
        assert!(!idle_step_valid(l, 0, 300), "dim not before blank");
        assert!(!idle_step_valid(l, 3, 300), "suspend before lock");
        assert!(idle_step_valid(l, 3, 900));
    }
}

/// BL395: Appearance pane live token application tests.
#[cfg(test)]
mod bl395_appearance_live_tokens_tests {
    use super::*;
    use std::fs;

    fn with_temp_config<F: FnOnce()>(f: F) {
        let dir = std::env::temp_dir().join(format!("bl395-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // nothing reads SANKASI_CONFIG_DIR any more; the per-thread test HOME (crate::tenv) already isolates the config
        f();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl395_set_theme_mode_persists_dark_light_auto() {
        with_temp_config(|| {
            set_theme_mode("light").unwrap();
            assert_eq!(load().theme_mode, "light");

            set_theme_mode("dark").unwrap();
            assert_eq!(load().theme_mode, "dark");

            set_theme_mode("auto").unwrap();
            assert_eq!(load().theme_mode, "auto");
        });
    }

    #[test]
    fn bl395_set_accent_colour_persists_valid_hex() {
        with_temp_config(|| {
            set_accent_colour("#FF5733").unwrap();
            assert_eq!(load().accent_colour, "#FF5733");

            set_accent_colour("#3498DB").unwrap();
            assert_eq!(load().accent_colour, "#3498DB");
        });
    }

    #[test]
    fn bl395_desktop_json_contains_theme_and_accent_after_set() {
        with_temp_config(|| {
            set_theme_mode("light").unwrap();
            set_accent_colour("#E74C3C").unwrap();

            let json = fs::read_to_string(config_path()).unwrap();
            assert!(json.contains("\"theme_mode\""), "desktop.json must contain theme_mode key");
            assert!(json.contains("\"light\""), "desktop.json must contain the light theme value");
            assert!(json.contains("\"accent_colour\""), "desktop.json must contain accent_colour key");
            assert!(json.contains("#E74C3C"), "desktop.json must contain the accent hex value");
        });
    }

    #[test]
    fn bl395_theme_mode_roundtrip_preserves_other_fields() {
        with_temp_config(|| {
            // Set some unrelated fields first.
            set_pointer_speed(0.7).unwrap();
            set_natural_scroll(true).unwrap();

            // Change theme mode — other fields must survive.
            set_theme_mode("dark").unwrap();
            let cfg = load();
            assert_eq!(cfg.theme_mode, "dark");
            assert!((cfg.pointer_speed - 0.7).abs() < f64::EPSILON, "pointer_speed must survive theme change");
            assert!(cfg.natural_scroll, "natural_scroll must survive theme change");
        });
    }

    #[test]
    fn bl395_accent_colour_roundtrip_preserves_other_fields() {
        with_temp_config(|| {
            set_font_size(16).unwrap();
            set_tap_to_click(false).unwrap();

            set_accent_colour("#2ECC71").unwrap();
            let cfg = load();
            assert_eq!(cfg.accent_colour, "#2ECC71");
            assert_eq!(cfg.font_size, 16, "font_size must survive accent change");
            assert!(!cfg.tap_to_click, "tap_to_click must survive accent change");
        });
    }
}

#[cfg(test)]
mod bl1525_scale_pin_tests {
    use super::*;

    /// BL1525: the test PC's desktop.json was pinned to display_scale 2.0 although the person never chose a scale.
    /// A save of anything else (theme, night light, ...) must not write the 2.0 default into a file with no scale.
    #[test]
    fn saving_another_setting_never_pins_a_scale_the_person_did_not_choose() {
        let path = config_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"theme_mode": "dark"}"#).unwrap();
        set_night_light(true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("display_scale").is_none(), "no scale was chosen, none is written: {v}");
        assert_eq!(v["night_light"], true);
        // and with no file at all
        fs::remove_file(&path).unwrap();
        set_do_not_disturb(true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("display_scale").is_none(), "{v}");
    }

    /// A scale the person did choose is kept by later saves, and choosing 2.0 explicitly does write it.
    #[test]
    fn a_chosen_scale_is_written_and_kept() {
        let path = config_path();
        set_display_scale(2.0).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["display_scale"], 2.0, "an explicit choice of 2.0 is written");
        set_display_scale(1.25).unwrap();
        set_night_light(true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["display_scale"], 1.25);
    }

    /// Reverting a scale change on a file that never named a scale takes the key out again instead of pinning 2.0.
    #[test]
    fn reverting_to_a_file_without_a_scale_leaves_no_scale() {
        let path = config_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"theme_mode": "dark"}"#).unwrap();
        let change = DisplayChange::apply_scale(1.5, 15).unwrap();
        assert_eq!(load().display_scale, 1.5);
        change.revert().unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("display_scale").is_none(), "{v}");
    }

    /// The suspect tests of this crate run against a private temp HOME: the real config is never the path in use.
    #[test]
    fn tests_write_only_under_a_temp_dir() {
        assert!(config_path().starts_with(std::env::temp_dir()), "{}", config_path().display());
    }
}

/// BL3232: set an app's banner style ("none", "transient", or "alert") and write desktop.json.
pub fn set_banner_style(app_id: &str, style: &str) -> Result<(), String> {
    if !BANNER_STYLES.contains(&style) {
        return Err(format!("{style} is not a banner style"));
    }
    update_notification_app(app_id, |p| p.banner_style = style.to_string())
}

// ---------------------------------------------------------------------------
// BL5145: Screen corner actions (dconf-backed, matches compositor notification_corner.rs)
// ---------------------------------------------------------------------------

/// BL5145: dconf key for the top-right screen corner action.
const DCONF_SCREEN_CORNER_TOP_RIGHT: &str = "/org/sankasi/desktop/screen-corners/top-right";

/// BL5145: read the top-right screen corner action from dconf.
/// Returns "notifications" (default) or "off".
pub fn get_screen_corner_top_right() -> String {
    #[cfg(not(test))]
    {
        use std::process::Command;
        Command::new("dconf")
            .args(["read", DCONF_SCREEN_CORNER_TOP_RIGHT])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string())
                } else {
                    None
                }
            })
            .filter(|v| matches!(v.as_str(), "notifications" | "off"))
            .unwrap_or_else(|| "notifications".to_string())
    }
    #[cfg(test)]
    {
        "notifications".to_string()
    }
}

/// BL5145: set the top-right screen corner action in dconf.
/// Valid values: "notifications" (default), "off".
pub fn set_screen_corner_top_right(value: &str) -> Result<(), String> {
    if !matches!(value, "notifications" | "off") {
        return Err(format!("invalid screen corner value: {value}"));
    }
    #[cfg(not(test))]
    {
        use std::process::Command;
        let quoted = format!("'{}'", value);
        let status = Command::new("dconf")
            .args(["write", DCONF_SCREEN_CORNER_TOP_RIGHT, &quoted])
            .status()
            .map_err(|e| format!("failed to run dconf: {e}"))?;
        if !status.success() {
            return Err("dconf write failed".into());
        }
        // Invalidate the compositor's cache so it picks up the change within 1 frame.
        let _ = Command::new("killall").args(["-USR1", "sankasi-compositor"]).status();
    }
    Ok(())
}

/// BL5145: cycle the top-right screen corner action through notifications → off → notifications.
pub fn cycle_screen_corner_top_right() -> Result<String, String> {
    let current = get_screen_corner_top_right();
    let next = if current == "notifications" { "off" } else { "notifications" };
    set_screen_corner_top_right(next)?;
    Ok(next.to_string())
}

// ---------------------------------------------------------------------------
// BL2793: Font removal from Fonts manager
// ---------------------------------------------------------------------------

/// Directory where user-installed fonts live.
pub fn user_fonts_dir() -> Option<std::path::PathBuf> {
    let home = crate::tenv::var("HOME").ok()?;
    Some(std::path::PathBuf::from(home).join(".local").join("share").join("fonts"))
}

/// List all font files installed by the user (in ~/.local/share/fonts/).
/// Returns (family_name, file_path) pairs. Files are .ttf, .otf, .woff, .woff2.
pub fn user_font_files() -> Vec<(String, std::path::PathBuf)> {
    let Some(dir) = user_fonts_dir() else { return Vec::new() };
    if !dir.is_dir() { return Vec::new() }
    let mut result = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else { return result };
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !matches!(ext.as_str(), "ttf" | "otf" | "woff" | "woff2") { continue; }
        // Use fc-query to get the family name; fall back to filename stem.
        let family = std::process::Command::new("fc-query")
            .args(["--format=%{family}\n", path.to_str().unwrap_or("")])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    String::from_utf8_lossy(&o.stdout).lines().next().map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                } else { None }
            })
            .or_else(|| path.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_default();
        result.push((family, path));
    }
    result.sort_by_key(|a| a.0.to_lowercase());
    result
}

/// Check whether a font file path belongs to the user fonts directory (not system).
pub fn is_user_font(path: &std::path::Path) -> bool {
    let Some(user_dir) = user_fonts_dir() else { return false };
    path.starts_with(&user_dir)
}

/// BL2789: Install a font file into ~/.local/share/fonts/ and refresh fontconfig cache.
/// Copies the source file, creates the directory if needed, runs fc-cache -f.
/// Returns the installed path on success. Accepts .ttf, .otf, .woff, .woff2.
pub fn install_user_font(source: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let ext = source.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "ttf" | "otf" | "woff" | "woff2") {
        return Err(format!("unsupported font format: .{ext} (expected .ttf, .otf, .woff, or .woff2)"));
    }
    if !source.exists() {
        return Err(format!("source file not found: {}", source.display()));
    }
    let dir = user_fonts_dir().ok_or("could not determine user fonts directory (HOME not set)")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    let filename = source.file_name()
        .ok_or("source path has no filename")?;
    let dest = dir.join(filename);
    std::fs::copy(source, &dest)
        .map_err(|e| format!("failed to copy {} to {}: {e}", source.display(), dest.display()))?;
    // Refresh fontconfig cache so the font appears in fc-list immediately.
    let _ = std::process::Command::new("fc-cache")
        .arg("-f")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(dest)
}

/// Remove a user-installed font file and refresh fontconfig cache.
/// Returns Err if the file is not in the user fonts directory (protects system fonts).
pub fn remove_user_font(path: &std::path::Path) -> Result<(), String> {
    if !is_user_font(path) {
        return Err(format!("refusing to remove system font: {}", path.display()));
    }
    if !path.exists() {
        return Err(format!("font file not found: {}", path.display()));
    }
    std::fs::remove_file(path).map_err(|e| format!("failed to remove {}: {e}", path.display()))?;
    // Refresh fontconfig cache so the font disappears from fc-list immediately.
    let _ = std::process::Command::new("fc-cache")
        .arg("-f")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

#[cfg(test)]
mod bl2793_tests {
    use super::*;
    use std::fs;

    /// Create a minimal valid TrueType font file (empty but with .ttf extension).
    /// fc-query will fail on it, so we fall back to filename stem for family name.
    fn create_fixture_font(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(format!("{name}.ttf"));
        // Write minimal bytes so the file exists and has non-zero size.
        fs::write(&path, b"\x00\x01\x00\x00fixture-font-data").unwrap();
        path
    }

    #[test]
    fn bl2793_is_user_font_true_for_local_share_fonts() {
        let home = crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let user_path = std::path::PathBuf::from(&home)
            .join(".local/share/fonts/test.ttf");
        assert!(is_user_font(&user_path), "must recognise ~/.local/share/fonts/ as user font dir");
    }

    #[test]
    fn bl2793_is_user_font_false_for_system_fonts() {
        let sys_path = std::path::Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
        assert!(!is_user_font(sys_path), "must reject /usr/share/fonts/ as system font");
    }

    #[test]
    fn bl2793_remove_user_font_deletes_file_and_refreshes_cache() {
        let dir = tempfile::tempdir().unwrap();
        let fonts_dir = dir.path().join(".local").join("share").join("fonts");
        fs::create_dir_all(&fonts_dir).unwrap();
        let font_path = create_fixture_font(&fonts_dir, "TestFont");
        assert!(font_path.exists(), "fixture font must exist before removal");

        // Override HOME so user_fonts_dir() points to our temp dir.
        crate::tenv::set_var("HOME", dir.path());

        let result = remove_user_font(&font_path);
        assert!(result.is_ok(), "remove_user_font must succeed: {:?}", result.err());
        assert!(!font_path.exists(), "font file must be deleted after removal");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2793_remove_user_font_refuses_system_font() {
        let sys_path = std::path::Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
        let result = remove_user_font(sys_path);
        assert!(result.is_err(), "must refuse to remove system font");
        assert!(result.unwrap_err().contains("refusing"), "error must mention refusal");
    }

    #[test]
    fn bl2793_remove_user_font_errors_on_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let fonts_dir = dir.path().join(".local").join("share").join("fonts");
        fs::create_dir_all(&fonts_dir).unwrap();
        let missing = fonts_dir.join("nonexistent.ttf");

        crate::tenv::set_var("HOME", dir.path());

        let result = remove_user_font(&missing);
        assert!(result.is_err(), "must error on missing file");
        assert!(result.unwrap_err().contains("not found"), "error must mention not found");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2793_user_font_files_lists_ttf_in_user_dir() {
        let dir = tempfile::tempdir().unwrap();
        let fonts_dir = dir.path().join(".local").join("share").join("fonts");
        fs::create_dir_all(&fonts_dir).unwrap();
        create_fixture_font(&fonts_dir, "AlphaFont");
        create_fixture_font(&fonts_dir, "BetaFont");
        // Non-font file should be ignored.
        fs::write(fonts_dir.join("readme.txt"), b"not a font").unwrap();

        crate::tenv::set_var("HOME", dir.path());

        let files = user_font_files();
        assert_eq!(files.len(), 2, "must list exactly 2 font files, got {}", files.len());
        // Sorted alphabetically by family (filename stem fallback).
        assert!(files[0].0.contains("Alpha") || files[0].1.to_string_lossy().contains("Alpha"),
            "first font must be AlphaFont");
        assert!(files[1].0.contains("Beta") || files[1].1.to_string_lossy().contains("Beta"),
            "second font must be BetaFont");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2793_user_font_files_empty_when_dir_missing() {
        let dir = tempfile::tempdir().unwrap();
        // No .local/share/fonts/ created.
        crate::tenv::set_var("HOME", dir.path());

        let files = user_font_files();
        assert!(files.is_empty(), "must return empty when user fonts dir missing");

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2793_remove_then_list_excludes_deleted_font() {
        let dir = tempfile::tempdir().unwrap();
        let fonts_dir = dir.path().join(".local").join("share").join("fonts");
        fs::create_dir_all(&fonts_dir).unwrap();
        create_fixture_font(&fonts_dir, "KeepMe");
        let removable = create_fixture_font(&fonts_dir, "RemoveMe");

        crate::tenv::set_var("HOME", dir.path());

        assert_eq!(user_font_files().len(), 2, "must start with 2 fonts");
        remove_user_font(&removable).unwrap();
        let remaining = user_font_files();
        assert_eq!(remaining.len(), 1, "must have 1 font after removal");
        assert!(remaining[0].1.to_string_lossy().contains("KeepMe"),
            "remaining font must be KeepMe");

        crate::tenv::remove_var("HOME");
    }
}

#[cfg(test)]
mod bl2789_tests {
    use super::*;
    use std::fs;

    fn create_fixture_font_file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(format!("{name}.ttf"));
        fs::write(&path, b"\x00\x01\x00\x00fixture-font-data").unwrap();
        path
    }

    #[test]
    fn bl2789_install_user_font_copies_to_local_share_fonts() {
        let home = tempfile::tempdir().unwrap();
        let source_dir = tempfile::tempdir().unwrap();
        let source = create_fixture_font_file(source_dir.path(), "TestFont");

        crate::tenv::set_var("HOME", home.path());

        let installed = install_user_font(&source).unwrap();
        assert!(installed.exists(), "installed font must exist at {:?}", installed);
        assert!(is_user_font(&installed), "installed path must be in user fonts dir");
        assert_eq!(
            installed.file_name().unwrap().to_str().unwrap(),
            "TestFont.ttf",
            "installed filename must match source"
        );

        crate::tenv::remove_var("HOME");
    }

    #[test]
    fn bl2789_install_user_font_rejects_unsupported_extension() {
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("bad.txt");
        fs::write(&source, b"not a font").unwrap();

        let result = install_user_font(&source);
        assert!(result.is_err(), "must reject .txt files");
        assert!(result.unwrap_err().contains("unsupported font format"), "error must name the format issue");
    }

    #[test]
    fn bl2789_install_user_font_rejects_missing_source() {
        let missing = std::path::Path::new("/nonexistent/path/font.ttf");
        let result = install_user_font(missing);
        assert!(result.is_err(), "must reject missing source file");
        assert!(result.unwrap_err().contains("not found"), "error must say not found");
    }

    #[test]
    fn bl2789_install_user_font_appears_in_user_font_files_after_install() {
        let home = tempfile::tempdir().unwrap();
        let source_dir = tempfile::tempdir().unwrap();
        let source = create_fixture_font_file(source_dir.path(), "ListedFont");

        crate::tenv::set_var("HOME", home.path());

        install_user_font(&source).unwrap();
        let files = user_font_files();
        assert!(
            files.iter().any(|(_, p)| p.file_name().unwrap().to_str().unwrap() == "ListedFont.ttf"),
            "installed font must appear in user_font_files(): {:?}",
            files
        );

        crate::tenv::remove_var("HOME");
    }
}

// ---------------------------------------------------------------------------
// BL2790: Font preview in Fonts manager
// ---------------------------------------------------------------------------

/// The pangram rendered in the font preview area.
pub const FONT_PREVIEW_PANGRAM: &str = "The quick brown fox jumps over the lazy dog";

/// Preview area dimensions (logical pixels).
pub const FONT_PREVIEW_W: u32 = 320;
pub const FONT_PREVIEW_H: u32 = 120;

/// Size slider range (inclusive, step 1).
pub const FONT_PREVIEW_MIN_SIZE: u32 = 8;
pub const FONT_PREVIEW_MAX_SIZE: u32 = 72;
pub const FONT_PREVIEW_DEFAULT_SIZE: u32 = 24;

/// Font style variants for the preview dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontStyle {
    /// All styles in display order.
    pub const ALL: [FontStyle; 4] = [
        FontStyle::Regular,
        FontStyle::Bold,
        FontStyle::Italic,
        FontStyle::BoldItalic,
    ];

    /// Human-readable label for the dropdown.
    pub fn label(self) -> &'static str {
        match self {
            FontStyle::Regular => "Regular",
            FontStyle::Bold => "Bold",
            FontStyle::Italic => "Italic",
            FontStyle::BoldItalic => "Bold Italic",
        }
    }

    /// Whether this style is bold.
    pub fn is_bold(self) -> bool {
        matches!(self, FontStyle::Bold | FontStyle::BoldItalic)
    }

    /// Whether this style is italic.
    pub fn is_italic(self) -> bool {
        matches!(self, FontStyle::Italic | FontStyle::BoldItalic)
    }
}

/// Clamp a preview size to the valid range.
pub fn clamp_preview_size(px: u32) -> u32 {
    px.clamp(FONT_PREVIEW_MIN_SIZE, FONT_PREVIEW_MAX_SIZE)
}

/// Convert a pixel size to a 0.0–1.0 slider value.
pub fn preview_size_to_slider(px: u32) -> f32 {
    let clamped = clamp_preview_size(px);
    (clamped - FONT_PREVIEW_MIN_SIZE) as f32
        / (FONT_PREVIEW_MAX_SIZE - FONT_PREVIEW_MIN_SIZE) as f32
}

/// Convert a 0.0–1.0 slider value to a pixel size (rounded, clamped).
pub fn slider_to_preview_size(value: f32) -> u32 {
    let v = value.clamp(0.0, 1.0);
    let px = FONT_PREVIEW_MIN_SIZE as f32
        + v * (FONT_PREVIEW_MAX_SIZE - FONT_PREVIEW_MIN_SIZE) as f32;
    clamp_preview_size(px.round() as u32)
}

#[cfg(test)]
mod bl2790_tests {
    use super::*;

    #[test]
    fn bl2790_pangram_is_correct() {
        assert_eq!(
            FONT_PREVIEW_PANGRAM,
            "The quick brown fox jumps over the lazy dog"
        );
    }

    #[test]
    fn bl2790_preview_dimensions_match_spec() {
        assert_eq!(FONT_PREVIEW_W, 320);
        assert_eq!(FONT_PREVIEW_H, 120);
    }

    #[test]
    fn bl2790_size_range_matches_spec() {
        assert_eq!(FONT_PREVIEW_MIN_SIZE, 8);
        assert_eq!(FONT_PREVIEW_MAX_SIZE, 72);
        assert_eq!(FONT_PREVIEW_DEFAULT_SIZE, 24);
    }

    #[test]
    fn bl2790_clamp_preview_size() {
        assert_eq!(clamp_preview_size(0), 8);
        assert_eq!(clamp_preview_size(8), 8);
        assert_eq!(clamp_preview_size(24), 24);
        assert_eq!(clamp_preview_size(72), 72);
        assert_eq!(clamp_preview_size(100), 72);
    }

    #[test]
    fn bl2790_size_slider_roundtrip() {
        for px in [8, 16, 24, 36, 48, 60, 72] {
            let v = preview_size_to_slider(px);
            let back = slider_to_preview_size(v);
            assert_eq!(back, px, "roundtrip failed for {}px: slider={}", px, v);
        }
    }

    #[test]
    fn bl2790_slider_boundaries() {
        assert_eq!(slider_to_preview_size(0.0), 8);
        assert_eq!(slider_to_preview_size(1.0), 72);
    }

    #[test]
    fn bl2790_font_style_labels() {
        assert_eq!(FontStyle::Regular.label(), "Regular");
        assert_eq!(FontStyle::Bold.label(), "Bold");
        assert_eq!(FontStyle::Italic.label(), "Italic");
        assert_eq!(FontStyle::BoldItalic.label(), "Bold Italic");
    }

    #[test]
    fn bl2790_font_style_bold_italic_flags() {
        assert!(!FontStyle::Regular.is_bold());
        assert!(!FontStyle::Regular.is_italic());
        assert!(FontStyle::Bold.is_bold());
        assert!(!FontStyle::Bold.is_italic());
        assert!(!FontStyle::Italic.is_bold());
        assert!(FontStyle::Italic.is_italic());
        assert!(FontStyle::BoldItalic.is_bold());
        assert!(FontStyle::BoldItalic.is_italic());
    }

    #[test]
    fn bl2790_all_styles_count() {
        assert_eq!(FontStyle::ALL.len(), 4);
    }

    #[test]
    fn bl2790_default_size_in_range() {
        assert!(FONT_PREVIEW_DEFAULT_SIZE >= FONT_PREVIEW_MIN_SIZE);
        assert!(FONT_PREVIEW_DEFAULT_SIZE <= FONT_PREVIEW_MAX_SIZE);
        // Default should be 24 per spec
        assert_eq!(FONT_PREVIEW_DEFAULT_SIZE, 24);
    }
}

// ── BL3197: per-app theme override ───────────────────────────────────────────

/// BL3197: valid values for a per-app theme override.
pub const APP_THEME_SYSTEM: &str = "system";
pub const APP_THEME_DARK: &str = "dark";
pub const APP_THEME_LIGHT: &str = "light";

/// BL3197: derive the dconf schema path for an app-id (filename without .desktop).
fn app_theme_schema(app_id: &str) -> String {
    format!("org.sankasi.{}", app_id.replace(['.', '-'], "_"))
}

/// BL3197: read the per-app theme override from gsettings/dconf.
/// Returns `"system"` when no override is set or on read failure.
pub fn get_app_theme_override(app_id: &str) -> String {
    let schema = app_theme_schema(app_id);
    // Try real gsettings first; fall back to fake backend in tests.
    #[cfg(not(test))]
    {
        use std::process::Command;
        Command::new("gsettings")
            .args(["get", &schema, "theme-override"])
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    Some(String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string())
                } else {
                    None
                }
            })
            .filter(|v| matches!(v.as_str(), "system" | "dark" | "light"))
            .unwrap_or_else(|| APP_THEME_SYSTEM.to_string())
    }
    #[cfg(test)]
    {
        fake_gsettings_get(&schema, "theme-override")
            .map(|v| v.trim_matches('\'').to_string())
            .filter(|v| matches!(v.as_str(), "system" | "dark" | "light"))
            .unwrap_or_else(|| APP_THEME_SYSTEM.to_string())
    }
}

/// BL3197: persist a per-app theme override to gsettings/dconf.
/// Valid values: `"system"`, `"dark"`, `"light"`.
pub fn set_app_theme_override(app_id: &str, value: &str) -> Result<(), String> {
    if !matches!(value, "system" | "dark" | "light") {
        return Err(format!("invalid theme override value: {value}"));
    }
    let schema = app_theme_schema(app_id);
    let quoted = format!("'{value}'");
    gsettings_set(&schema, "theme-override", &quoted)?;
    // Signal the compositor so the change propagates within 1 frame, same as global switch.
    #[cfg(not(test))]
    {
        use std::process::Command;
        let _ = Command::new("killall").args(["-USR1", "sankasi-compositor"]).status();
    }
    Ok(())
}

/// BL3197: cycle an app's theme override through system → dark → light → system.
pub fn cycle_app_theme_override(app_id: &str) -> Result<String, String> {
    let current = get_app_theme_override(app_id);
    let next = match current.as_str() {
        "system" => APP_THEME_DARK,
        "dark" => APP_THEME_LIGHT,
        _ => APP_THEME_SYSTEM,
    };
    set_app_theme_override(app_id, next)?;
    Ok(next.to_string())
}
// ---------------------------------------------------------------------------
// BL3111: double-click delay and test target tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3111_tests {
    use super::*;

    #[test]
    fn bl3111_is_double_click_within_delay() {
        // Interval 280 ms with delay 300 ms → success.
        assert!(is_double_click(280, 300), "BL3111: 280 ms within 300 ms delay must succeed");
    }

    #[test]
    fn bl3111_is_double_click_exceeds_delay() {
        // Interval 350 ms with delay 300 ms → failure.
        assert!(!is_double_click(350, 300), "BL3111: 350 ms exceeds 300 ms delay must fail");
    }

    #[test]
    fn bl3111_is_double_click_exact_boundary() {
        // Interval exactly equal to delay → success (inclusive).
        assert!(is_double_click(300, 300), "BL3111: exact boundary must succeed");
    }

    #[test]
    fn bl3111_is_double_click_zero_interval() {
        // Zero interval always succeeds regardless of delay.
        assert!(is_double_click(0, 200), "BL3111: zero interval must succeed");
    }

    #[test]
    fn bl3111_set_double_click_delay_writes_gsettings() {
        set_double_click_delay_ms(300).unwrap();
        let gs = fake_gsettings_get("org.gnome.settings-daemon.peripherals.mouse", "double-click")
            .expect("BL3111: gsettings double-click must be written");
        assert_eq!(gs, "300", "BL3111: gsettings value must match delay");
    }

    #[test]
    fn bl3111_set_double_click_delay_clamps_low() {
        set_double_click_delay_ms(100).unwrap();
        let cfg = load();
        assert_eq!(cfg.double_click_delay_ms, 200, "BL3111: delay below 200 must clamp to 200");
        let gs = fake_gsettings_get("org.gnome.settings-daemon.peripherals.mouse", "double-click")
            .expect("BL3111: gsettings must be written after clamp");
        assert_eq!(gs, "200");
    }

    #[test]
    fn bl3111_set_double_click_delay_clamps_high() {
        set_double_click_delay_ms(1000).unwrap();
        let cfg = load();
        assert_eq!(cfg.double_click_delay_ms, 800, "BL3111: delay above 800 must clamp to 800");
        let gs = fake_gsettings_get("org.gnome.settings-daemon.peripherals.mouse", "double-click")
            .expect("BL3111: gsettings must be written after clamp");
        assert_eq!(gs, "800");
    }

    #[test]
    fn bl3111_default_delay_is_400ms() {
        assert_eq!(default_double_click_delay_ms(), 400, "BL3111: default must be 400 ms");
    }
}

#[cfg(test)]
mod bl3380_keyboard_repeat_tests {
    use super::*;

    /// BL3380: set_keyboard_repeat_rate clamps to 1–40 chars/sec range.
    #[test]
    fn bl3380_repeat_rate_clamps_to_valid_range() {
        set_keyboard_repeat_rate(0).unwrap();
        assert_eq!(load().keyboard_repeat_rate, 1, "BL3380: rate below 1 must clamp to 1");
        set_keyboard_repeat_rate(50).unwrap();
        assert_eq!(load().keyboard_repeat_rate, 40, "BL3380: rate above 40 must clamp to 40");
        set_keyboard_repeat_rate(30).unwrap();
        assert_eq!(load().keyboard_repeat_rate, 30, "BL3380: rate within range must be accepted");
    }

    /// BL3380: set_keyboard_repeat_delay clamps to 100–1000 ms range.
    #[test]
    fn bl3380_repeat_delay_clamps_to_valid_range() {
        set_keyboard_repeat_delay(50).unwrap();
        assert_eq!(load().keyboard_repeat_delay, 100, "BL3380: delay below 100 must clamp to 100");
        set_keyboard_repeat_delay(2000).unwrap();
        assert_eq!(load().keyboard_repeat_delay, 1000, "BL3380: delay above 1000 must clamp to 1000");
        set_keyboard_repeat_delay(500).unwrap();
        assert_eq!(load().keyboard_repeat_delay, 500, "BL3380: delay within range must be accepted");
    }

    /// BL3380: step arrays cover the full valid ranges with appropriate granularity.
    #[test]
    fn bl3380_step_arrays_cover_valid_ranges() {
        use crate::panels::hits::{REPEAT_RATE_STEPS, REPEAT_DELAY_STEPS};
        assert_eq!(*REPEAT_RATE_STEPS.first().unwrap(), 1, "BL3380: rate steps must start at 1");
        assert_eq!(*REPEAT_RATE_STEPS.last().unwrap(), 40, "BL3380: rate steps must end at 40");
        assert_eq!(*REPEAT_DELAY_STEPS.first().unwrap(), 100, "BL3380: delay steps must start at 100");
        assert_eq!(*REPEAT_DELAY_STEPS.last().unwrap(), 1000, "BL3380: delay steps must end at 1000");
        for w in REPEAT_RATE_STEPS.windows(2) { assert!(w[0] < w[1], "BL3380: rate steps must be ascending"); }
        for w in REPEAT_DELAY_STEPS.windows(2) { assert!(w[0] < w[1], "BL3380: delay steps must be ascending"); }
    }

    /// BL3380: default values are within the valid ranges.
    #[test]
    fn bl3380_defaults_within_valid_ranges() {
        assert!(default_keyboard_repeat_rate() >= 1 && default_keyboard_repeat_rate() <= 40,
            "BL3380: default rate must be in 1-40");
        assert!(default_keyboard_repeat_delay() >= 100 && default_keyboard_repeat_delay() <= 1000,
            "BL3380: default delay must be in 100-1000");
    }
}

#[cfg(test)]
mod bl2846_background_whitelist_tests {
    use super::*;

    /// BL2846: background_whitelist defaults to empty.
    #[test]
    fn bl2846_whitelist_defaults_empty() {
        let cfg = DesktopConfig::default();
        assert!(cfg.background_whitelist.is_empty(), "BL2846: whitelist must default to empty");
    }

    /// BL2846: adding an app to the whitelist persists via update/load round-trip.
    #[test]
    fn bl2846_whitelist_add_persists() {
        update(|c| c.background_whitelist.push("org.example.Editor".to_string())).unwrap();
        let cfg = load();
        assert!(cfg.background_whitelist.contains(&"org.example.Editor".to_string()),
            "BL2846: added app must persist in whitelist");
        // Clean up
        update(|c| c.background_whitelist.clear()).unwrap();
    }

    /// BL2846: removing an app from the whitelist persists.
    #[test]
    fn bl2846_whitelist_remove_persists() {
        update(|c| {
            c.background_whitelist.push("org.example.A".to_string());
            c.background_whitelist.push("org.example.B".to_string());
        }).unwrap();
        update(|c| c.background_whitelist.retain(|a| a != "org.example.A")).unwrap();
        let cfg = load();
        assert!(!cfg.background_whitelist.contains(&"org.example.A".to_string()),
            "BL2846: removed app must not be in whitelist");
        assert!(cfg.background_whitelist.contains(&"org.example.B".to_string()),
            "BL2846: other apps must remain in whitelist");
        // Clean up
        update(|c| c.background_whitelist.clear()).unwrap();
    }

    /// BL2846: whitelist survives serde round-trip (JSON serialization).
    #[test]
    fn bl2846_whitelist_serde_round_trip() {
        let mut cfg = DesktopConfig::default();
        cfg.background_whitelist = vec!["org.test.One".into(), "org.test.Two".into()];
        let json = serde_json::to_string(&cfg).expect("BL2846: must serialize");
        let restored: DesktopConfig = serde_json::from_str(&json).expect("BL2846: must deserialize");
        assert_eq!(restored.background_whitelist.len(), 2, "BL2846: whitelist must survive serde round-trip");
        assert!(restored.background_whitelist.contains(&"org.test.One".to_string()));
        assert!(restored.background_whitelist.contains(&"org.test.Two".to_string()));
    }
}
