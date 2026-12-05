//! BL2800: Dynamic light/dark wallpaper pairs.
//!
//! Settings → Wallpaper → Dynamic accepts two files (Light and Dark); the
//! compositor switches between them when the system theme changes (light ↔ dark).
//! The transition uses `CROSSFADE_DURATION_MS` (300 ms) crossfade per
//! `motion.duration.slow`. The default wallpaper ships as a dynamic pair per
//! `docs/design/wallpaper-fluid-default.md`.

use serde::{Deserialize, Serialize};

/// Crossfade duration in milliseconds for theme-triggered wallpaper transitions.
/// Matches `motion.duration.slow` (~300 ms; workspace token is 280 ms, signature 320 ms).
pub const CROSSFADE_DURATION_MS: u64 = 300;

/// The default dynamic pair shipped with Sankasi OS (fluid-default per wallpaper-fluid-default.md).
pub const DEFAULT_PAIR_LIGHT: &str = "fluid-default-light";
pub const DEFAULT_PAIR_DARK: &str = "fluid-default-dark";

/// A dynamic wallpaper pair: one file for light theme, one for dark.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicPair {
    /// Wallpaper id (file stem without extension) for light theme.
    pub light: String,
    /// Wallpaper id (file stem without extension) for dark theme.
    pub dark: String,
}

impl DynamicPair {
    /// Create a new dynamic pair from light and dark wallpaper ids.
    pub fn new(light: impl Into<String>, dark: impl Into<String>) -> Self {
        Self {
            light: light.into(),
            dark: dark.into(),
        }
    }

    /// The default fluid-default pair shipped with Sankasi OS.
    pub fn default_pair() -> Self {
        Self::new(DEFAULT_PAIR_LIGHT, DEFAULT_PAIR_DARK)
    }

    /// Resolve which wallpaper id to use for the given theme.
    ///
    /// `light` is true when the system is in light theme, false for dark.
    pub fn resolve(&self, light: bool) -> &str {
        if light { &self.light } else { &self.dark }
    }

    /// Check whether both ids are non-empty and valid wallpaper identifiers.
    ///
    /// Valid ids contain only lowercase ASCII letters, digits, `_`, and `-`,
    /// and are at most 48 characters long.
    pub fn is_valid(&self) -> bool {
        is_valid_id(&self.light) && is_valid_id(&self.dark)
    }
}

/// Check whether a wallpaper id is valid: non-empty, ≤48 chars, lowercase alphanumeric plus `_` and `-`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Persisted state: the currently active dynamic pair (if any).
/// Stored in desktop.json alongside `wallpaper` and `wallpaper_per_output`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicWallpaperConfig {
    /// The active dynamic pair, if the user has selected one.
    /// When `Some`, the compositor resolves light/dark on theme change.
    /// When `None`, the static `wallpaper` field is used instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_pair: Option<DynamicPair>,
}

impl DynamicWallpaperConfig {
    /// Create a config with the given dynamic pair active.
    pub fn with_pair(pair: DynamicPair) -> Self {
        Self {
            dynamic_pair: Some(pair),
        }
    }

    /// Resolve the current wallpaper id for the given theme.
    /// Returns `None` if no dynamic pair is configured.
    pub fn resolve(&self, light: bool) -> Option<&str> {
        self.dynamic_pair.as_ref().map(|p| p.resolve(light))
    }

    /// Whether a dynamic pair is currently configured.
    pub fn is_active(&self) -> bool {
        self.dynamic_pair.is_some()
    }
}

// ---------------------------------------------------------------------------
// BL2800: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2800_tests {
    use super::*;

    #[test]
    fn bl2800_default_pair_is_fluid_default() {
        let pair = DynamicPair::default_pair();
        assert_eq!(pair.light, "fluid-default-light", "BL2800: default light must be fluid-default-light");
        assert_eq!(pair.dark, "fluid-default-dark", "BL2800: default dark must be fluid-default-dark");
        assert!(pair.is_valid(), "BL2800: default pair must be valid");
    }

    #[test]
    fn bl2800_resolve_returns_light_for_light_theme() {
        let pair = DynamicPair::new("my-light-wall", "my-dark-wall");
        assert_eq!(pair.resolve(true), "my-light-wall", "BL2800: light theme must resolve to light variant");
    }

    #[test]
    fn bl2800_resolve_returns_dark_for_dark_theme() {
        let pair = DynamicPair::new("my-light-wall", "my-dark-wall");
        assert_eq!(pair.resolve(false), "my-dark-wall", "BL2800: dark theme must resolve to dark variant");
    }

    #[test]
    fn bl2800_config_resolve_with_active_pair() {
        let cfg = DynamicWallpaperConfig::with_pair(DynamicPair::new("sunrise-light", "sunrise-dark"));
        assert_eq!(cfg.resolve(true), Some("sunrise-light"), "BL2800: config must resolve light for light theme");
        assert_eq!(cfg.resolve(false), Some("sunrise-dark"), "BL2800: config must resolve dark for dark theme");
        assert!(cfg.is_active(), "BL2800: config with pair must be active");
    }

    #[test]
    fn bl2800_config_resolve_without_pair_returns_none() {
        let cfg = DynamicWallpaperConfig::default();
        assert_eq!(cfg.resolve(true), None, "BL2800: empty config must return None");
        assert_eq!(cfg.resolve(false), None, "BL2800: empty config must return None");
        assert!(!cfg.is_active(), "BL2800: empty config must not be active");
    }

    #[test]
    fn bl2800_crossfade_duration_is_300ms() {
        assert_eq!(
            CROSSFADE_DURATION_MS, 300,
            "BL2800: crossfade must be 300 ms per motion.duration.slow"
        );
    }

    #[test]
    fn bl2800_valid_id_accepts_legal_characters() {
        assert!(is_valid_id("fluid-default-light"));
        assert!(is_valid_id("aurora"));
        assert!(is_valid_id("my_wallpaper-01"));
        assert!(is_valid_id("a"));
    }

    #[test]
    fn bl2800_valid_id_rejects_invalid_characters() {
        assert!(!is_valid_id(""), "BL2800: empty id must be invalid");
        assert!(!is_valid_id("Has-Uppercase"), "BL2800: uppercase must be invalid");
        assert!(!is_valid_id("has space"), "BL2800: spaces must be invalid");
        assert!(!is_valid_id("has/slash"), "BL2800: slashes must be invalid");
        assert!(!is_valid_id("../etc/passwd"), "BL2800: path traversal must be invalid");
        let long: String = "a".repeat(49);
        assert!(!is_valid_id(&long), "BL2800: >48 chars must be invalid");
        assert!(is_valid_id(&"a".repeat(48)), "BL2800: exactly 48 chars must be valid");
    }

    #[test]
    fn bl2800_pair_validity_checks_both_ids() {
        let valid = DynamicPair::new("light-ok", "dark-ok");
        assert!(valid.is_valid());

        let bad_light = DynamicPair::new("BAD", "dark-ok");
        assert!(!bad_light.is_valid(), "BL2800: invalid light id must fail pair validation");

        let bad_dark = DynamicPair::new("light-ok", "");
        assert!(!bad_dark.is_valid(), "BL2800: empty dark id must fail pair validation");
    }

    #[test]
    fn bl2800_config_serialization_roundtrip() {
        let cfg = DynamicWallpaperConfig::with_pair(DynamicPair::new("test-light", "test-dark"));
        let json = serde_json::to_string(&cfg).expect("BL2800: serialization must succeed");
        let restored: DynamicWallpaperConfig =
            serde_json::from_str(&json).expect("BL2800: deserialization must succeed");
        assert_eq!(cfg, restored, "BL2800: roundtrip must preserve config");
    }

    #[test]
    fn bl2800_empty_config_serialization_omits_field() {
        let cfg = DynamicWallpaperConfig::default();
        let json = serde_json::to_string(&cfg).expect("BL2800: serialization must succeed");
        assert!(
            !json.contains("dynamic_pair"),
            "BL2800: empty config must omit dynamic_pair field, got: {}",
            json
        );
    }

    #[test]
    fn bl2800_switch_theme_light_to_dark_resolves_correctly() {
        // Simulate: set a dynamic pair, switch theme to light, assert light variant;
        // then switch to dark, assert dark variant.
        let pair = DynamicPair::new("coastal-light", "coastal-dark");
        let cfg = DynamicWallpaperConfig::with_pair(pair);

        // Theme is light
        let wp_light = cfg.resolve(true).expect("BL2800: must resolve for light theme");
        assert_eq!(wp_light, "coastal-light", "BL2800: light theme must show light wallpaper");

        // Theme switches to dark
        let wp_dark = cfg.resolve(false).expect("BL2800: must resolve for dark theme");
        assert_eq!(wp_dark, "coastal-dark", "BL2800: dark theme must show dark wallpaper");

        // Verify they differ (visual coherence means paired but distinct)
        assert_ne!(wp_light, wp_dark, "BL2800: light and dark variants must differ");
    }
}