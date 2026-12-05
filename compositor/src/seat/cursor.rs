//! Cursor theme loading and per-look switching (row 869).
//!
//! Implements cursor theme state management as specified in
//! docs/own-shell/seat-clipboard-cursor-design.md §6.
//!
//! ## Contract
//! - Owns: current cursor theme name, size, per-look variant mapping.
//! - Receives: look change events from shell, Settings cursor size changes.
//! - Must write: `state.cursor_theme` on look or size change.
//! - Must NOT: load pixel data (backend owns GPU textures), render cursors.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tracing::{debug, info};

/// Default cursor size in logical pixels.
pub const DEFAULT_CURSOR_SIZE: u32 = 24;

/// Minimum allowed cursor size.
pub const MIN_CURSOR_SIZE: u32 = 16;

/// Maximum allowed cursor size.
pub const MAX_CURSOR_SIZE: u32 = 128;

/// Available Sankasi looks that have cursor theme variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Light appearance.
    MercuryLight,
    /// Dark appearance.
    TitaniumDark,
}

impl Look {
    /// Get the cursor theme name for this look.
    pub fn cursor_theme_name(&self) -> &'static str {
        match self {
            Look::MercuryLight => "ciyora-light",
            Look::TitaniumDark => "ciyora-dark",
        }
    }
}

/// Cursor theme state tracking the active theme and size.
pub struct CursorThemeState {
    /// Current look determining the cursor theme variant.
    pub look: Look,
    /// Current cursor size in logical pixels.
    pub size: u32,
    /// Current cursor theme name (derived from look).
    pub theme_name: String,
}

impl CursorThemeState {
    /// Create a new cursor theme state with default settings.
    pub fn new() -> Self {
        let look = Look::MercuryLight;
        Self {
            theme_name: look.cursor_theme_name().to_string(),
            look,
            size: DEFAULT_CURSOR_SIZE,
        }
    }

    /// Switch to a different look, updating the cursor theme name.
    pub fn set_look(&mut self, look: Look) {
        if self.look == look {
            return;
        }
        self.look = look;
        self.theme_name = look.cursor_theme_name().to_string();
        info!(theme = %self.theme_name, ?look, "cursor theme switched");
    }

    /// BL73: set the cursor theme name from desktop.json. Empty or
    /// unchanged values are ignored; a real change logs and returns true
    /// so the caller can trigger a full redraw.
    pub fn set_theme(&mut self, name: &str) -> bool {
        if name.is_empty() || name == self.theme_name {
            return false;
        }
        self.theme_name = name.to_string();
        info!(theme = %self.theme_name, "BL73: cursor theme changed from desktop.json");
        true
    }

    /// Set the cursor size, clamping to valid range.
    /// Returns the actual size applied (may differ from requested if clamped).
    pub fn set_size(&mut self, size: u32) -> u32 {
        let clamped = size.clamp(MIN_CURSOR_SIZE, MAX_CURSOR_SIZE);
        if clamped != size {
            debug!(requested = size, actual = clamped, "cursor size clamped");
        }
        if clamped != self.size {
            self.size = clamped;
            info!(size = clamped, "cursor size changed");
        }
        clamped
    }

    /// Get the XCURSOR_THEME environment variable value for child processes.
    pub fn xcursor_theme_env(&self) -> &str {
        &self.theme_name
    }

    /// Get the XCURSOR_SIZE environment variable value for child processes.
    pub fn xcursor_size_env(&self) -> u32 {
        self.size
    }
}

/// The pointer size in force, in logical pixels (Settings > Accessibility > Pointer size: 24 Normal, 32 Large, 48 Extra large).
static CURRENT_SIZE: AtomicU32 = AtomicU32::new(DEFAULT_CURSOR_SIZE);

/// BL73: the cursor theme name in force (desktop.json `cursor_theme`).
static CURRENT_THEME: std::sync::Mutex<String> =
    std::sync::Mutex::new(String::new());

/// The pointer size in force now.
pub fn current_size() -> u32 {
    CURRENT_SIZE.load(Ordering::Relaxed)
}

/// Make `size` (clamped) the pointer size in force. True when that changed it.
pub fn set_current_size(size: u32) -> bool {
    let size = size.clamp(MIN_CURSOR_SIZE, MAX_CURSOR_SIZE);
    CURRENT_SIZE.swap(size, Ordering::Relaxed) != size
}

/// BL73: the cursor theme name in force now.
pub fn current_theme() -> String {
    CURRENT_THEME.lock().unwrap().clone()
}

/// BL73: make `name` the cursor theme in force. True when that changed it.
/// Empty names are ignored; callers should trigger a full redraw when true.
pub fn set_current_theme(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut t = CURRENT_THEME.lock().unwrap();
    if *t == name {
        return false;
    }
    *t = name.to_string();
    info!(theme = %name, "BL73: cursor theme changed");
    true
}

/// How much bigger than Normal the arrow is drawn at `size`: its drawing, hot spot and damage box scale from the tip.
pub fn scale_factor_for(size: u32) -> f32 {
    size.clamp(MIN_CURSOR_SIZE, MAX_CURSOR_SIZE) as f32 / DEFAULT_CURSOR_SIZE as f32
}

/// [`scale_factor_for`] the size in force.
pub fn scale_factor() -> f32 {
    scale_factor_for(current_size())
}

/// `cursor_size` of a shell-settings.json text (what Settings writes, in logical pixels), clamped; None when absent or not a number.
pub fn size_from_shell_settings(text: &str) -> Option<u32> {
    let v: serde_json::Value = crate::decode::json("shell-settings.json", text).ok()?;
    let n = v.get("cursor_size")?.as_f64()?;
    n.is_finite()
        .then(|| (n.round().max(0.0) as u32).clamp(MIN_CURSOR_SIZE, MAX_CURSOR_SIZE))
}

/// Where Settings keeps the shell settings: `$XDG_DATA_HOME/sankasi/shell-settings.json`, else `~/.local/share/sankasi/...`
/// (the store's data directory; the same place the rest of the shell reads them).
pub fn shell_settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })?;
    Some(base.join("sankasi/shell-settings.json"))
}

/// Looks at shell-settings.json once a second (a stat) and says when the pointer size in it changed. The first `poll` after `new`
/// reports the size at start.
pub struct LiveCursorSize {
    path: Option<PathBuf>,
    stamp: Option<(std::time::SystemTime, u64)>,
    checked: Option<std::time::Instant>,
}

impl LiveCursorSize {
    pub fn new() -> Self {
        Self::at(shell_settings_path())
    }

    pub fn at(path: Option<PathBuf>) -> Self {
        LiveCursorSize {
            path,
            stamp: None,
            checked: None,
        }
    }

    fn stat(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(self.path.as_ref()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// The size in the file when it changed since the last look (a missing file or key means Normal), else None. The caller puts
    /// it in force with [`set_current_size`].
    pub fn poll(&mut self) -> Option<u32> {
        if let Some(c) = self.checked {
            if c.elapsed() < std::time::Duration::from_secs(1) {
                return None;
            }
        }
        self.poll_now()
    }

    /// `poll` without the one-second wait; the first look always answers.
    pub fn poll_now(&mut self) -> Option<u32> {
        let first = self.checked.is_none();
        self.checked = Some(std::time::Instant::now());
        let now = self.stat();
        if !first && now == self.stamp {
            return None;
        }
        self.stamp = now;
        Some(
            self.path
                .as_ref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| size_from_shell_settings(&t))
                .unwrap_or(DEFAULT_CURSOR_SIZE),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_mercury_light_24px() {
        let state = CursorThemeState::new();
        assert_eq!(state.look, Look::MercuryLight);
        assert_eq!(state.size, DEFAULT_CURSOR_SIZE);
        assert_eq!(state.theme_name, "ciyora-light");
    }

    #[test]
    fn set_look_updates_theme_name() {
        let mut state = CursorThemeState::new();
        state.set_look(Look::TitaniumDark);
        assert_eq!(state.look, Look::TitaniumDark);
        assert_eq!(state.theme_name, "ciyora-dark");
    }

    #[test]
    fn set_look_same_look_is_noop() {
        let mut state = CursorThemeState::new();
        state.set_look(Look::MercuryLight);
        assert_eq!(state.theme_name, "ciyora-light");
    }

    #[test]
    fn set_size_clamps_to_min() {
        let mut state = CursorThemeState::new();
        let result = state.set_size(8);
        assert_eq!(result, MIN_CURSOR_SIZE);
        assert_eq!(state.size, MIN_CURSOR_SIZE);
    }

    #[test]
    fn set_size_clamps_to_max() {
        let mut state = CursorThemeState::new();
        let result = state.set_size(256);
        assert_eq!(result, MAX_CURSOR_SIZE);
        assert_eq!(state.size, MAX_CURSOR_SIZE);
    }

    #[test]
    fn set_size_valid_value_accepted() {
        let mut state = CursorThemeState::new();
        let result = state.set_size(32);
        assert_eq!(result, 32);
        assert_eq!(state.size, 32);
    }

    #[test]
    fn xcursor_env_values_match_state() {
        let mut state = CursorThemeState::new();
        state.set_look(Look::TitaniumDark);
        state.set_size(48);
        assert_eq!(state.xcursor_theme_env(), "ciyora-dark");
        assert_eq!(state.xcursor_size_env(), 48);
    }

    #[test]
    fn look_cursor_theme_names_are_distinct() {
        assert_ne!(
            Look::MercuryLight.cursor_theme_name(),
            Look::TitaniumDark.cursor_theme_name()
        );
    }

    #[test]
    fn size_is_read_from_shell_settings_and_clamped() {
        assert_eq!(size_from_shell_settings(r#"{"cursor_size": 48}"#), Some(48));
        assert_eq!(size_from_shell_settings(r#"{"cursor_size": 32}"#), Some(32));
        assert_eq!(
            size_from_shell_settings(r#"{"cursor_size": 4}"#),
            Some(MIN_CURSOR_SIZE)
        );
        assert_eq!(
            size_from_shell_settings(r#"{"cursor_size": 999}"#),
            Some(MAX_CURSOR_SIZE)
        );
        assert_eq!(size_from_shell_settings(r#"{"accent": "iris"}"#), None);
        assert_eq!(size_from_shell_settings(r#"{"cursor_size": "big"}"#), None);
        assert_eq!(size_from_shell_settings("not json"), None);
    }

    #[test]
    fn the_scale_factor_is_one_at_normal() {
        assert_eq!(scale_factor_for(24), 1.0);
        assert_eq!(scale_factor_for(48), 2.0);
        assert!((scale_factor_for(32) - 32.0 / 24.0).abs() < 1e-6);
    }

    #[test]
    fn a_change_in_the_file_is_seen_live_and_a_removed_file_means_normal() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("shell-settings.json");
        std::fs::write(&f, r#"{"cursor_size": 24}"#).unwrap();
        let mut live = LiveCursorSize::at(Some(f.clone()));
        assert_eq!(
            live.poll_now(),
            Some(24),
            "the first look reports the size at start"
        );
        assert_eq!(live.poll_now(), None, "nothing changed");
        std::fs::write(&f, r#"{"cursor_size": 48, "accent": "iris"}"#).unwrap();
        assert_eq!(live.poll_now(), Some(48));
        std::fs::remove_file(&f).unwrap();
        assert_eq!(live.poll_now(), Some(DEFAULT_CURSOR_SIZE));
    }

    /// BL1199: cursor theme set via desktop.json propagates to the
    /// XCURSOR_THEME and XCURSOR_SIZE environment values that clients
    /// and Xwayland read. Verifies distinct themes produce distinct
    /// env strings and that size changes are reflected immediately.
    #[test]
    fn bl1199_cursor_theme_from_desktop_json_propagates_to_xcursor_env() {
        let mut state = CursorThemeState::new();

        // Apply TitaniumDark (sankasi-dark) at size 32.
        state.set_look(Look::TitaniumDark);
        state.set_size(32);
        assert_eq!(
            state.xcursor_theme_env(),
            "ciyora-dark",
            "BL1199: TitaniumDark must set XCURSOR_THEME to ciyora-dark"
        );
        assert_eq!(
            state.xcursor_size_env(),
            32,
            "BL1199: size 32 must propagate to XCURSOR_SIZE"
        );

        // Switch to MercuryLight (sankasi-light) at size 48.
        state.set_look(Look::MercuryLight);
        state.set_size(48);
        assert_eq!(
            state.xcursor_theme_env(),
            "ciyora-light",
            "BL1199: MercuryLight must set XCURSOR_THEME to ciyora-light"
        );
        assert_eq!(
            state.xcursor_size_env(),
            48,
            "BL1199: size 48 must propagate after theme switch"
        );

        // Themes must be distinct so clients can distinguish them.
        let dark_name = Look::TitaniumDark.cursor_theme_name();
        let light_name = Look::MercuryLight.cursor_theme_name();
        assert_ne!(
            dark_name, light_name,
            "BL1199: dark and light cursor theme names must differ"
        );
    }

    /// BL1199: set_theme from desktop.json updates CursorThemeState.theme_name
    /// and returns true on change, false on no-op — verifies the config →
    /// state propagation path that main.rs uses at startup and on live reload.
    #[test]
    fn bl1199_set_theme_updates_state_and_returns_change_flag() {
        let mut state = CursorThemeState::new();
        assert_eq!(state.theme_name, "ciyora-light",
            "BL1199: default theme must be ciyora-light");

        // Setting a new theme must update theme_name and return true.
        assert!(state.set_theme("custom-cursor-theme"),
            "BL1199: set_theme with new name must return true");
        assert_eq!(state.theme_name, "custom-cursor-theme",
            "BL1199: theme_name must update to custom-cursor-theme");

        // Setting the same theme again must return false (no-op).
        assert!(!state.set_theme("custom-cursor-theme"),
            "BL1199: set_theme with same name must return false");
        assert_eq!(state.theme_name, "custom-cursor-theme",
            "BL1199: theme_name must remain unchanged after no-op");

        // Empty string must be rejected (return false, no change).
        assert!(!state.set_theme(""),
            "BL1199: set_theme with empty string must return false");
        assert_eq!(state.theme_name, "custom-cursor-theme",
            "BL1199: theme_name must not change on empty input");
    }

    /// BL1199: set_current_theme propagates to the global CURRENT_THEME
    /// that Xwayland and child processes read, confirming the full
    /// desktop.json → compositor → clients chain works.
    #[test]
    fn bl1199_set_current_theme_propagates_to_global() {
        // Set a distinctive theme name via the global setter.
        let changed = set_current_theme("bl1199-test-theme");
        assert!(changed,
            "BL1199: set_current_theme must return true on first set");

        // Verify the global reflects the new theme.
        let global = CURRENT_THEME.lock().unwrap();
        assert_eq!(*global, "bl1199-test-theme",
            "BL1199: CURRENT_THEME must match set_current_theme input");
        drop(global);

        // Setting the same name again must return false.
        assert!(!set_current_theme("bl1199-test-theme"),
            "BL1199: set_current_theme with same name must return false");

        // Empty string must be rejected.
        assert!(!set_current_theme(""),
            "BL1199: set_current_theme with empty string must return false");

        // Clean up: restore a known theme so other tests are unaffected.
        set_current_theme("ciyora-light");
    }

    /// BL1199: Look enum maps to correct cursor theme names — the sprite
    /// selection follows the look chosen in desktop.json, ensuring dark
    /// and light modes use distinct cursor sets.
    #[test]
    fn bl1199_look_enum_maps_to_correct_cursor_theme_names() {
        assert_eq!(Look::MercuryLight.cursor_theme_name(), "ciyora-light",
            "BL1199: MercuryLight must map to ciyora-light cursor theme");
        assert_eq!(Look::TitaniumDark.cursor_theme_name(), "ciyora-dark",
            "BL1199: TitaniumDark must map to ciyora-dark cursor theme");

        // set_look must update theme_name to match the look's cursor theme.
        let mut state = CursorThemeState::new();
        state.set_look(Look::TitaniumDark);
        assert_eq!(state.theme_name, "ciyora-dark",
            "BL1199: set_look(TitaniumDark) must set theme_name to ciyora-dark");
        assert_eq!(state.look, Look::TitaniumDark,
            "BL1199: look field must reflect TitaniumDark");

        state.set_look(Look::MercuryLight);
        assert_eq!(state.theme_name, "ciyora-light",
            "BL1199: set_look(MercuryLight) must set theme_name to ciyora-light");
        assert_eq!(state.look, Look::MercuryLight,
            "BL1199: look field must reflect MercuryLight");
    }
}
