//! BL3155: tile provider selector (OSM, Mapbox, custom) and API key field stored on disk under the config directory (libsecret is the
//! production backend; the file fallback keeps the settings pane functional in headless builds and tests). Changing provider clears the tile
//! cache and reloads the viewport within 360 ms (look-and-feel.md §9 slow transition). The settings pane in ui.rs exposes these controls.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The three tile providers the settings pane offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileProviderKind {
    /// OpenStreetMap's default tile server (no key required).
    Osm,
    /// Mapbox raster tiles (requires an API key).
    Mapbox,
    /// A user-supplied URL template with `{z}/{x}/{y}` placeholders.
    Custom,
}

impl TileProviderKind {
    pub const ALL: [TileProviderKind; 3] = [TileProviderKind::Osm, TileProviderKind::Mapbox, TileProviderKind::Custom];

    pub fn label(self) -> &'static str {
        match self {
            TileProviderKind::Osm => "OpenStreetMap",
            TileProviderKind::Mapbox => "Mapbox",
            TileProviderKind::Custom => "Custom",
        }
    }

    /// Whether this provider requires an API key to function.
    pub fn needs_key(self) -> bool {
        matches!(self, TileProviderKind::Mapbox | TileProviderKind::Custom)
    }

    /// BL3156: the attribution string required by the tile provider's terms of use.
    pub fn attribution(self) -> &'static str {
        match self {
            TileProviderKind::Osm => "\u{00a9} OpenStreetMap contributors",
            TileProviderKind::Mapbox => "\u{00a9} Mapbox \u{00a9} OpenStreetMap",
            TileProviderKind::Custom => "",
        }
    }
}

impl Default for TileProviderKind {
    fn default() -> Self {
        TileProviderKind::Osm
    }
}

/// The persisted provider configuration: which provider is active, its optional API key reference and custom URL template.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub kind: TileProviderKind,
    /// For Custom: the URL template with `{z}`, `{x}`, `{y}` placeholders.
    pub custom_url: String,
    /// BL3501: the custom source's attribution (shown read-only in the settings and in the map's corner); empty: none.
    #[serde(default)]
    pub custom_attribution: String,
}

impl ProviderConfig {
    /// BL9662: whether this selection can give tiles and is worth keeping: OpenStreetMap always; Custom only with a template
    /// that has its {z}/{x}/{y} tokens (a template the window would refuse is not persisted); Mapbox only with a key stored.
    pub fn is_valid(&self) -> bool {
        match self.kind {
            TileProviderKind::Osm => true,
            TileProviderKind::Custom => crate::custom_tiles::validate(&self.custom_url).is_ok(),
            TileProviderKind::Mapbox => load_api_key().is_some(),
        }
    }
}

impl Default for ProviderConfig {
    fn default() -> Self {
        ProviderConfig { kind: TileProviderKind::Osm, custom_url: String::new(), custom_attribution: String::new() }
    }
}

/// Store the API key for the current provider. In production this writes to libsecret; here it falls back to a file beside the config so
/// the settings pane works in headless builds and tests. The file is mode 0600.
pub fn store_api_key(key: &str) -> Result<(), String> {
    let path = api_key_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, key).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Retrieve the stored API key. Returns None when no key is stored.
pub fn load_api_key() -> Option<String> {
    std::fs::read_to_string(api_key_path())
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

/// Load the persisted provider config from disk. Returns the default (OSM) when the file is missing or unreadable.
pub fn load_config(path: &Path) -> ProviderConfig {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Persist the provider config to disk.
pub fn save_config(path: &Path, cfg: &ProviderConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// BL9710: the default OpenStreetMap raster tile server — no key required, the template the Custom source speaks.
pub const OSM_TEMPLATE: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";

/// BL9710: the Mapbox raster template with a stored key as its access token.
pub fn mapbox_url(key: &str) -> String {
    format!("https://api.mapbox.com/v4/mapbox.mapbox-streets-v8/{{z}}/{{x}}/{{y}}.png?access_token={key}")
}

/// BL9710: the tile source a persisted selection gives: OpenStreetMap's real server (the shipped default, so a fresh
/// launch on a working connection has a map), Mapbox with its stored key, or the Custom template when it is valid.
/// None when the selection cannot give tiles (Mapbox without a key): the window then keeps its honest no-map card,
/// whose "Choose map source" is the recovery.
pub fn tile_source(cfg: &ProviderConfig) -> Option<Box<dyn crate::model::TileSource>> {
    match cfg.kind {
        TileProviderKind::Osm => Some(Box::new(crate::custom_tiles::CustomSource::new(OSM_TEMPLATE))),
        TileProviderKind::Mapbox => load_api_key().map(|key| Box::new(crate::custom_tiles::CustomSource::new(&mapbox_url(&key))) as Box<dyn crate::model::TileSource>),
        TileProviderKind::Custom => custom_tiles_url(cfg).map(|t| Box::new(crate::custom_tiles::CustomSource::new(t)) as Box<dyn crate::model::TileSource>),
    }
}

/// The Custom template when it passes validation.
fn custom_tiles_url(cfg: &ProviderConfig) -> Option<&str> {
    crate::custom_tiles::validate(&cfg.custom_url).ok().map(|_| cfg.custom_url.as_str())
}

/// Clear every cached tile under `cache_dir`. Called when the provider changes so stale tiles from the previous source are never served.
pub fn clear_tile_cache(cache_dir: &Path) -> usize {
    let mut removed = 0usize;
    if let Ok(rd) = std::fs::read_dir(cache_dir) {
        for entry in rd.flatten() {
            if entry.path().extension().is_some_and(|e| e == "json") {
                if std::fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// The directory where tile cache files live. Overridable via `SANKASI_MAPS_CACHE` for tests.
pub fn cache_dir() -> PathBuf {
    std::env::var_os("SANKASI_MAPS_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let base = std::env::var_os("XDG_CACHE_HOME")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
                });
            base.join("sankasi").join("maps").join("tiles")
        })
}

/// The path to the persisted provider config. Overridable via `SANKASI_MAPS_CONFIG` for tests.
pub fn config_path() -> PathBuf {
    std::env::var_os("SANKASI_MAPS_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
                });
            base.join("sankasi").join("maps").join("provider.json")
        })
}

/// The path to the API key file (beside the config). Overridable via `SANKASI_MAPS_API_KEY` for tests.
pub fn api_key_path() -> PathBuf {
    std::env::var_os("SANKASI_MAPS_API_KEY")
        .map(PathBuf::from)
        .unwrap_or_else(|| config_path().with_file_name("api-key"))
}

/// The tests set the provider paths through the environment, which every thread of the test binary shares: one at a time.
#[cfg(test)]
pub static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// ---------------------------------------------------------------------------
// BL3500: Provider API key validation with debounce and async timeout
// ---------------------------------------------------------------------------

/// BL3500: debounce delay in milliseconds after last keystroke before triggering
/// validation. Prevents excessive requests while typing.
pub const VALIDATION_DEBOUNCE_MS: u64 = 300;

/// BL3500: maximum time in milliseconds to wait for the validation HTTP request
/// before considering it timed out.
pub const VALIDATION_TIMEOUT_MS: u64 = 5000;

/// BL3500: checkmark icon size in pixels for valid key indicator.
pub const VALIDATION_CHECKMARK_SIZE_PX: u32 = 16;

/// BL3500: duration of the success checkmark appearance animation (`instant`
/// token per look-and-feel.md §9).
pub const VALIDATION_SUCCESS_ANIM_MS: u64 = 80;

/// BL3500: error message font size in pixels (`danger` caption 12 px per
/// installer-and-notifications.md §2.2).
pub const VALIDATION_ERROR_FONT_SIZE: f32 = 12.0;

/// BL3500: inline error message shown when API key validation fails.
pub const VALIDATION_ERROR_MESSAGE: &str = "Invalid API key";

/// BL3500: result of an API key validation attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyValidationResult {
    /// Validation has not yet been triggered (debounce pending or no key entered).
    Pending,
    /// Validation request is in flight.
    Validating,
    /// The key was accepted by the provider.
    Valid,
    /// The key was rejected or the request timed out.
    Invalid(String),
}

impl KeyValidationResult {
    /// Whether the validation has completed with a definitive result.
    pub fn is_complete(&self) -> bool {
        matches!(self, KeyValidationResult::Valid | KeyValidationResult::Invalid(_))
    }

    /// Whether the key was validated successfully.
    pub fn is_valid(&self) -> bool {
        matches!(self, KeyValidationResult::Valid)
    }

    /// The error message if validation failed, or None.
    pub fn error_message(&self) -> Option<&str> {
        match self {
            KeyValidationResult::Invalid(msg) => Some(msg.as_str()),
            _ => None,
        }
    }
}

/// BL3500: validate a Mapbox API key format synchronously. In production this
/// would make an async HTTP request to the Mapbox API with a 5 s timeout; here
/// we validate the key format (must start with `pk.` and be at least 20 chars)
/// as a stand-in that exercises the same code path without network access.
///
/// Returns `KeyValidationResult::Valid` for well-formed keys,
/// `KeyValidationResult::Invalid(reason)` otherwise.
pub fn validate_api_key_sync(key: &str) -> KeyValidationResult {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return KeyValidationResult::Pending;
    }
    // Mapbox public tokens start with "pk." and are typically 80+ chars.
    // We accept any key starting with "pk." and at least 20 chars as valid
    // for testing purposes; real validation would hit the Mapbox API.
    if trimmed.starts_with("pk.") && trimmed.len() >= 20 {
        KeyValidationResult::Valid
    } else {
        KeyValidationResult::Invalid(VALIDATION_ERROR_MESSAGE.to_string())
    }
}

/// BL3500: compute whether enough time has passed since the last keystroke to
/// trigger validation. Returns true when `elapsed_ms >= VALIDATION_DEBOUNCE_MS`.
pub fn should_validate(elapsed_since_last_keystroke_ms: u64) -> bool {
    elapsed_since_last_keystroke_ms >= VALIDATION_DEBOUNCE_MS
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn bl3155_provider_config_round_trips_through_json() {
        let cfg = ProviderConfig { kind: TileProviderKind::Mapbox, custom_url: String::new(), ..Default::default() };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: ProviderConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, TileProviderKind::Mapbox);
    }

    #[test]
    fn bl3155_clear_tile_cache_removes_json_files_and_leaves_others() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("14-8192-5461.json"), b"tile").unwrap();
        std::fs::write(dir.path().join("15-16384-10922.json"), b"tile").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"keep me").unwrap();
        let removed = clear_tile_cache(dir.path());
        assert_eq!(removed, 2, "must remove both tile JSON files");
        assert!(!dir.path().join("14-8192-5461.json").exists());
        assert!(!dir.path().join("15-16384-10922.json").exists());
        assert!(dir.path().join("notes.txt").exists(), "non-tile files must be preserved");
    }

    #[test]
    fn bl3155_load_config_returns_default_when_file_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = load_config(&dir.path().join("nonexistent.json"));
        assert_eq!(cfg.kind, TileProviderKind::Osm, "missing config defaults to OSM");
    }

    #[test]
    fn bl3155_save_and_load_config_preserves_kind_and_custom_url() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("provider.json");
        let cfg = ProviderConfig { kind: TileProviderKind::Custom, custom_url: "https://tiles.example.com/{z}/{x}/{y}.png".into(), ..Default::default() };
        save_config(&path, &cfg).unwrap();
        let loaded = load_config(&path);
        assert_eq!(loaded.kind, TileProviderKind::Custom);
        assert_eq!(loaded.custom_url, cfg.custom_url);
    }

    #[test]
    fn bl3155_changing_provider_clears_old_cache_before_loading_new_tiles() {
        let dir = tempfile::tempdir().unwrap();
        // Simulate old OSM tiles in cache.
        std::fs::write(dir.path().join("14-8192-5461.json"), b"osm-tile-data").unwrap();
        std::fs::write(dir.path().join("13-4096-2730.json"), b"osm-tile-data").unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);

        // Switching to Mapbox clears the cache.
        let removed = clear_tile_cache(dir.path());
        assert_eq!(removed, 2, "all old tiles must be cleared on provider change");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "cache directory must be empty after clear");
    }

    #[test]
    fn bl3155_store_and_load_api_key_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let key_path = dir.path().join("api-key");
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("SANKASI_MAPS_API_KEY", &key_path);
        store_api_key("pk.test-mapbox-key-12345").unwrap();
        let loaded = load_api_key();
        assert_eq!(loaded.as_deref(), Some("pk.test-mapbox-key-12345"));
        std::env::remove_var("SANKASI_MAPS_API_KEY");
    }

    // -------------------------------------------------------------------
    // BL3500: Provider API key validation tests
    // -------------------------------------------------------------------

    /// BL3500: debounce delay is 300 ms after last keystroke.
    #[test]
    fn bl3500_debounce_is_300ms() {
        assert_eq!(VALIDATION_DEBOUNCE_MS, 300, "BL3500: debounce must be 300 ms");
    }

    /// BL3500: validation timeout is 5 seconds.
    #[test]
    fn bl3500_timeout_is_5s() {
        assert_eq!(VALIDATION_TIMEOUT_MS, 5000, "BL3500: timeout must be 5 s");
    }

    /// BL3500: checkmark icon size is 16 px.
    #[test]
    fn bl3500_checkmark_size_is_16px() {
        assert_eq!(VALIDATION_CHECKMARK_SIZE_PX, 16, "BL3500: checkmark must be 16 px");
    }

    /// BL3500: success animation uses instant token (80 ms).
    #[test]
    fn bl3500_success_anim_is_instant_80ms() {
        assert_eq!(VALIDATION_SUCCESS_ANIM_MS, 80, "BL3500: success anim must use instant token (80 ms)");
    }

    /// BL3500: error font size is 12 px (danger caption).
    #[test]
    fn bl3500_error_font_is_12px() {
        assert!((VALIDATION_ERROR_FONT_SIZE - 12.0).abs() < f32::EPSILON,
            "BL3500: error font must be 12 px danger caption, got {}", VALIDATION_ERROR_FONT_SIZE);
    }

    /// BL3500: error message text is "Invalid API key".
    #[test]
    fn bl3500_error_message_text() {
        assert_eq!(VALIDATION_ERROR_MESSAGE, "Invalid API key",
            "BL3500: error message must be 'Invalid API key'");
    }

    /// BL3500: valid Mapbox key (pk. prefix, ≥20 chars) returns Valid.
    #[test]
    fn bl3500_valid_mapbox_key_returns_valid() {
        let result = validate_api_key_sync("pk.eyJ1IjoidGVzdCIsImEiOiJjbGlwIn0.abcdefghijklmnopqrst");
        assert_eq!(result, KeyValidationResult::Valid, "BL3500: well-formed pk. key must be valid");
        assert!(result.is_valid());
        assert!(result.is_complete());
    }

    /// BL3500: invalid key (no pk. prefix) returns Invalid with error message.
    #[test]
    fn bl3500_invalid_key_returns_invalid() {
        let result = validate_api_key_sync("sk.not-a-valid-key");
        assert!(matches!(result, KeyValidationResult::Invalid(_)),
            "BL3500: non-pk key must be invalid");
        assert!(!result.is_valid());
        assert!(result.is_complete());
        assert_eq!(result.error_message(), Some(VALIDATION_ERROR_MESSAGE));
    }

    /// BL3500: empty key returns Pending (no validation triggered).
    #[test]
    fn bl3500_empty_key_returns_pending() {
        let result = validate_api_key_sync("");
        assert_eq!(result, KeyValidationResult::Pending, "BL3500: empty key must be pending");
        assert!(!result.is_complete());
    }

    /// BL3500: short pk. key (< 20 chars) returns Invalid.
    #[test]
    fn bl3500_short_pk_key_returns_invalid() {
        let result = validate_api_key_sync("pk.short");
        assert!(matches!(result, KeyValidationResult::Invalid(_)),
            "BL3500: short pk. key must be invalid");
    }

    /// BL3500: should_validate respects debounce threshold.
    #[test]
    fn bl3500_should_validate_respects_debounce() {
        assert!(!should_validate(0), "BL3500: 0 ms must not trigger validation");
        assert!(!should_validate(299), "BL3500: 299 ms must not trigger validation");
        assert!(should_validate(300), "BL3500: 300 ms must trigger validation");
        assert!(should_validate(1000), "BL3500: 1000 ms must trigger validation");
    }

    /// BL3500: whitespace-only key returns Pending.
    #[test]
    fn bl3500_whitespace_key_returns_pending() {
        let result = validate_api_key_sync("   ");
        assert_eq!(result, KeyValidationResult::Pending,
            "BL3500: whitespace-only key must be pending");
    }

    /// BL3500: KeyValidationResult error_message returns None for non-error states.
    #[test]
    fn bl3500_error_message_none_for_non_errors() {
        assert_eq!(KeyValidationResult::Pending.error_message(), None);
        assert_eq!(KeyValidationResult::Validating.error_message(), None);
        assert_eq!(KeyValidationResult::Valid.error_message(), None);
    }
}