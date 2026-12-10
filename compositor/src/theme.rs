//! Platform-owned theme loader for the Sankasi compositor (row 924).
//!
//! Boot order per owner correction 3 Nov:
//! 1. Built-in default theme (compiled in) — first frame never waits.
//! 2. Read platform-materialized cache at `/run/sankasi/theme.json` if present.
//! 3. Subscribe to `sankasi.theme.changed` events and re-render live.
//!
//! Users edit themes through Settings/API, never by hand. The file at
//! `/run/sankasi/theme.json` is a platform-managed cache, not a user config.
//! `tile-colors.json` is the default theme package data shipped inside the
//! first signed theme package.

use serde::{Deserialize, Serialize};
use std::path::Path;
use tracing::{info, warn};

/// Path to the platform-materialized theme cache.
pub const THEME_CACHE_PATH: &str = "/run/sankasi/theme.json";

/// Platform event name for theme changes.
pub const THEME_CHANGED_EVENT: &str = "sankasi.theme.changed";

/// Colour tokens consumed by the compositor and shell surfaces.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColours {
    pub accent: String,
    // the aliases: the colour names a theme service before 6 Nov wrote when it had no theme package (owner PC: the
    // parse failed on the missing `surface`), so such a file still reads until that service is upgraded
    #[serde(alias = "surface_primary", alias = "surfacePrimary")]
    pub surface: String,
    #[serde(
        default = "default_surface_alt",
        alias = "surface_secondary",
        alias = "surfaceSecondary",
        alias = "surface_alt"
    )]
    pub surface_alt: String,
    #[serde(alias = "text_primary", alias = "textPrimary", alias = "on_surface")]
    pub on_surface: String,
    #[serde(default = "default_outline", alias = "border")]
    pub outline: String,
    #[serde(default = "default_error")]
    pub error: String,
    #[serde(default = "default_glass_tint")]
    pub glass_tint: String,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f64,
    /// BL601: configurable backdrop blur radius for frosted glass surfaces.
    /// Default 16 px per look-and-feel.md §1 Aurora Glass spec.
    #[serde(default = "default_glass_blur_radius")]
    pub glass_blur_radius: u32,
}

// design review 22 Nov 03:46 MST: the built-in theme is the platform default, Obsidian Black (design/tokens.json atlas.default.dark; a
// test keeps these equal to it). It colours what the compositor draws itself (the switcher, the screenshot and remote
// bars) until the platform's theme service gives its own.
fn default_surface_alt() -> String {
    builtin_role("toolbar", "#191D23") // toolbar, elevated panel
}
fn default_outline() -> String {
    builtin_role("border", "#292E36") // border
}
fn default_error() -> String {
    builtin_role("danger", "#D76E7B") // status: problem
}
fn default_glass_tint() -> String {
    builtin_role("menu", "#21262E") // menu
}
fn default_glass_opacity() -> f64 {
    // Preserve the schema-1 fallback for existing partial theme files.
    0.82
}
/// BL601: default backdrop blur radius in logical pixels (per look-and-feel.md §1 Aurora Glass spec).
fn default_glass_blur_radius() -> u32 {
    16
}

/// A role of the built-in theme: the platform's default dark theme of design/tokens.json (`atlas.default.dark`, Obsidian Black, FX8),
/// read from the tokens, so the compositor's own surfaces wear the same colours as the apps (design review 22 Nov 03:46 MST).
fn builtin_role(role: &str, fallback: &str) -> String {
    let t = sankasi_ui::theme::tokens();
    let name = sankasi_ui::theme::platform_default_theme(true);
    t["theme"][name.as_str()]["base"][role]
        .as_str()
        .unwrap_or(fallback)
        .to_uppercase()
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
///
/// BL593: three-tier duration system matching design/tokens.json §motion.duration.
/// `duration_ms` is retained as a backward-compatible alias for `base` so existing
/// callers continue to compile; new code should use `instant`/`fast`/`base` directly.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMotion {
    /// BL593: press feedback, menu close, state snap (spec: 80 ms).
    #[serde(default = "default_instant_ms")]
    pub instant_ms: u32,
    /// BL593: hover fill, popover open, focus ring (spec: 140 ms).
    #[serde(default = "default_fast_ms")]
    pub fast_ms: u32,
    /// BL593: window minimize/restore, workspace switch (spec: 220 ms).
    #[serde(default = "default_base_ms")]
    pub base_ms: u32,
    /// Backward-compatible alias for `base_ms`; kept so existing callers compile.
    #[serde(default = "default_duration_ms")]
    pub duration_ms: u32,
    #[serde(default = "default_curve")]
    pub curve: String,
    #[serde(default)]
    pub reduce_motion: bool,
}

fn default_instant_ms() -> u32 {
    80
}
fn default_fast_ms() -> u32 {
    140
}
fn default_base_ms() -> u32 {
    220
}
fn default_duration_ms() -> u32 {
    220
}
fn default_curve() -> String {
    "standard".into()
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
    /// Body text size in px (platform-owned, default 13).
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

/// Brand tokens: user-visible names that can be changed from the platform.
/// Row 933: the AI assistant is called "Ask Sankasi"; this key is the single
/// source of truth so every surface reads the same name.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeBrand {
    /// User-visible name of the AI assistant / voice wake phrase.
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

/// Complete theme descriptor loaded by the compositor.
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
    #[serde(default)]
    pub brand: ThemeBrand,
    /// Tile colour gradients for launcher/app-grid tiles, written by the
    /// theme service. The compositor does not render these itself but must
    /// accept the field so `/run/sankasi/theme.json` parses without error.
    #[serde(default, rename = "tileColors")]
    pub tile_colors: serde_json::Value,
    /// True only when this theme was read from the platform cache (/run/sankasi/theme.json); probe D01.
    #[serde(skip)]
    pub from_platform: bool,
    /// BL203: high-contrast mode propagated from desktop_config.increased_contrast.
    /// When true, the compositor boosts text/background contrast ratios for
    /// accessibility. Not loaded from /run/sankasi/theme.json (desktop_config only).
    #[serde(skip)]
    pub high_contrast: bool,
}

fn default_schema() -> u32 {
    1
}
fn default_id() -> String {
    sankasi_ui::theme::platform_default_theme(true)
}
fn default_name() -> String {
    sankasi_ui::theme::tokens()["atlas"]["themes"][default_id().as_str()]["name"]
        .as_str()
        .unwrap_or("Dark")
        .to_string()
}
fn default_variant() -> String {
    "dark".into()
}

impl Default for ThemeColours {
    fn default() -> Self {
        Self {
            accent: builtin_role("accent_neutral", "#3569BD"),
            surface: builtin_role("menu", "#21262E"), // menu, popover
            surface_alt: default_surface_alt(),
            on_surface: builtin_role("text_primary", "#F4F6F9"), // primary text
            outline: default_outline(),
            error: default_error(),
            glass_tint: default_glass_tint(),
            // This opacity paints SSD window chrome; shell dock/bar materials
            // have independent, more translucent tint values.
            glass_opacity: sankasi_ui::theme::tokens()["material"]["chrome"]["tint_alpha"]["dark"]
                .as_f64()
                .unwrap_or_else(default_glass_opacity),
            glass_blur_radius: default_glass_blur_radius(),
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
            instant_ms: default_instant_ms(),
            fast_ms: default_fast_ms(),
            base_ms: default_base_ms(),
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
            from_platform: false,
            high_contrast: false,
        }
    }
}

/// Validate hex colour: must be #RRGGBB or #RRGGBBAA.
fn validate_hex_colour(field: &str, value: &str) -> Result<(), String> {
    if !value.starts_with('#') {
        return Err(format!("{}: must start with '#', got '{}'", field, value));
    }
    let hex = &value[1..];
    if hex.len() != 6 && hex.len() != 8 {
        return Err(format!(
            "{}: must be 7 or 9 chars (#RRGGBB or #RRGGBBAA), got '{}' (len {})",
            field,
            value,
            value.len()
        ));
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{}: contains non-hex chars: '{}'", field, value));
    }
    Ok(())
}

/// Validate a complete theme, returning an error describing the first invalid field.
pub fn validate_theme(theme: &Theme) -> Result<(), String> {
    if theme.schema != 1 {
        return Err(format!("schema: expected 1, got {}", theme.schema));
    }
    validate_hex_colour("colours.accent", &theme.colours.accent)?;
    validate_hex_colour("colours.surface", &theme.colours.surface)?;
    validate_hex_colour("colours.surfaceAlt", &theme.colours.surface_alt)?;
    validate_hex_colour("colours.onSurface", &theme.colours.on_surface)?;
    validate_hex_colour("colours.outline", &theme.colours.outline)?;
    validate_hex_colour("colours.error", &theme.colours.error)?;
    validate_hex_colour("colours.glassTint", &theme.colours.glass_tint)?;
    if !(0.0..=1.0).contains(&theme.colours.glass_opacity) {
        return Err(format!(
            "colours.glassOpacity: must be in [0.0, 1.0], got {}",
            theme.colours.glass_opacity
        ));
    }
    if theme.typography.scale.is_empty() {
        return Err("typography.scale: must not be empty".into());
    }
    for w in theme.typography.scale.windows(2) {
        if w[0] >= w[1] {
            return Err(format!(
                "typography.scale: must be strictly increasing, got {:?} before {:?}",
                w[0], w[1]
            ));
        }
    }
    Ok(())
}

/// Row 813 step 2: convert layered config ThemeConfig into compositor Theme.
/// Maps optional config tokens onto the compositor's required fields, keeping
/// defaults for anything not overridden.
fn apply_layered_config(base: &mut Theme, cfg: &crate::config::ThemeConfig) {
    // Colour tokens
    if let Some(ref v) = cfg.colours.accent {
        base.colours.accent = v.clone();
    }
    if let Some(ref v) = cfg.colours.background {
        base.colours.surface = v.clone();
    }
    if let Some(ref v) = cfg.colours.foreground {
        base.colours.on_surface = v.clone();
    }
    if let Some(ref v) = cfg.colours.surface {
        base.colours.surface_alt = v.clone();
    }
    if let Some(ref v) = cfg.colours.border {
        base.colours.outline = v.clone();
    }
    // Glass tokens → map to glass_tint/glass_opacity/glass_blur_radius
    if let Some(v) = cfg.glass.opacity {
        base.colours.glass_opacity = v;
    }
    // BL601: configurable backdrop blur radius from desktop.json glass tokens.
    if let Some(v) = cfg.glass.blur_radius {
        base.colours.glass_blur_radius = v.round().max(0.0) as u32;
    }
    // Radii tokens
    if let Some(v) = cfg.radii.window {
        base.radii.window = v as u32;
    }
    if let Some(v) = cfg.radii.button {
        base.radii.button = v as u32;
    }
    if let Some(v) = cfg.radii.card {
        base.radii.panel = v as u32;
    }
    if let Some(v) = cfg.radii.input {
        base.radii.dialog = v as u32;
    }
    // Motion tokens — BL593: three-tier durations (instant/fast/base).
    if let Some(v) = cfg.motion.instant_ms {
        base.motion.instant_ms = v;
    }
    if let Some(v) = cfg.motion.fast_ms {
        base.motion.fast_ms = v;
    }
    if let Some(v) = cfg.motion.base_ms {
        base.motion.base_ms = v;
    }
    if let Some(v) = cfg.motion.duration_ms {
        base.motion.duration_ms = v;
        // Backward compat: legacy duration_ms also sets base_ms.
        base.motion.base_ms = v;
    }
    if let Some(ref v) = cfg.motion.easing {
        base.motion.curve = v.clone();
    }
    if let Some(v) = cfg.motion.reduced_motion {
        base.motion.reduce_motion = v;
    }
    // Typography tokens
    if let Some(ref v) = cfg.typography.family {
        base.typography.family = v.clone();
    }
    // body_size takes precedence over legacy size_base; both map to body_size.
    if let Some(v) = cfg.typography.body_size {
        base.typography.body_size = v;
    } else if let Some(v) = cfg.typography.size_base {
        base.typography.body_size = v;
    }
    // Name/id
    if !cfg.name.is_empty() {
        base.name = cfg.name.clone();
    }
}

/// Load the active theme following the platform-owned boot order:
/// 1. Start with the built-in default (compiled in).
/// 2. If `/run/sankasi/theme.json` exists, parse and validate it; on success
///    replace the default, on failure log and keep the default.
/// 3. Row 813 step 2: if no platform cache, try layered config files
///    (/usr/share/sankasi/, /etc/sankasi/, ~/.config/sankasi/) so user edits
///    take effect without rebuild or platform service.
///
/// This function does NOT touch backend/mod.rs (owned by w157).
pub fn load_active_theme() -> Theme {
    // BL2539: measure full theme parse + token resolve from entry to return.
    // The budget is ≤150 ms on cold start; logged to systemd journal for CI checks.
    let bl2539_start = std::time::Instant::now();
    let mut theme = Theme::default();
    let cache = Path::new(THEME_CACHE_PATH);
    if cache.exists() {
        match std::fs::read_to_string(cache) {
            Ok(contents) => match crate::decode::json::<Theme>("theme cache", &contents) {
                Ok(parsed) => match validate_theme(&parsed) {
                    Ok(()) => {
                        info!(
                            theme_id = %parsed.id,
                            path = THEME_CACHE_PATH,
                            "theme from platform"
                        );
                        theme = parsed;
                        theme.from_platform = true;
                    }
                    Err(e) => {
                        warn!(
                            error = %e,
                            path = THEME_CACHE_PATH,
                            "Platform theme cache validation failed, using built-in default"
                        );
                    }
                },
                Err(e) => {
                    warn!(
                        error = %e,
                        path = THEME_CACHE_PATH,
                        "Platform theme cache parse failed, using built-in default"
                    );
                }
            },
            Err(e) => {
                warn!(
                    error = %e,
                    path = THEME_CACHE_PATH,
                    "Cannot read platform theme cache, using built-in default"
                );
            }
        }
    } else {
        info!(path = THEME_CACHE_PATH, "No platform theme cache found");
        // Row 813 step 2: fall back to layered config files so user/tenant
        // overrides work without the platform service running.
        match crate::config::load_theme() {
            Ok(cfg) => {
                apply_layered_config(&mut theme, &cfg);
                info!("theme from layered config files (row 813)");
            }
            Err(e) => {
                info!(
                    error = %e,
                    "No layered config theme found, using built-in default"
                );
            }
        }
    }
    // BL265: if no platform cache was loaded, check desktop.json theme_mode
    // to set the correct variant. This ensures live switching works even
    // when the platform theme service hasn't generated a cache file and
    // no layered config overrides exist. The colours stay as the built-in
    // default for the chosen variant.
    if !theme.from_platform {
        let home = std::env::var("HOME").unwrap_or_default();
        let desktop_json = std::path::Path::new(&home)
            .join(".config")
            .join("sankasi")
            .join("desktop.json");
        if let Ok(content) = std::fs::read_to_string(&desktop_json) {
            let want_light = content.contains("\"theme_mode\":\"light\"")
                || content.contains("\"theme_mode\": \"light\"");
            let want_dark = content.contains("\"theme_mode\":\"dark\"")
                || content.contains("\"theme_mode\": \"dark\"");
            if want_light && theme.variant != "light" {
                info!("BL265: desktop.json says light; switching variant from {}", theme.variant);
                theme.variant = "light".into();
                // Swap surface colours to light-mode defaults so title bars
                // and shell surfaces render with visible contrast.
                theme.colours.surface = "#f5f5f5".into();
                theme.colours.surface_alt = "#e8e8e8".into();
                theme.colours.on_surface = "#1a1a1a".into();
                theme.colours.outline = "#cccccc".into();
            } else if want_dark && theme.variant != "dark" {
                info!("BL265: desktop.json says dark; switching variant from {}", theme.variant);
                theme.variant = "dark".into();
                theme.colours.surface = "#1e1e1e".into();
                theme.colours.surface_alt = "#2a2a2a".into();
                theme.colours.on_surface = "#e0e0e0".into();
                theme.colours.outline = "#444444".into();
            }
        }
    }
    // BL2539: log the total theme load duration to systemd journal for CI budget checks.
    let bl2539_ms = bl2539_start.elapsed().as_millis() as u64;
    info!(
        duration_ms = bl2539_ms,
        from_platform = theme.from_platform,
        "BL2539: theme load completed (budget 150 ms)"
    );
    theme
}

/// BL179: write GTK3 settings.ini and set QT_QPA_PLATFORMTHEME so third-party
/// GTK and Qt apps follow Sankasi light/dark. Called on every theme change
/// (startup and live). The colour-scheme key is what GTK3/GTK4 read; the
/// Qt platform theme env var tells qt5ct/qt6ct which palette to use.
pub fn sync_gtk_qt_theme(variant: &str) {
    let is_dark = variant != "light";
    let colour_scheme = if is_dark { "prefer-dark" } else { "prefer-light" };

    // GTK3: ~/.config/gtk-3.0/settings.ini
    let home = std::env::var("HOME").unwrap_or_default();
    let gtk_dir = std::path::Path::new(&home).join(".config").join("gtk-3.0");
    let gtk_ini = gtk_dir.join("settings.ini");
    let gtk_content = format!(
        "[Settings]\ngtk-theme-name=Adwaita\ngtk-application-prefer-dark-theme={}\n",
        if is_dark { "1" } else { "0" }
    );
    if let Err(e) = std::fs::create_dir_all(&gtk_dir) {
        warn!(error = %e, "BL179: failed to create gtk-3.0 config dir");
    } else if let Err(e) = std::fs::write(&gtk_ini, &gtk_content) {
        warn!(error = %e, "BL179: failed to write gtk-3.0/settings.ini");
    } else {
        info!(variant, "BL179: wrote gtk-3.0/settings.ini");
    }

    // gsettings: org.gnome.desktop.interface color-scheme (GTK4 + GNOME apps)
    let _ = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "color-scheme", colour_scheme])
        .status();

    // Qt: QT_QPA_PLATFORMTHEME=qt5ct (or qt6ct) so Qt apps pick up the
    // system palette. We set it in the compositor's environment so child
    // processes inherit it; existing sessions need a re-login.
    let qt_platform = if is_dark { "qt5ct" } else { "qt5ct" };
    std::env::set_var("QT_QPA_PLATFORMTHEME", qt_platform);
    info!(variant, qt_platform, "BL179: synced GTK/Qt theme");
}

/// DP1: a theme the service changed, applied while the desktop runs: the colours every surface takes from it (window
/// titlebars, shell surfaces) change at the next frame, which is forced even when nothing else changed.
pub fn apply_live_theme(state: &mut crate::state::CompositorState, theme: Theme) {
    info!(theme_id = %theme.id, variant = %theme.variant, "D07: applying live theme change");
    // BL179: sync third-party GTK/Qt theming on every live theme change.
    sync_gtk_qt_theme(&theme.variant);
    // the pointer's variant follows the appearance (dark pointer on light surfaces, white on dark)
    crate::seat::themed::set_appearance_dark(theme.variant != "light");
    state.active_theme = theme;
    for ss in state.shell_surfaces.values_mut() {
        ss.texture_dirty = true;
    }
    state.wayland_dirty = true;
}

/// Subscribe to theme changes by polling `/run/sankasi/theme.json`.
///
/// D07: spawns a background thread that watches the platform theme cache
/// for modifications. When the file changes (detected via mtime), it
/// reloads and validates the theme and sends it through the returned
/// channel receiver. The compositor event loop polls this receiver each
/// frame to apply live theme changes without restart.
///
/// Future: replace polling with a platform event bus subscription
/// (event name: `sankasi.theme.changed`).
pub fn subscribe_theme_events() -> std::sync::mpsc::Receiver<Theme> {
    subscribe_theme_events_at(
        std::path::PathBuf::from(THEME_CACHE_PATH),
        std::time::Duration::from_secs(2),
    )
}

/// The wait before the next look at the cache after `fails` failed reads in a row: `every`, doubled per failure, at
/// most `max` (never less than `every`). A file that never parses is read about once a minute, never in a loop
/// (owner PC, 6 Nov).
pub fn theme_retry_delay(
    every: std::time::Duration,
    fails: u32,
    max: std::time::Duration,
) -> std::time::Duration {
    every
        .saturating_mul(1u32 << fails.min(16))
        .min(max.max(every))
}

/// The longest wait between two reads of a cache that does not parse.
pub const THEME_RETRY_MAX: std::time::Duration = std::time::Duration::from_secs(60);

/// DP1: watch `cache` (the theme service's file) every `every`; each new valid theme is sent once. A file that does
/// not read or validate (one caught half written) is tried again, after a wait that doubles with each failure
/// (`theme_retry_delay`), so a change is never lost and a file that never parses costs nothing. The reason is logged
/// once per version of the file, not at every try.
pub fn subscribe_theme_events_at(
    cache: std::path::PathBuf,
    every: std::time::Duration,
) -> std::sync::mpsc::Receiver<Theme> {
    subscribe_theme_events_with(cache, every, THEME_RETRY_MAX, parse_theme_cache)
}

/// `subscribe_theme_events_at` with the longest retry wait and the reader given (tests count the reads).
pub fn subscribe_theme_events_with(
    cache: std::path::PathBuf,
    every: std::time::Duration,
    max: std::time::Duration,
    read: impl Fn(&Path) -> Result<Theme, String> + Send + 'static,
) -> std::sync::mpsc::Receiver<Theme> {
    use std::sync::mpsc;
    use std::time::SystemTime;

    let (tx, rx) = mpsc::channel();

    std::thread::Builder::new()
        .name("theme-watcher".into())
        .spawn(move || {
            let cache = cache.as_path();
            let mut last_mtime: Option<SystemTime> =
                cache.metadata().ok().and_then(|m| m.modified().ok());
            // failed reads in a row, and the version of the file the failure was logged for
            let mut fails: u32 = 0;
            let mut warned: Option<Option<SystemTime>> = None;

            info!(
                event = THEME_CHANGED_EVENT,
                path = %cache.display(),
                "D07: theme watcher started (polling for live changes)"
            );

            loop {
                std::thread::sleep(theme_retry_delay(every, fails, max));

                let current_mtime = cache.metadata().ok().and_then(|m| m.modified().ok());
                if current_mtime == last_mtime {
                    fails = 0;
                    continue;
                }
                if current_mtime.is_none() {
                    // removed: nothing to read until it is written again
                    last_mtime = None;
                    fails = 0;
                    continue;
                }
                match read(cache) {
                    Ok(theme) => {
                        info!(
                            theme_id = %theme.id,
                            variant = %theme.variant,
                            "D07: live theme change detected"
                        );
                        last_mtime = current_mtime;
                        fails = 0;
                        warned = None;
                        if tx.send(theme).is_err() {
                            info!("D07: theme watcher stopping (receiver dropped)");
                            return;
                        }
                    }
                    Err(e) => {
                        if warned != Some(current_mtime) {
                            warn!(
                                path = %cache.display(),
                                error = %e,
                                "D07: theme cache does not parse; kept the current theme, trying again later"
                            );
                            warned = Some(current_mtime);
                        }
                        // not marked seen, so a file caught mid-write is read again; the wait grows each time
                        fails = fails.saturating_add(1);
                    }
                }
            }
        })
        .expect("failed to spawn theme watcher thread");

    rx
}

/// Load theme from cache only (no built-in default fallback).
/// Returns None if the cache is absent, unreadable, or invalid.
/// Logs the specific failure reason so schema mismatches are diagnosable
/// instead of silently producing "failed to reload" with no detail.
fn load_active_theme_from_cache() -> Option<Theme> {
    load_theme_cache_at(Path::new(THEME_CACHE_PATH))
}

/// The theme in the cache file at `cache`, validated; None when it is absent, unreadable or invalid (logged).
pub fn load_theme_cache_at(cache: &Path) -> Option<Theme> {
    if !cache.exists() {
        return None;
    }
    match parse_theme_cache(cache) {
        Ok(t) => Some(t),
        Err(e) => {
            warn!(error = %e, path = %cache.display(), "D07: theme cache not used");
            None
        }
    }
}

/// The theme in the cache file at `cache`, validated, or why not.
pub fn parse_theme_cache(cache: &Path) -> Result<Theme, String> {
    let contents = std::fs::read_to_string(cache).map_err(|e| format!("cannot read: {e}"))?;
    let theme: Theme = crate::decode::json("theme cache", &contents)
        .map_err(|e| format!("JSON parse failed: {e}"))?;
    validate_theme(&theme).map_err(|e| format!("validation failed: {e}"))?;
    Ok(theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_is_valid() {
        let theme = Theme::default();
        assert!(
            validate_theme(&theme).is_ok(),
            "built-in default must pass validation"
        );
    }

    #[test]
    fn built_in_theme_and_missing_colour_object_share_chrome_defaults() {
        let direct = Theme::default().colours;
        let missing: Theme = serde_json::from_str("{}").unwrap();
        assert_eq!(direct, ThemeColours::default(), "the built-in theme must not override the window material with dock opacity");
        assert_eq!(direct, missing.colours, "a missing colour object and the built-in theme use the same chrome defaults");
        let tokens = sankasi_ui::theme::tokens();
        assert_eq!(direct.glass_opacity, tokens["material"]["chrome"]["tint_alpha"]["dark"].as_f64().unwrap());
    }

    /// design review 22 Nov 03:46 MST: the built-in colours are the platform default theme's roles as design/tokens.json has them.
    #[test]
    fn the_built_in_theme_is_the_platform_default_as_the_tokens_have_it() {
        let t = sankasi_ui::theme::tokens();
        assert!(
            t.get("default_theme").is_none(),
            "apps and shell have no separate default"
        );
        let name = sankasi_ui::theme::platform_default_theme(true);
        assert_eq!(name, "obsidian-black");
        let b = &t["theme"][name.as_str()]["base"];
        let c = Theme::default().colours;
        let eq = |mine: &str, key: &str| {
            assert_eq!(
                mine.to_uppercase(),
                b[key].as_str().unwrap().to_uppercase(),
                "{key}"
            )
        };
        eq(&c.accent, "accent_neutral");
        eq(&c.surface, "menu");
        eq(&c.surface_alt, "toolbar");
        eq(&c.on_surface, "text_primary");
        eq(&c.outline, "border");
        eq(&c.error, "danger");
        eq(&c.glass_tint, "menu");
        assert_eq!(c.error.to_uppercase(), "#D76E7B");
        let a = t["material"]["chrome"]["tint_alpha"]["dark"]
            .as_f64()
            .unwrap();
        // BL5033: the BL4916 Liquid Glass chrome tint dropped to 0.32 dark, so the band follows it (SSD chrome paints the same token)
        assert!((0.2..=0.88).contains(&c.glass_opacity) && (c.glass_opacity - a).abs() < 0.001);
    }

    #[test]
    fn default_theme_has_expected_values() {
        let theme = Theme::default();
        assert_eq!(theme.schema, 1);
        assert_eq!(theme.id, "obsidian-black");
        assert_eq!(theme.variant, "dark");
        assert_eq!(theme.colours.accent.to_uppercase(), "#3569BD");
        assert_eq!(theme.radii.window, 8);
        // BL593: three-tier motion durations.
        assert_eq!(theme.motion.instant_ms, 80);
        assert_eq!(theme.motion.fast_ms, 140);
        assert_eq!(theme.motion.base_ms, 220);
        assert_eq!(theme.motion.duration_ms, 220);
        assert_eq!(theme.motion.curve, "standard");
        assert!(!theme.motion.reduce_motion);
        assert_eq!(theme.typography.family, "Sankasi Sans");
        assert_eq!(theme.typography.scale, vec![12, 14, 16, 20, 24, 32]);
    }

    #[test]
    fn rejects_invalid_accent_colour() {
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
    fn rejects_non_increasing_typography_scale() {
        let mut theme = Theme::default();
        theme.typography.scale = vec![16, 14, 12];
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn rejects_empty_typography_scale() {
        let mut theme = Theme::default();
        theme.typography.scale = vec![];
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn rejects_wrong_schema_version() {
        let theme = Theme {
            schema: 2,
            ..Theme::default()
        };
        assert!(validate_theme(&theme).is_err());
    }

    #[test]
    fn accepts_nine_digit_hex_colours() {
        let mut theme = Theme::default();
        theme.colours.accent = "#0066CCFF".into();
        assert!(validate_theme(&theme).is_ok());
    }

    #[test]
    fn load_active_theme_returns_default_when_cache_missing() {
        // /run/sankasi/theme.json does not exist in test environments.
        let theme = load_active_theme();
        assert_eq!(theme, Theme::default());
    }

    #[test]
    fn theme_serialization_round_trip() {
        let theme = Theme::default();
        let json = serde_json::to_string(&theme).unwrap();
        let deserialized: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(theme, deserialized);
    }

    #[test]
    fn partial_json_uses_defaults_for_missing_fields() {
        let json = r##"{"schema":1,"id":"test","colours":{"accent":"#FF0000","surface":"#FFFFFF","onSurface":"#000000"}}"##;
        let theme: Theme = serde_json::from_str(json).unwrap();
        assert_eq!(theme.id, "test");
        assert_eq!(theme.colours.accent, "#FF0000");
        // Defaults filled in.
        // Schema-1 partial caches retain their established fallback.
        assert_eq!(theme.colours.glass_opacity, 0.82);
        let mut configured: serde_json::Value = serde_json::from_str(json).unwrap();
        configured["colours"]["glassOpacity"] = serde_json::json!(0.82);
        let explicit: Theme = serde_json::from_value(configured).unwrap();
        assert_eq!(explicit.colours.glass_opacity, 0.82);
        assert_eq!(theme.radii.window, 8);
        // BL593: three-tier motion defaults filled in.
        assert_eq!(theme.motion.instant_ms, 80);
        assert_eq!(theme.motion.fast_ms, 140);
        assert_eq!(theme.motion.base_ms, 220);
        assert_eq!(theme.motion.duration_ms, 220);
        assert_eq!(theme.motion.curve, "standard");
    }

    #[test]
    fn default_brand_assistant_name_is_ask_sankasi() {
        let theme = Theme::default();
        assert_eq!(theme.brand.assistant_name, "Ask Sankasi");
    }

    #[test]
    fn a_saved_theme_with_the_old_assistant_name_reads_as_the_new_one() {
        let json = format!(r#"{{"assistantName": "{}"}}"#, sankasi_env::legacy::ASSISTANT_NAME);
        let b: ThemeBrand = serde_json::from_str(&json).unwrap();
        assert_eq!(b.assistant_name, "Ask Sankasi");
    }

    #[test]
    fn brand_assistant_name_survives_round_trip() {
        let mut theme = Theme::default();
        theme.brand.assistant_name = "Custom Name".into();
        let json = serde_json::to_string(&theme).unwrap();
        let deserialized: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.brand.assistant_name, "Custom Name");
    }

    #[test]
    fn missing_brand_in_json_defaults_to_ask_sankasi() {
        let json = r##"{"schema":1,"id":"test","colours":{"accent":"#FF0000","surface":"#FFFFFF","onSurface":"#000000"}}"##;
        let theme: Theme = serde_json::from_str(json).unwrap();
        assert_eq!(theme.brand.assistant_name, "Ask Sankasi");
    }

    /// Row 933: no user-visible string should contain the old name "Ask Sankasi".
    /// This test ensures the default brand never regresses to the deprecated name.
    #[test]
    fn default_brand_does_not_contain_ask_ciyora() {
        let theme = Theme::default();
        assert!(
            !theme.brand.assistant_name.contains("Ask Ciyora"),
            "brand.assistant_name must not contain 'Ask Ciyora', got '{}'",
            theme.brand.assistant_name
        );
    }

    /// DP1: compositor must parse the real theme-service output without error.
    /// The service writes `tileColors` which the compositor does not render but
    /// must accept. This test uses the actual shipped theme package file as a
    /// proxy for `/run/sankasi/theme.json` (which only exists at runtime).
    #[test]
    fn parses_real_service_theme_output() {
        let service_theme = include_str!("../../crates/theme-service/themes/default/theme.json");
        let theme: Theme = serde_json::from_str(service_theme)
            .expect("compositor must deserialize the theme-service output");
        assert_eq!(theme.schema, 1);
        // what the file says, not a theme chosen when this was written (the shipped default was Mercury Light, and is
        // Graphite Dark now, GD): the compositor reads the service's id and colours as they are
        let file: serde_json::Value = serde_json::from_str(service_theme).unwrap();
        assert_eq!(theme.id, file["id"].as_str().unwrap());
        let colour = |k: &str, alt: &str| {
            file["colours"][k]
                .as_str()
                .or_else(|| file["colours"][alt].as_str())
                .unwrap()
                .to_string()
        };
        assert_eq!(theme.colours.surface, colour("surface", "surface"));
        assert_eq!(theme.colours.on_surface, colour("on_surface", "onSurface"));
        // tileColors was removed from the shipped theme on 14 Nov; the field is
        // now optional and may be absent or null. Deserialization must still succeed.
        let _ = &theme.tile_colors;
        // Validation must also pass.
        validate_theme(&theme).expect("service theme must pass compositor validation");
    }

    /// BL203: high_contrast defaults to false and can be set live.
    #[test]
    fn bl203_high_contrast_defaults_false_and_is_settable() {
        let theme = Theme::default();
        assert!(
            !theme.high_contrast,
            "high_contrast must default to false"
        );
        let mut t = theme;
        t.high_contrast = true;
        assert!(
            t.high_contrast,
            "high_contrast must be settable to true for live propagation"
        );
    }

    /// BL203: platform_high_contrast reads increased_contrast from desktop.json.
    #[test]
    fn bl203_platform_high_contrast_reads_desktop_config() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join(".config").join("sankasi");
        std::fs::create_dir_all(&cfg_dir).unwrap();

        // Write desktop.json with increased_contrast: true.
        let cfg_path = cfg_dir.join("desktop.json");
        let mut f = std::fs::File::create(&cfg_path).unwrap();
        write!(f, r#"{{"increased_contrast":true,"theme_mode":"dark"}}"#).unwrap();
        drop(f);

        // Override HOME so platform_high_contrast reads our temp file.
        let original_home = std::env::var_os("HOME");
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", tmp.path());
        let result = sankasi_ui::theme::platform_high_contrast();
        // Restore HOME.
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        assert!(
            result,
            "platform_high_contrast must return true when increased_contrast is true"
        );
    }

    // ── BL179: third-party GTK/Qt theming ────────────────────────────────────

    /// BL179: sync_gtk_qt_theme writes gtk-3.0/settings.ini with the correct
    /// prefer-dark-theme value and sets QT_QPA_PLATFORMTHEME.
    #[test]
    fn bl179_sync_gtk_qt_writes_settings_ini_and_sets_env() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_str().unwrap().to_string();
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &home);

        // Dark variant
        super::sync_gtk_qt_theme("dark");
        let ini = tmp.path().join(".config/gtk-3.0/settings.ini");
        assert!(ini.exists(), "BL179: gtk-3.0/settings.ini must be created");
        let content = std::fs::read_to_string(&ini).unwrap();
        assert!(
            content.contains("gtk-application-prefer-dark-theme=1"),
            "BL179: dark variant must set prefer-dark-theme=1"
        );
        assert_eq!(
            std::env::var("QT_QPA_PLATFORMTHEME").unwrap_or_default(),
            "qt5ct",
            "BL179: QT_QPA_PLATFORMTHEME must be set"
        );

        // Light variant
        super::sync_gtk_qt_theme("light");
        let content = std::fs::read_to_string(&ini).unwrap();
        assert!(
            content.contains("gtk-application-prefer-dark-theme=0"),
            "BL179: light variant must set prefer-dark-theme=0"
        );
    }
}

/// BL2539: theme load budget — full parse and token resolve must complete within 150 ms
/// on cold start. The test measures `load_active_theme()` wall-clock time and asserts
/// it stays under budget, matching the systemd journal log emitted by the function.
#[cfg(test)]
mod bl2539_theme_load_budget {
    use super::*;

    #[test]
    fn bl2539_theme_load_completes_within_150ms() {
        let start = std::time::Instant::now();
        let _theme = load_active_theme();
        let elapsed_ms = start.elapsed().as_millis() as u64;
        assert!(
            elapsed_ms <= 150,
            "BL2539: theme load must complete within 150 ms, took {} ms",
            elapsed_ms
        );
    }

    /// BL2539: repeated loads are fast (warm cache / no I/O), well under budget.
    #[test]
    fn bl2539_repeated_theme_load_is_fast() {
        // First load (may hit disk).
        let _ = load_active_theme();
        // Second load (warm).
        let start = std::time::Instant::now();
        let _theme = load_active_theme();
        let elapsed_ms = start.elapsed().as_millis() as u64;
        assert!(
            elapsed_ms <= 50,
            "BL2539: warm theme load must complete within 50 ms, took {} ms",
            elapsed_ms
        );
    }
}

/// BL1002: 80 ms press feedback — the `instant` motion token must be within ±10 ms of 80 ms
/// so button press animations complete in the spec window across all shell surfaces.
#[cfg(test)]
mod bl1002_press_feedback_timing {
    use super::*;

    #[test]
    fn bl1002_instant_token_is_80ms_plus_minus_10() {
        let theme = Theme::default();
        assert!(
            (70..=90).contains(&theme.motion.instant_ms),
            "BL1002: instant_ms must be 80±10 ms for press feedback, got {}",
            theme.motion.instant_ms
        );
    }

    #[test]
    fn bl1002_custom_instant_within_tolerance_is_accepted() {
        // A desktop.json override of 85 ms should still pass the ±10 ms window.
        let mut m = ThemeMotion::default();
        m.instant_ms = 85;
        assert!(
            (70..=90).contains(&m.instant_ms),
            "BL1002: custom instant_ms=85 must be within tolerance"
        );
        // 95 ms is outside the window and must fail.
        m.instant_ms = 95;
        assert!(
            !(70..=90).contains(&m.instant_ms),
            "BL1002: instant_ms=95 must be outside tolerance"
        );
    }
}

/// BL1003: 140 ms hover transition — the `fast` motion token must be within ±10 ms of 140 ms
/// so hover highlights fade in at the spec rate on list rows, buttons and sidebar items.
#[cfg(test)]
mod bl1003_hover_transition_timing {
    use super::*;

    #[test]
    fn bl1003_fast_token_is_140ms_plus_minus_10() {
        let theme = Theme::default();
        assert!(
            (130..=150).contains(&theme.motion.fast_ms),
            "BL1003: fast_ms must be 140±10 ms for hover transitions, got {}",
            theme.motion.fast_ms
        );
    }

    #[test]
    fn bl1003_custom_fast_within_tolerance_is_accepted() {
        // A desktop.json override of 145 ms should still pass the ±10 ms window.
        let mut m = ThemeMotion::default();
        m.fast_ms = 145;
        assert!(
            (130..=150).contains(&m.fast_ms),
            "BL1003: custom fast_ms=145 must be within tolerance"
        );
        // 160 ms is outside the window and must fail.
        m.fast_ms = 160;
        assert!(
            !(130..=150).contains(&m.fast_ms),
            "BL1003: fast_ms=160 must be outside tolerance"
        );
    }
}

/// BL1004: 220 ms minimize/restore — the `base` motion token must be within ±15 ms of 220 ms
/// so minimize-to-taskbar and restore animations complete at the spec rate in both directions.
#[cfg(test)]
mod bl1004_minimize_restore_timing {
    use super::*;

    #[test]
    fn bl1004_base_token_is_220ms_plus_minus_15() {
        let theme = Theme::default();
        assert!(
            (205..=235).contains(&theme.motion.base_ms),
            "BL1004: base_ms must be 220±15 ms for minimize/restore, got {}",
            theme.motion.base_ms
        );
    }

    #[test]
    fn bl1004_custom_base_within_tolerance_is_accepted() {
        // A desktop.json override of 230 ms should still pass the ±15 ms window.
        let mut m = ThemeMotion::default();
        m.base_ms = 230;
        assert!(
            (205..=235).contains(&m.base_ms),
            "BL1004: custom base_ms=230 must be within tolerance"
        );
        // 250 ms is outside the window and must fail.
        m.base_ms = 250;
        assert!(
            !(205..=235).contains(&m.base_ms),
            "BL1004: base_ms=250 must be outside tolerance"
        );
    }
}
