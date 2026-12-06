//! BL2848: Battery saver mode — activates automatically at 20% or manually
//! via top-bar quick setting. Enables CPU governor powersave, pauses background
//! sync, reduces visual effects (motion disabled, glass blur to 8 px), limits
//! location polling to 15-min intervals. Top-bar shows leaf icon (success token)
//! and "Battery saver on" label. Dismissal toast on manual disable or charge
//! above 30%. All overrides reversible without restart.

use serde::{Deserialize, Serialize};

/// Battery percentage threshold for automatic activation.
pub const AUTO_ACTIVATE_PERCENTAGE: u8 = 20;

/// Battery percentage threshold for automatic deactivation.
pub const AUTO_DEACTIVATE_PERCENTAGE: u8 = 30;

/// Glass blur radius in pixels when battery saver is active.
pub const SAVER_BLUR_RADIUS_PX: u32 = 8;

/// Location polling interval in seconds when battery saver is active (15 min).
pub const SAVER_LOCATION_INTERVAL_SECS: u64 = 900;

/// Toast message shown when battery saver is turned off.
pub const TOAST_DISABLED: &str = "Battery saver turned off";

/// Toast shown when battery saver turns on, by hand or at 20 percent (docs/design/battery-saver-and-misc5.md 1.3).
pub const TOAST_ENABLED: &str = "Battery saver on";

/// Top-bar label when battery saver is active.
pub const TOP_BAR_LABEL: &str = "Battery saver on";

/// The design token for the leaf icon colour.
pub const LEAF_ICON_TOKEN: &str = "success";

/// How battery saver was activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivationReason {
    /// User toggled it on via the top-bar quick setting.
    Manual,
    /// Battery dropped to or below AUTO_ACTIVATE_PERCENTAGE.
    Automatic,
}

/// Tracks which subsystems have been modified by battery saver so they can
/// be reversed when it is disabled.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    /// CPU governor was changed to powersave.
    pub cpu_governor_changed: bool,
    /// Background sync was paused.
    pub sync_paused: bool,
    /// Motion preference was overridden to disabled.
    pub motion_disabled: bool,
    /// Glass blur radius was reduced.
    pub blur_reduced: bool,
    /// Location polling interval was extended.
    pub location_limited: bool,
}

impl Overrides {
    /// Mark all overrides as active.
    pub fn enable_all(&mut self) {
        self.cpu_governor_changed = true;
        self.sync_paused = true;
        self.motion_disabled = true;
        self.blur_reduced = true;
        self.location_limited = true;
    }

    /// Clear all overrides (reversible without restart).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether any override is currently active.
    pub fn any_active(&self) -> bool {
        self.cpu_governor_changed
            || self.sync_paused
            || self.motion_disabled
            || self.blur_reduced
            || self.location_limited
    }
}

/// State machine for battery saver mode.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BatterySaver {
    /// Whether battery saver is currently active.
    pub active: bool,
    /// How it was activated (None when inactive).
    pub reason: Option<ActivationReason>,
    /// Which subsystems have been overridden.
    pub overrides: Overrides,
    /// Pending toast message to display (consumed after showing).
    pub pending_toast: Option<String>,
}

impl Default for BatterySaver {
    fn default() -> Self {
        Self::new()
    }
}

impl BatterySaver {
    /// Create a new battery saver state (inactive).
    pub fn new() -> Self {
        BatterySaver {
            active: false,
            reason: None,
            overrides: Overrides::default(),
            pending_toast: None,
        }
    }

    /// Enable battery saver with the given reason. Applies all overrides.
    pub fn enable(&mut self, reason: ActivationReason) {
        if self.active {
            return;
        }
        self.active = true;
        self.reason = Some(reason);
        self.overrides.enable_all();
    }

    /// Disable battery saver. Clears all overrides and queues the dismissal
    /// toast. Returns true if it was previously active.
    pub fn disable(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.active = false;
        self.reason = None;
        self.overrides.clear();
        self.pending_toast = Some(TOAST_DISABLED.to_string());
        true
    }

    /// Called periodically with the current battery percentage. Automatically
    /// enables at or below 20% and disables above 30%.
    pub fn update_battery_level(&mut self, percentage: u8) {
        if !self.active && percentage <= AUTO_ACTIVATE_PERCENTAGE {
            self.enable(ActivationReason::Automatic);
        } else if self.active && self.reason == Some(ActivationReason::Automatic) && percentage > AUTO_DEACTIVATE_PERCENTAGE {
            // only the saver the battery switched on is switched off by the battery: one the person asked for stays until they say so
            self.disable();
        }
    }

    /// The top bar's quick setting: on is a manual enable (a saver the battery switched on becomes the person's), off disables it.
    pub fn apply_request(&mut self, on: bool) {
        if on {
            if self.active {
                self.reason = Some(ActivationReason::Manual);
            } else {
                self.enable(ActivationReason::Manual);
            }
        } else {
            self.disable();
        }
    }

    /// Take the pending toast message, if any. Consumes it so it is only
    /// returned once.
    pub fn take_toast(&mut self) -> Option<String> {
        self.pending_toast.take()
    }

    /// Whether the top-bar should show the leaf icon and label.
    pub fn show_top_bar_indicator(&self) -> bool {
        self.active
    }
}

// ---------------------------------------------------------------------------
// BL2848 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2848_tests {
    use super::*;

    #[test]
    fn bl2848_starts_inactive() {
        let s = BatterySaver::new();
        assert!(!s.active);
        assert_eq!(s.reason, None);
        assert!(!s.overrides.any_active());
        assert!(s.pending_toast.is_none());
    }

    #[test]
    fn bl2848_manual_enable_activates_all_overrides() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Manual);
        assert!(s.active);
        assert_eq!(s.reason, Some(ActivationReason::Manual));
        assert!(s.overrides.cpu_governor_changed);
        assert!(s.overrides.sync_paused);
        assert!(s.overrides.motion_disabled);
        assert!(s.overrides.blur_reduced);
        assert!(s.overrides.location_limited);
    }

    #[test]
    fn bl2848_disable_clears_overrides_and_queues_toast() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Manual);
        assert!(s.disable());
        assert!(!s.active);
        assert_eq!(s.reason, None);
        assert!(!s.overrides.any_active());
        assert_eq!(s.pending_toast.as_deref(), Some(TOAST_DISABLED));
    }

    #[test]
    fn bl2848_take_toast_consumes_message() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Manual);
        s.disable();
        assert!(s.take_toast().is_some());
        assert!(s.take_toast().is_none(), "toast must be consumed");
    }

    #[test]
    fn bl2848_auto_activate_at_20_percent() {
        let mut s = BatterySaver::new();
        s.update_battery_level(21);
        assert!(!s.active, "must not activate above 20%");
        s.update_battery_level(20);
        assert!(s.active, "BL2848: must auto-activate at 20%");
        assert_eq!(s.reason, Some(ActivationReason::Automatic));
    }

    #[test]
    fn bl2848_auto_deactivate_above_30_percent() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Automatic);
        s.update_battery_level(30);
        assert!(s.active, "must stay active at exactly 30%");
        s.update_battery_level(31);
        assert!(!s.active, "BL2848: must auto-deactivate above 30%");
        assert_eq!(s.pending_toast.as_deref(), Some(TOAST_DISABLED));
    }

    #[test]
    fn bl2848_double_enable_is_idempotent() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Manual);
        s.enable(ActivationReason::Automatic);
        assert_eq!(s.reason, Some(ActivationReason::Manual),
            "second enable must not change reason");
    }

    #[test]
    fn bl2848_disable_when_inactive_returns_false() {
        let mut s = BatterySaver::new();
        assert!(!s.disable());
        assert!(s.pending_toast.is_none());
    }

    #[test]
    fn bl2848_constants_match_spec() {
        assert_eq!(AUTO_ACTIVATE_PERCENTAGE, 20);
        assert_eq!(AUTO_DEACTIVATE_PERCENTAGE, 30);
        assert_eq!(SAVER_BLUR_RADIUS_PX, 8);
        assert_eq!(SAVER_LOCATION_INTERVAL_SECS, 900);
        assert_eq!(TOP_BAR_LABEL, "Battery saver on");
        assert_eq!(LEAF_ICON_TOKEN, "success");
        assert_eq!(TOAST_DISABLED, "Battery saver turned off");
    }

    #[test]
    fn bl2848_show_top_bar_indicator_matches_active_state() {
        let mut s = BatterySaver::new();
        assert!(!s.show_top_bar_indicator());
        s.enable(ActivationReason::Manual);
        assert!(s.show_top_bar_indicator());
        s.disable();
        assert!(!s.show_top_bar_indicator());
    }

    #[test]
    fn bl2848_overrides_enable_all_and_clear() {
        let mut o = Overrides::default();
        assert!(!o.any_active());
        o.enable_all();
        assert!(o.any_active());
        o.clear();
        assert!(!o.any_active());
    }

    #[test]
    fn bl2848_serde_roundtrip() {
        let mut s = BatterySaver::new();
        s.enable(ActivationReason::Automatic);
        let json = serde_json::to_string(&s).unwrap();
        let back: BatterySaver = serde_json::from_str(&json).unwrap();
        assert_eq!(back.active, true);
        assert_eq!(back.reason, Some(ActivationReason::Automatic));
        assert!(back.overrides.motion_disabled);
    }

    #[test]
    fn bl2848_full_lifecycle() {
        let mut s = BatterySaver::new();
        // Battery drops to 19%
        s.update_battery_level(19);
        assert!(s.active);
        assert_eq!(s.reason, Some(ActivationReason::Automatic));
        assert!(s.overrides.motion_disabled);
        assert!(s.overrides.blur_reduced);
        // Charge to 31%
        s.update_battery_level(31);
        assert!(!s.active);
        assert!(!s.overrides.any_active());
        assert_eq!(s.take_toast().as_deref(), Some(TOAST_DISABLED));
    }
}

// ---------------------------------------------------------------------------
// The state the session shares: the compositor owns the saver; the top bar's quick setting, the update checker and the location
// poller read and ask through two small files in `$XDG_RUNTIME_DIR/sankasi/`.
// ---------------------------------------------------------------------------

use std::path::PathBuf;

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp")).join("sankasi")
}

/// A directory used instead of `$XDG_RUNTIME_DIR/sankasi` (tests hand it over by injection: the environment is shared by every thread).
static DIR_OVERRIDE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

pub fn set_dir_override(dir: Option<PathBuf>) {
    *DIR_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

fn dir() -> PathBuf {
    DIR_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(runtime_dir)
}

/// The compositor writes whether the saver is on and why ("manual" or "automatic"); no file: off.
pub fn state_path() -> PathBuf {
    dir().join("battery-saver")
}

/// The top bar writes "on" or "off" here; the compositor takes it (and removes the file).
pub fn request_path() -> PathBuf {
    dir().join("battery-saver.request")
}

pub fn write_state(reason: Option<ActivationReason>) -> std::io::Result<()> {
    let p = state_path();
    match reason {
        Some(r) => {
            std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new("/")))?;
            std::fs::write(&p, if r == ActivationReason::Manual { "manual\n" } else { "automatic\n" })
        }
        None => match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

pub fn read_state() -> Option<ActivationReason> {
    match std::fs::read_to_string(state_path()).ok()?.trim() {
        "manual" => Some(ActivationReason::Manual),
        "automatic" => Some(ActivationReason::Automatic),
        _ => None,
    }
}

/// The quick setting: ask the compositor to turn the saver on or off.
pub fn request(on: bool) -> std::io::Result<()> {
    let p = request_path();
    std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new("/")))?;
    std::fs::write(p, if on { "on\n" } else { "off\n" })
}

/// Take the pending request (the file is removed).
pub fn take_request() -> Option<bool> {
    let p = request_path();
    let t = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    match t.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Background sync (the update checker's periodic check, ...) waits while the saver is on.
pub fn background_sync_paused() -> bool {
    read_state().is_some()
}

/// The interval a location poller uses: its own, or at least 15 minutes while the saver is on.
pub fn location_interval_secs(own: u64) -> u64 {
    if read_state().is_some() { own.max(SAVER_LOCATION_INTERVAL_SECS) } else { own }
}

#[cfg(test)]
mod bl2848_state_tests {
    use super::*;
    use std::sync::Mutex;
    static L: Mutex<()> = Mutex::new(());

    fn with_dir(f: impl FnOnce()) {
        let _g = L.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("sk-energy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        set_dir_override(Some(d.clone()));
        f();
        set_dir_override(None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_state_file_says_on_and_why_and_the_consumers_read_it() {
        with_dir(|| {
            assert!(!background_sync_paused());
            assert_eq!(location_interval_secs(60), 60);
            write_state(Some(ActivationReason::Automatic)).unwrap();
            assert_eq!(read_state(), Some(ActivationReason::Automatic));
            assert!(background_sync_paused(), "sync waits while the saver is on");
            assert_eq!(location_interval_secs(60), 900, "location polling every 15 minutes at the most");
            assert_eq!(location_interval_secs(3600), 3600, "a slower poller keeps its own");
            write_state(None).unwrap();
            assert!(!background_sync_paused());
            write_state(None).unwrap();
        });
    }

    #[test]
    fn a_request_is_taken_once() {
        with_dir(|| {
            assert_eq!(take_request(), None);
            request(true).unwrap();
            assert_eq!(take_request(), Some(true));
            assert_eq!(take_request(), None);
            request(false).unwrap();
            assert_eq!(take_request(), Some(false));
        });
    }

    #[test]
    fn a_saver_the_person_asked_for_is_not_switched_off_by_the_battery() {
        let mut s = BatterySaver::new();
        s.apply_request(true);
        s.update_battery_level(80);
        assert!(s.active, "manual stays on above 30 percent");
        s.apply_request(false);
        assert!(!s.active);
        assert_eq!(s.take_toast().as_deref(), Some(TOAST_DISABLED));
        // the battery's own: on at 20, still on at 25 and 30, off above 30
        s.update_battery_level(20);
        assert_eq!(s.reason, Some(ActivationReason::Automatic));
        s.update_battery_level(30);
        assert!(s.active);
        s.update_battery_level(31);
        assert!(!s.active, "charged above 30 percent: off");
        assert_eq!(s.take_toast().as_deref(), Some(TOAST_DISABLED));
        // asking for it while the battery's is on makes it the person's
        s.update_battery_level(15);
        s.apply_request(true);
        assert_eq!(s.reason, Some(ActivationReason::Manual));
        s.update_battery_level(90);
        assert!(s.active);
    }
}
