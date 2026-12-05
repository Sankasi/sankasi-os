//! Platform Theme Service library (row 927).
//!
//! Reads signed theme packages, applies per-user/tenant overrides,
//! materializes the cache at `/run/sankasi/theme.json`, and emits
//! `theme.changed` events via the platform event bus.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use thiserror::Error;
use tracing::{info, warn};

/// Path where the materialized theme cache is written.
pub const THEME_CACHE_PATH: &str = "/run/sankasi/theme.json";

/// Default system theme package directory.
pub const SYSTEM_THEME_DIR: &str = "/usr/share/sankasi/themes";

/// User override directory.
pub const USER_THEME_DIR: &str = "/var/lib/sankasi/theme";

/// Platform event name emitted on theme change.
pub const THEME_CHANGED_EVENT: &str = "sankasi.theme.changed";

#[derive(Debug, Error)]
pub enum ThemeServiceError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("package not found: {0}")]
    PackageNotFound(String),
}

pub type Result<T> = std::result::Result<T, ThemeServiceError>;

/// Colour tokens matching compositor/src/theme.rs schema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColours {
    pub accent: String,
    pub surface: String,
    #[serde(default = "default_surface_alt")]
    pub surface_alt: String,
    pub on_surface: String,
    #[serde(default = "default_outline")]
    pub outline: String,
    #[serde(default = "default_error")]
    pub error: String,
    #[serde(default = "default_glass_tint")]
    pub glass_tint: String,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f64,
}

// GD2 (design review 7 Nov): the default theme is Obsidian Black, the guide's roles (design/tokens.json theme obsidian-black; a
// test keeps these and the shipped themes/default/theme.json equal to it). Mercury and Titanium stay installable.
fn default_surface_alt() -> String {
    "#191D23".into() // toolbar, elevated panel
}
fn default_outline() -> String {
    "#292E36".into() // border
}
fn default_error() -> String {
    "#D76E7B".into() // status: problem
}
fn default_glass_tint() -> String {
    "#21262E".into() // menu
}
fn default_glass_opacity() -> f64 {
    0.82 // the guide's 75 to 88 %
}

/// Radius tokens (px).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeRadii {
    #[serde(default = "default_window_radius")]
    pub window: u32,
    #[serde(default = "default_button_radius")]
    pub button: u32,
    #[serde(default = "default_panel_radius")]
    pub panel: u32,
    #[serde(default = "default_dialog_radius")]
    pub dialog: u32,
}

fn default_window_radius() -> u32 {
    8
}
fn default_button_radius() -> u32 {
    6
}
fn default_panel_radius() -> u32 {
    10
}
fn default_dialog_radius() -> u32 {
    12
}

/// Motion tokens.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMotion {
    #[serde(default = "default_duration_ms")]
    pub duration_ms: u32,
    #[serde(default = "default_curve")]
    pub curve: String,
    #[serde(default)]
    pub reduce_motion: bool,
}

fn default_duration_ms() -> u32 {
    200
}
fn default_curve() -> String {
    "ease-out-cubic".into()
}

/// Typography tokens.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeTypography {
    #[serde(default = "default_family")]
    pub family: String,
    #[serde(default = "default_scale")]
    pub scale: Vec<u32>,
    #[serde(default = "default_line_height")]
    pub line_height: f64,
    /// Body text size in px. Platform-owned setting (default 13).
    /// Flows through theme.json → compositor → engine as `base_size`.
    #[serde(default = "default_body_size")]
    pub body_size: f64,
}

fn default_family() -> String {
    "Sankasi Sans".into()
}
fn default_scale() -> Vec<u32> {
    vec![12, 14, 16, 20, 24, 32]
}
fn default_line_height() -> f64 {
    1.4
}
fn default_body_size() -> f64 {
    13.0
}

/// Complete theme descriptor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Theme {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default = "default_id")]
    pub id: String,
    #[serde(default = "default_name")]
    pub name: String,
    #[serde(default = "default_variant")]
    pub variant: String,
    #[serde(default)]
    pub colours: ThemeColours,
    #[serde(default)]
    pub radii: ThemeRadii,
    #[serde(default)]
    pub motion: ThemeMotion,
    #[serde(default)]
    pub typography: ThemeTypography,
    /// Brand tokens (assistant name). Written by the service so the compositor
    /// can round-trip without losing this field on reload.
    #[serde(default)]
    pub brand: ThemeBrand,
    /// Tile colour gradients for launcher/app-grid tiles. Opaque to the service;
    /// preserved as-is so the compositor can read back what it wrote.
    #[serde(default, rename = "tileColors")]
    pub tile_colors: serde_json::Value,
}

/// Brand tokens carried in the theme cache.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeBrand {
    #[serde(default = "default_assistant_name", deserialize_with = "assistant_name_current")]
    pub assistant_name: String,
}

fn default_assistant_name() -> String {
    "Ask Sankasi".into()
}

/// A theme saved before the assistant was renamed holds its old name: it reads as the current default.
fn assistant_name_current<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    let name = <String as serde::Deserialize>::deserialize(d)?;
    Ok(if name == sankasi_env::legacy::ASSISTANT_NAME { default_assistant_name() } else { name })
}

impl Default for ThemeBrand {
    fn default() -> Self {
        Self {
            assistant_name: default_assistant_name(),
        }
    }
}

fn default_schema() -> u32 {
    1
}
fn default_id() -> String {
    "obsidian-black".into()
}
fn default_name() -> String {
    "Obsidian Black".into()
}
fn default_variant() -> String {
    "dark".into()
}

impl Default for ThemeColours {
    fn default() -> Self {
        Self {
            accent: "#3569BD".into(),  // accent_neutral (obsidian-black)
            surface: "#21262E".into(), // menu, popover (obsidian-black)
            surface_alt: default_surface_alt(),
            on_surface: "#F4F6F9".into(), // primary text (obsidian-black)
            outline: default_outline(),
            error: default_error(),
            glass_tint: default_glass_tint(),
            glass_opacity: default_glass_opacity(),
        }
    }
}

impl Default for ThemeRadii {
    fn default() -> Self {
        Self {
            window: default_window_radius(),
            button: default_button_radius(),
            panel: default_panel_radius(),
            dialog: default_dialog_radius(),
        }
    }
}

impl Default for ThemeMotion {
    fn default() -> Self {
        Self {
            duration_ms: default_duration_ms(),
            curve: default_curve(),
            reduce_motion: false,
        }
    }
}

impl Default for ThemeTypography {
    fn default() -> Self {
        Self {
            family: default_family(),
            scale: default_scale(),
            line_height: default_line_height(),
            body_size: default_body_size(),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            schema: default_schema(),
            id: default_id(),
            name: default_name(),
            variant: default_variant(),
            colours: ThemeColours::default(),
            radii: ThemeRadii::default(),
            motion: ThemeMotion::default(),
            typography: ThemeTypography::default(),
            brand: ThemeBrand::default(),
            tile_colors: serde_json::Value::Null,
        }
    }
}

/// Validate hex colour: must be #RRGGBB or #RRGGBBAA.
fn validate_hex_colour(field: &str, value: &str) -> Result<()> {
    if !value.starts_with('#') {
        return Err(ThemeServiceError::Validation(format!(
            "{}: must start with '#', got '{}'",
            field, value
        )));
    }
    let hex = &value[1..];
    if hex.len() != 6 && hex.len() != 8 {
        return Err(ThemeServiceError::Validation(format!(
            "{}: must be 7 or 9 chars (#RRGGBB or #RRGGBBAA), got '{}' (len {})",
            field,
            value,
            value.len()
        )));
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ThemeServiceError::Validation(format!(
            "{}: contains non-hex chars: '{}'",
            field, value
        )));
    }
    Ok(())
}

/// Validate a complete theme.
pub fn validate_theme(theme: &Theme) -> Result<()> {
    if theme.schema != 1 {
        return Err(ThemeServiceError::Validation(format!(
            "schema: expected 1, got {}",
            theme.schema
        )));
    }
    validate_hex_colour("colours.accent", &theme.colours.accent)?;
    validate_hex_colour("colours.surface", &theme.colours.surface)?;
    validate_hex_colour("colours.surfaceAlt", &theme.colours.surface_alt)?;
    validate_hex_colour("colours.onSurface", &theme.colours.on_surface)?;
    validate_hex_colour("colours.outline", &theme.colours.outline)?;
    validate_hex_colour("colours.error", &theme.colours.error)?;
    validate_hex_colour("colours.glassTint", &theme.colours.glass_tint)?;
    if !(0.0..=1.0).contains(&theme.colours.glass_opacity) {
        return Err(ThemeServiceError::Validation(format!(
            "colours.glassOpacity: must be in [0.0, 1.0], got {}",
            theme.colours.glass_opacity
        )));
    }
    if theme.typography.scale.is_empty() {
        return Err(ThemeServiceError::Validation(
            "typography.scale: must not be empty".into(),
        ));
    }
    for w in theme.typography.scale.windows(2) {
        if w[0] >= w[1] {
            return Err(ThemeServiceError::Validation(format!(
                "typography.scale: must be strictly increasing, got {:?} before {:?}",
                w[0], w[1]
            )));
        }
    }
    Ok(())
}

/// Compute SHA-256 hash of serialized theme for change detection.
pub fn theme_hash(theme: &Theme) -> String {
    let json = serde_json::to_string(theme).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    hex::encode(hasher.finalize())
}

/// Load theme from a JSON file, validating on read.
pub fn load_theme_file(path: &Path) -> Result<Theme> {
    let contents = std::fs::read_to_string(path)?;
    let theme: Theme = serde_json::from_str(&contents)?;
    validate_theme(&theme)?;
    Ok(theme)
}

/// Merge user overrides onto a base theme (shallow merge per spec).
pub fn merge_overrides(base: &Theme, overrides: &Theme) -> Theme {
    Theme {
        schema: base.schema,
        id: base.id.clone(),
        name: base.name.clone(),
        variant: base.variant.clone(),
        colours: ThemeColours {
            accent: overrides.colours.accent.clone(),
            surface: overrides.colours.surface.clone(),
            surface_alt: overrides.colours.surface_alt.clone(),
            on_surface: overrides.colours.on_surface.clone(),
            outline: overrides.colours.outline.clone(),
            error: overrides.colours.error.clone(),
            glass_tint: overrides.colours.glass_tint.clone(),
            glass_opacity: overrides.colours.glass_opacity,
        },
        radii: overrides.radii.clone(),
        motion: overrides.motion.clone(),
        typography: overrides.typography.clone(),
        brand: overrides.brand.clone(),
        tile_colors: overrides.tile_colors.clone(),
    }
}

/// Materialize the active theme to the cache path.
pub fn write_cache(theme: &Theme, cache_path: &Path) -> Result<()> {
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(theme)?;
    // DP1: written whole, then renamed into place, so a reader (the compositor's watcher) never sees half a theme
    let tmp = cache_path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, cache_path)?;
    info!(
        path = %cache_path.display(),
        theme_id = %theme.id,
        "Wrote theme cache"
    );
    Ok(())
}

/// Load the active theme following the platform boot order:
/// 1. System default from `/usr/share/sankasi/themes/<id>/theme.json`.
/// 2. User override from `/var/lib/sankasi/theme/override.json` if present.
/// 3. Falls back to built-in default if neither exists.
pub fn resolve_active_theme() -> Theme {
    // Try system default first.
    let system_default = Path::new(SYSTEM_THEME_DIR)
        .join("obsidian-black")
        .join("theme.json");
    let mut theme = if system_default.exists() {
        match load_theme_file(&system_default) {
            Ok(t) => {
                info!(path = %system_default.display(), "Loaded system theme");
                t
            }
            Err(e) => {
                warn!(error = %e, "System theme invalid, using built-in default");
                Theme::default()
            }
        }
    } else {
        info!("No system theme found, using built-in default");
        Theme::default()
    };

    // Apply user overrides if present.
    let user_override = Path::new(USER_THEME_DIR).join("override.json");
    if user_override.exists() {
        match load_theme_file(&user_override) {
            Ok(overrides) => {
                info!(path = %user_override.display(), "Applying user theme overrides");
                theme = merge_overrides(&theme, &overrides);
            }
            Err(e) => {
                warn!(error = %e, "User override invalid, ignoring");
            }
        }
    }

    theme
}

/// Colour keys of older theme packages and of the service's former built-in base, as the compositor names them.
/// The owner PC (6 Nov) had no theme package, so the service wrote its built-in base with `surface_primary` and
/// `text_primary`, and the compositor's parse failed on the missing `surface`.
const COLOUR_ALIASES: &[(&str, &str)] = &[
    ("surface_primary", "surface"),
    ("surfacePrimary", "surface"),
    ("surface_secondary", "surfaceAlt"),
    ("surfaceSecondary", "surfaceAlt"),
    ("surface_alt", "surfaceAlt"),
    ("text_primary", "onSurface"),
    ("textPrimary", "onSurface"),
    ("on_surface", "onSurface"),
    ("border", "outline"),
    ("glass_tint", "glassTint"),
    ("glass_opacity", "glassOpacity"),
];

/// `layer` with its colour keys renamed to the schema's, so it merges onto the right fields.
fn normalise_layer(layer: &serde_json::Value) -> serde_json::Value {
    let mut v = layer.clone();
    if let Some(c) = v.get_mut("colours").and_then(|c| c.as_object_mut()) {
        for (old, new) in COLOUR_ALIASES {
            if let Some(val) = c.remove(*old) {
                c.entry(new.to_string()).or_insert(val);
            }
        }
    }
    v
}

/// Deep-merge `source` into `target`: objects merge key by key, any other value replaces.
pub fn merge_json(target: &mut serde_json::Value, source: &serde_json::Value) {
    match (target, source) {
        (serde_json::Value::Object(t), serde_json::Value::Object(s)) => {
            for (key, val) in s {
                match t.get_mut(key) {
                    Some(existing) => merge_json(existing, val),
                    None => {
                        t.insert(key.clone(), val.clone());
                    }
                }
            }
        }
        (t, s) => *t = s.clone(),
    }
}

/// The theme the service writes to the cache: the built-in default, then `layers` in order (the theme package, the
/// override files, a live change request), each in the schema's names. The result is always a whole, valid `Theme`,
/// so the compositor can parse every file the service writes; a layer that would make it invalid is left out.
pub fn materialize(layers: &[serde_json::Value]) -> Theme {
    let mut theme = Theme::default();
    for layer in layers {
        let mut merged = serde_json::to_value(&theme).unwrap_or_default();
        merge_json(&mut merged, &normalise_layer(layer));
        match serde_json::from_value::<Theme>(merged) {
            Ok(t) if validate_theme(&t).is_ok() => theme = t,
            Ok(t) => warn!(error = ?validate_theme(&t).err(), "theme layer left out: invalid"),
            Err(e) => warn!(error = %e, "theme layer left out: does not fit the theme schema"),
        }
    }
    theme
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_is_valid() {
        let theme = Theme::default();
        assert!(validate_theme(&theme).is_ok());
    }

    #[test]
    fn rejects_invalid_accent() {
        let mut theme = Theme::default();
        theme.colours.accent = "not-a-colour".into();
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn rejects_glass_opacity_out_of_range() {
        let mut theme = Theme::default();
        theme.colours.glass_opacity = 1.5;
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn rejects_non_increasing_scale() {
        let mut theme = Theme::default();
        theme.typography.scale = vec![16, 14, 12];
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn rejects_empty_scale() {
        let mut theme = Theme::default();
        theme.typography.scale = vec![];
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn theme_hash_changes_on_accent_change() {
        let t1 = Theme::default();
        let mut t2 = Theme::default();
        t2.colours.accent = "#FF0000".into();
        assert_ne!(theme_hash(&t1), theme_hash(&t2));
    }

    #[test]
    fn theme_hash_stable_for_same_theme() {
        let t1 = Theme::default();
        let t2 = Theme::default();
        assert_eq!(theme_hash(&t1), theme_hash(&t2));
    }

    #[test]
    fn serialization_round_trip() {
        let theme = Theme::default();
        let json = serde_json::to_string(&theme).unwrap();
        let deserialized: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(theme, deserialized);
    }

    #[test]
    fn merge_overrides_replaces_accent() {
        let base = Theme::default();
        let mut overrides = Theme::default();
        overrides.colours.accent = "#FF0000".into();
        let merged = merge_overrides(&base, &overrides);
        assert_eq!(merged.colours.accent, "#FF0000");
        assert_eq!(merged.id, base.id);
    }

    #[test]
    fn write_cache_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("theme.json");
        let theme = Theme::default();
        write_cache(&theme, &cache).unwrap();
        assert!(cache.exists());
        let loaded = load_theme_file(&cache).unwrap();
        assert_eq!(loaded, theme);
    }

    #[test]
    fn resolve_active_theme_returns_default_when_no_files() {
        // In test environment, neither system nor user paths exist.
        let theme = resolve_active_theme();
        assert_eq!(theme, Theme::default());
    }

    #[test]
    fn materialize_maps_the_former_colour_names_and_skips_a_layer_that_does_not_fit() {
        let legacy = serde_json::json!({"colours": {"surface_primary": "#101010", "text_primary": "#EEEEEE",
            "surface_secondary": "#202020", "border": "#303030"}});
        let bad = serde_json::json!({"colours": {"accent": 7}});
        let live = serde_json::json!({"colours": {"accent": "#3AA59D"}});
        let t = materialize(&[legacy, bad, live]);
        assert_eq!(t.colours.surface, "#101010");
        assert_eq!(t.colours.on_surface, "#EEEEEE");
        assert_eq!(t.colours.surface_alt, "#202020");
        assert_eq!(t.colours.outline, "#303030");
        assert_eq!(t.colours.accent, "#3AA59D");
        assert!(validate_theme(&t).is_ok());
        assert_eq!(materialize(&[]), Theme::default());
    }

    #[test]
    fn boot_resolves_to_obsidian_black_default_when_saved_theme_missing() {
        let theme = Theme::default();
        assert_eq!(theme.id, "obsidian-black");
        assert_eq!(theme.variant, "dark");
        assert_ne!(theme.id, "mercury-light");
    }
}
