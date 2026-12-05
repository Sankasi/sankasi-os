//! BL462: Accessibility pane — sticky keys, slow keys, bounce keys (compositor
//! input filters) and an on-screen keyboard toggle.
//!
//! Settings are persisted to `~/.config/sankasi/accessibility.json` and read by
//! the compositor input seat at startup and on change (checked every 250 ms).
//! The seat filters physical keys before lock/consent routing and wakes at the
//! Slow Keys deadline. This module owns the Settings data model and persistence.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Accessibility feature state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccessibilityState {
    /// Sticky keys: modifier keys stay pressed until another key is hit.
    pub sticky_keys: bool,
    /// Slow keys: key must be held for `slow_keys_delay_ms` before accepting.
    pub slow_keys: bool,
    /// Delay in milliseconds for slow keys acceptance.
    pub slow_keys_delay_ms: u32,
    /// Bounce keys: ignore rapid repeated presses of the same key within
    /// `bounce_keys_interval_ms`.
    pub bounce_keys: bool,
    /// Minimum interval in ms between accepted repeats of the same key.
    pub bounce_keys_interval_ms: u32,
    /// On-screen keyboard toggle.
    pub on_screen_keyboard: bool,
    /// BL2630: screen magnification, 1.0 to 4.0 in steps of 0.25 (1.0 is off); applied live by the compositor.
    #[serde(default = "default_zoom")]
    pub zoom_factor: f64,
    /// BL2630: the cursor's size in px: 24, 32, 48 or 64; applied live.
    #[serde(default = "default_cursor_px")]
    pub cursor_size_px: u32,
    /// BL2630: flash the screen where a sound would play.
    #[serde(default)]
    pub visual_alerts: bool,
    /// BL2630: play stereo as mono.
    #[serde(default)]
    pub mono_audio: bool,
    /// BL3020: text scale factor — one of TEXT_SCALE_STOPS (1.0, 1.15, 1.3, 1.5, 2.0).
    /// Persisted to gsettings org.sankasi.interface text-scale-factor and to this file.
    #[serde(default = "default_text_scale")]
    pub text_scale_factor: f64,
}

fn default_zoom() -> f64 { 1.0 }
fn default_cursor_px() -> u32 { 24 }
fn default_text_scale() -> f64 { 1.0 }

/// BL2630: the cursor sizes the radio offers.
pub const CURSOR_SIZES: [u32; 4] = [24, 32, 48, 64];

/// BL3020: the five text-scale stops per look-and-feel.md §11.
pub const TEXT_SCALE_STOPS: [f64; 5] = [1.0, 1.15, 1.3, 1.5, 2.0];

impl AccessibilityState {
    /// Create a new state with sensible defaults matching GNOME/Freedesktop
    /// conventions.
    pub fn new() -> Self {
        Self {
            sticky_keys: false,
            slow_keys: false,
            slow_keys_delay_ms: 300,
            bounce_keys: false,
            bounce_keys_interval_ms: 100,
            on_screen_keyboard: false,
            zoom_factor: 1.0,
            cursor_size_px: 24,
            visual_alerts: false,
            mono_audio: false,
            text_scale_factor: 1.0,
        }
    }

    /// Load state from the given path, returning defaults if the file does not
    /// exist or cannot be parsed. Missing fields in valid JSON are filled from
    /// defaults (not zeroed) by deserializing into a default-shaped value first.
    pub fn load(path: &Path) -> Self {
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => return Self::new(),
        };
        // Parse as a generic Value first; if that fails, return defaults.
        let v: serde_json::Value = match serde_json::from_str(&content) {
            Ok(v) => v,
            Err(_) => return Self::new(),
        };
        // Start from defaults and overlay only the fields present in the file.
        let mut state = Self::new();
        if let Some(obj) = v.as_object() {
            if let Some(b) = obj.get("sticky_keys").and_then(|v| v.as_bool()) {
                state.sticky_keys = b;
            }
            if let Some(b) = obj.get("slow_keys").and_then(|v| v.as_bool()) {
                state.slow_keys = b;
            }
            if let Some(n) = obj.get("slow_keys_delay_ms").and_then(|v| v.as_u64()) {
                state.slow_keys_delay_ms = n as u32;
            }
            if let Some(b) = obj.get("bounce_keys").and_then(|v| v.as_bool()) {
                state.bounce_keys = b;
            }
            if let Some(n) = obj.get("bounce_keys_interval_ms").and_then(|v| v.as_u64()) {
                state.bounce_keys_interval_ms = n as u32;
            }
            if let Some(b) = obj.get("on_screen_keyboard").and_then(|v| v.as_bool()) {
                state.on_screen_keyboard = b;
            }
            if let Some(z) = obj.get("zoom_factor").and_then(|v| v.as_f64()) {
                state.zoom_factor = quantize_zoom(z);
            }
            if let Some(n) = obj.get("cursor_size_px").and_then(|v| v.as_u64()) {
                state.cursor_size_px = nearest_cursor_size(n as u32);
            }
            if let Some(b) = obj.get("visual_alerts").and_then(|v| v.as_bool()) {
                state.visual_alerts = b;
            }
            if let Some(b) = obj.get("mono_audio").and_then(|v| v.as_bool()) {
                state.mono_audio = b;
            }
            // BL3020: read text_scale_factor back from the file, snapping to a valid stop.
            if let Some(s) = obj.get("text_scale_factor").and_then(|v| v.as_f64()) {
                state.text_scale_factor = text_scale_from_fraction(text_scale_fraction(s));
            }
        }
        state
    }

    /// Persist state to the given path, creating parent directories as needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create config dir: {}", e))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize accessibility state: {}", e))?;
        // The input seat reads this file while Settings is running: publish a
        // complete JSON object so a partial write cannot disable active filters.
        use std::io::Write;
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        file.persist(path).map(|_| ()).map_err(|e| format!("failed to write accessibility config: {}", e.error))
    }

    /// Return the default config path: `$XDG_CONFIG_HOME/sankasi/accessibility.json`
    /// or `~/.config/sankasi/accessibility.json`.
    pub fn default_config_path() -> PathBuf {
        if let Ok(xdg) = crate::tenv::var("XDG_CONFIG_HOME") {
            PathBuf::from(xdg).join("sankasi").join("accessibility.json")
        } else if let Ok(home) = crate::tenv::var("HOME") {
            PathBuf::from(home)
                .join(".config")
                .join("sankasi")
                .join("accessibility.json")
        } else {
            PathBuf::from("/tmp/sankasi/accessibility.json")
        }
    }
}

/// Toggle sticky keys and return the new value.
pub fn set_sticky_keys(state: &mut AccessibilityState, enabled: bool) -> bool {
    state.sticky_keys = enabled;
    state.sticky_keys
}

/// Toggle slow keys and return the new value.
pub fn set_slow_keys(state: &mut AccessibilityState, enabled: bool) -> bool {
    state.slow_keys = enabled;
    state.slow_keys
}

/// Set slow keys delay in milliseconds. Clamped to [100, 2000] (BL2630: the pane's slider).
pub fn set_slow_keys_delay(state: &mut AccessibilityState, delay_ms: u32) -> u32 {
    state.slow_keys_delay_ms = delay_ms.clamp(100, 2000);
    state.slow_keys_delay_ms
}

/// Toggle bounce keys and return the new value.
pub fn set_bounce_keys(state: &mut AccessibilityState, enabled: bool) -> bool {
    state.bounce_keys = enabled;
    state.bounce_keys
}

/// Set bounce keys interval in milliseconds. Clamped to [10, 1000].
pub fn set_bounce_keys_interval(state: &mut AccessibilityState, interval_ms: u32) -> u32 {
    state.bounce_keys_interval_ms = interval_ms.clamp(10, 1000);
    state.bounce_keys_interval_ms
}

/// BL2630: zoom factor moved to the nearest 0.25 step inside 1.0 to 4.0.
pub fn quantize_zoom(z: f64) -> f64 {
    if !z.is_finite() {
        return 1.0;
    }
    (z.clamp(1.0, 4.0) * 4.0).round() / 4.0
}

/// BL2630: the offered cursor size nearest to `px`.
pub fn nearest_cursor_size(px: u32) -> u32 {
    CURSOR_SIZES.into_iter().min_by_key(|s| s.abs_diff(px)).unwrap_or(24)
}

/// BL2630: set the zoom factor; the compositor magnifies live.
pub fn set_zoom_factor(state: &mut AccessibilityState, z: f64) -> f64 {
    state.zoom_factor = quantize_zoom(z);
    state.zoom_factor
}

/// BL2630: set the cursor size (24, 32, 48 or 64 px; another value gives the nearest).
pub fn set_cursor_size_px(state: &mut AccessibilityState, px: u32) -> u32 {
    state.cursor_size_px = nearest_cursor_size(px);
    state.cursor_size_px
}

pub fn set_visual_alerts(state: &mut AccessibilityState, on: bool) -> bool {
    state.visual_alerts = on;
    on
}

pub fn set_mono_audio(state: &mut AccessibilityState, on: bool) -> bool {
    state.mono_audio = on;
    on
}

/// Toggle on-screen keyboard and return the new value.
pub fn set_on_screen_keyboard(state: &mut AccessibilityState, enabled: bool) -> bool {
    state.on_screen_keyboard = enabled;
    state.on_screen_keyboard
}

/// BL3020: snap a raw slider fraction (0..1) to the nearest of TEXT_SCALE_STOPS.
pub fn text_scale_from_fraction(f: f64) -> f64 {
    let target = 1.0 + f * (TEXT_SCALE_STOPS[TEXT_SCALE_STOPS.len() - 1] - TEXT_SCALE_STOPS[0]);
    TEXT_SCALE_STOPS
        .iter()
        .copied()
        .min_by(|a, b| (a - target).abs().partial_cmp(&(b - target).abs()).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or(1.0)
}

/// BL3020: the slider fraction for a given stop (inverse of text_scale_from_fraction).
pub fn text_scale_fraction(scale: f64) -> f64 {
    let range = TEXT_SCALE_STOPS[TEXT_SCALE_STOPS.len() - 1] - TEXT_SCALE_STOPS[0];
    if range <= 0.0 { return 0.0; }
    ((scale - TEXT_SCALE_STOPS[0]) / range).clamp(0.0, 1.0)
}

/// BL3020: set the text scale factor to one of the five stops and persist to
/// gsettings org.sankasi.interface text-scale-factor. Returns the snapped value.
pub fn set_text_scale_factor(state: &mut AccessibilityState, scale: f64) -> f64 {
    let snapped = text_scale_from_fraction(text_scale_fraction(scale));
    state.text_scale_factor = snapped;
    // Persist to gsettings so GTK and other consumers pick it up live.
    let _ = crate::desktop_config::gsettings_set_text_scale(snapped);
    snapped
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl462_accessibility_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Helper: create a unique temp path for accessibility config tests.
    fn temp_config_path(tag: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("bl462-{}-{}.json", tag, unique))
    }

    // ── State defaults ──

    /// BL462: default state has all features disabled.
    #[test]
    fn bl462_default_state_has_all_features_disabled() {
        let state = AccessibilityState::new();
        assert!(!state.sticky_keys, "sticky keys must default to off");
        assert!(!state.slow_keys, "slow keys must default to off");
        assert!(!state.bounce_keys, "bounce keys must default to off");
        assert!(
            !state.on_screen_keyboard,
            "on-screen keyboard must default to off"
        );
    }

    /// BL462: default slow keys delay is 300 ms.
    #[test]
    fn bl462_default_slow_keys_delay_is_300ms() {
        let state = AccessibilityState::new();
        assert_eq!(state.slow_keys_delay_ms, 300);
    }

    /// BL462: default bounce keys interval is 100 ms.
    #[test]
    fn bl462_default_bounce_keys_interval_is_100ms() {
        let state = AccessibilityState::new();
        assert_eq!(state.bounce_keys_interval_ms, 100);
    }

    // ── Toggles ──

    /// BL462: set_sticky_keys enables the feature.
    #[test]
    fn bl462_set_sticky_keys_enables() {
        let mut state = AccessibilityState::new();
        let result = set_sticky_keys(&mut state, true);
        assert!(result);
        assert!(state.sticky_keys);
    }

    /// BL462: set_sticky_keys disables the feature.
    #[test]
    fn bl462_set_sticky_keys_disables() {
        let mut state = AccessibilityState::new();
        state.sticky_keys = true;
        let result = set_sticky_keys(&mut state, false);
        assert!(!result);
        assert!(!state.sticky_keys);
    }

    /// BL462: set_slow_keys toggles correctly.
    #[test]
    fn bl462_set_slow_keys_toggles() {
        let mut state = AccessibilityState::new();
        assert!(set_slow_keys(&mut state, true));
        assert!(state.slow_keys);
        assert!(!set_slow_keys(&mut state, false));
        assert!(!state.slow_keys);
    }

    /// BL462: set_bounce_keys toggles correctly.
    #[test]
    fn bl462_set_bounce_keys_toggles() {
        let mut state = AccessibilityState::new();
        assert!(set_bounce_keys(&mut state, true));
        assert!(state.bounce_keys);
        assert!(!set_bounce_keys(&mut state, false));
        assert!(!state.bounce_keys);
    }

    /// BL462: set_on_screen_keyboard toggles correctly.
    #[test]
    fn bl462_set_on_screen_keyboard_toggles() {
        let mut state = AccessibilityState::new();
        assert!(set_on_screen_keyboard(&mut state, true));
        assert!(state.on_screen_keyboard);
        assert!(!set_on_screen_keyboard(&mut state, false));
        assert!(!state.on_screen_keyboard);
    }

    // ── Delay / interval clamping ──

    /// BL462 / BL2630: slow keys delay clamps below minimum to 100 ms (the slider's range is 100 to 2000).
    #[test]
    fn bl462_slow_keys_delay_clamps_below_min() {
        let mut state = AccessibilityState::new();
        let result = set_slow_keys_delay(&mut state, 10);
        assert_eq!(result, 100, "delay below 100 ms must clamp to 100");
        assert_eq!(state.slow_keys_delay_ms, 100);
    }

    /// BL462: slow keys delay clamps above maximum to 2000 ms.
    #[test]
    fn bl462_slow_keys_delay_clamps_above_max() {
        let mut state = AccessibilityState::new();
        let result = set_slow_keys_delay(&mut state, 5000);
        assert_eq!(result, 2000, "delay above 2000 ms must clamp to 2000");
        assert_eq!(state.slow_keys_delay_ms, 2000);
    }

    /// BL462: slow keys delay accepts valid value.
    #[test]
    fn bl462_slow_keys_delay_accepts_valid_value() {
        let mut state = AccessibilityState::new();
        let result = set_slow_keys_delay(&mut state, 500);
        assert_eq!(result, 500);
        assert_eq!(state.slow_keys_delay_ms, 500);
    }

    /// BL462: bounce keys interval clamps below minimum to 10 ms.
    #[test]
    fn bl462_bounce_keys_interval_clamps_below_min() {
        let mut state = AccessibilityState::new();
        let result = set_bounce_keys_interval(&mut state, 1);
        assert_eq!(result, 10, "interval below 10 ms must clamp to 10");
        assert_eq!(state.bounce_keys_interval_ms, 10);
    }

    /// BL462: bounce keys interval clamps above maximum to 1000 ms.
    #[test]
    fn bl462_bounce_keys_interval_clamps_above_max() {
        let mut state = AccessibilityState::new();
        let result = set_bounce_keys_interval(&mut state, 5000);
        assert_eq!(result, 1000, "interval above 1000 ms must clamp to 1000");
        assert_eq!(state.bounce_keys_interval_ms, 1000);
    }

    /// BL462: bounce keys interval accepts valid value.
    #[test]
    fn bl462_bounce_keys_interval_accepts_valid_value() {
        let mut state = AccessibilityState::new();
        let result = set_bounce_keys_interval(&mut state, 250);
        assert_eq!(result, 250);
        assert_eq!(state.bounce_keys_interval_ms, 250);
    }

    // ── Persistence round-trip ──

    /// BL462: save and load round-trips all fields.
    #[test]
    fn bl462_save_load_round_trip() {
        let path = temp_config_path("roundtrip");
        let mut state = AccessibilityState::new();
        state.sticky_keys = true;
        state.slow_keys = true;
        state.slow_keys_delay_ms = 450;
        state.bounce_keys = true;
        state.bounce_keys_interval_ms = 200;
        state.on_screen_keyboard = true;

        state.save(&path).expect("save must succeed");
        let loaded = AccessibilityState::load(&path);

        assert_eq!(loaded.sticky_keys, true);
        assert_eq!(loaded.slow_keys, true);
        assert_eq!(loaded.slow_keys_delay_ms, 450);
        assert_eq!(loaded.bounce_keys, true);
        assert_eq!(loaded.bounce_keys_interval_ms, 200);
        assert_eq!(loaded.on_screen_keyboard, true);

        let _ = fs::remove_file(&path);
    }

    /// BL462: load returns defaults when file does not exist.
    #[test]
    fn bl462_load_returns_defaults_for_missing_file() {
        let path = temp_config_path("missing");
        // Ensure the file does not exist.
        let _ = fs::remove_file(&path);
        let state = AccessibilityState::load(&path);
        assert_eq!(state, AccessibilityState::new());
    }

    /// BL462: load returns defaults when file contains invalid JSON.
    #[test]
    fn bl462_load_returns_defaults_for_invalid_json() {
        let path = temp_config_path("invalid");
        fs::write(&path, "not valid json {{{").unwrap();
        let state = AccessibilityState::load(&path);
        assert_eq!(state, AccessibilityState::new());
        let _ = fs::remove_file(&path);
    }

    /// BL462: save creates parent directories.
    #[test]
    fn bl462_save_creates_parent_directories() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir()
            .join(format!("bl462-nested-{}", unique))
            .join("sub")
            .join("accessibility.json");
        let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());

        let state = AccessibilityState::new();
        state.save(&path).expect("save must create parent dirs");
        assert!(path.exists(), "config file must exist after save");

        let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// BL462: serialized JSON contains all six fields.
    #[test]
    fn bl462_serialized_json_contains_all_fields() {
        let state = AccessibilityState::new();
        let json = serde_json::to_string_pretty(&state).unwrap();
        assert!(json.contains("\"sticky_keys\""), "must contain sticky_keys");
        assert!(json.contains("\"slow_keys\""), "must contain slow_keys");
        assert!(
            json.contains("\"slow_keys_delay_ms\""),
            "must contain slow_keys_delay_ms"
        );
        assert!(json.contains("\"bounce_keys\""), "must contain bounce_keys");
        assert!(
            json.contains("\"bounce_keys_interval_ms\""),
            "must contain bounce_keys_interval_ms"
        );
        assert!(
            json.contains("\"on_screen_keyboard\""),
            "must contain on_screen_keyboard"
        );
    }

    /// BL462: partial JSON (missing fields) loads with defaults for missing.
    #[test]
    fn bl462_partial_json_fills_missing_with_defaults() {
        let path = temp_config_path("partial");
        // Only sticky_keys is set; everything else should default.
        fs::write(&path, r#"{"sticky_keys": true}"#).unwrap();
        let state = AccessibilityState::load(&path);
        assert!(state.sticky_keys);
        assert!(!state.slow_keys);
        assert!(!state.bounce_keys);
        assert!(!state.on_screen_keyboard);
        assert_eq!(state.slow_keys_delay_ms, 300);
        assert_eq!(state.bounce_keys_interval_ms, 100);
        let _ = fs::remove_file(&path);
    }
}
/// BL2630: the Vision, Hearing and Motor values: zoom 1.0 to 4.0 in 0.25 steps, the four cursor sizes, slow keys 100 to 2000 ms, and
/// what is written for the compositor (which reads this file every 250 ms, so a change applies live).
#[cfg(test)]
mod bl2630_tests {
    use super::*;

    #[test]
    fn zoom_moves_to_a_quarter_step_inside_one_to_four() {
        let mut s = AccessibilityState::new();
        assert_eq!(s.zoom_factor, 1.0, "off by default");
        assert_eq!(set_zoom_factor(&mut s, 2.0), 2.0);
        assert_eq!(set_zoom_factor(&mut s, 2.1), 2.0);
        assert_eq!(set_zoom_factor(&mut s, 2.2), 2.25);
        assert_eq!(set_zoom_factor(&mut s, 0.2), 1.0);
        assert_eq!(set_zoom_factor(&mut s, 9.0), 4.0);
        assert_eq!(set_zoom_factor(&mut s, f64::NAN), 1.0);
    }

    #[test]
    fn the_cursor_is_24_32_48_or_64_px() {
        let mut s = AccessibilityState::new();
        assert_eq!(s.cursor_size_px, 24);
        for px in CURSOR_SIZES {
            assert_eq!(set_cursor_size_px(&mut s, px), px);
        }
        assert_eq!(set_cursor_size_px(&mut s, 40), 32, "the nearest offered size (a tie goes to the smaller)");
        assert_eq!(set_cursor_size_px(&mut s, 50), 48);
        assert_eq!(set_cursor_size_px(&mut s, 500), 64);
    }

    #[test]
    fn slow_keys_delay_is_100_to_2000_ms_and_hearing_switches_work() {
        let mut s = AccessibilityState::new();
        assert_eq!(set_slow_keys_delay(&mut s, 10), 100);
        assert_eq!(set_slow_keys_delay(&mut s, 750), 750);
        assert_eq!(set_slow_keys_delay(&mut s, 99_999), 2000);
        assert!(set_visual_alerts(&mut s, true) && set_mono_audio(&mut s, true));
        assert!(s.visual_alerts && s.mono_audio);
    }

    #[test]
    fn the_values_round_trip_through_the_file_the_compositor_reads() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("accessibility.json");
        let mut s = AccessibilityState::new();
        set_zoom_factor(&mut s, 2.0);
        set_cursor_size_px(&mut s, 48);
        set_visual_alerts(&mut s, true);
        set_mono_audio(&mut s, true);
        set_sticky_keys(&mut s, true);
        s.save(&path).unwrap();
        let back = AccessibilityState::load(&path);
        assert_eq!(back, s);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((v["zoom_factor"].as_f64(), v["cursor_size_px"].as_u64()), (Some(2.0), Some(48)), "the keys the compositor reads");
        // an older file (without the new keys) loads with their defaults
        std::fs::write(&path, r#"{"sticky_keys": true}"#).unwrap();
        let old = AccessibilityState::load(&path);
        assert!(old.sticky_keys && old.zoom_factor == 1.0 && old.cursor_size_px == 24);
        // a hand-edited value is brought back into range
        std::fs::write(&path, r#"{"zoom_factor": 9.7, "cursor_size_px": 30}"#).unwrap();
        let odd = AccessibilityState::load(&path);
        assert_eq!((odd.zoom_factor, odd.cursor_size_px), (4.0, 32));
    }
}
