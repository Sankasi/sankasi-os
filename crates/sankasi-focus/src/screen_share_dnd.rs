//! BL2783: Auto-enable Do Not Disturb during screen sharing.
//!
//! When screen sharing starts (detected via PipeWire screencast session or
//! privacy.screen indicator activation), Do Not Disturb activates automatically
//! if no other focus mode is active. A toast announces "Do Not Disturb enabled
//! for screen sharing". Ending the share restores the previous focus state.
//!
//! This prevents notification leaks during presentations.

use crate::FocusConfig;

/// Toast message shown when DND is auto-enabled for screen sharing.
pub const SCREEN_SHARE_DND_TOAST: &str = "Do Not Disturb enabled for screen sharing";

/// Tracks whether DND was auto-activated by screen sharing so it can be
/// restored when sharing ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenShareDndState {
    /// Whether screen sharing is currently active.
    pub sharing_active: bool,
    /// Whether DND was auto-activated by this module (not manually by user).
    pub dnd_auto_activated: bool,
    /// The focus mode that was active before screen sharing started (if any).
    pub previous_mode: Option<String>,
}

impl Default for ScreenShareDndState {
    fn default() -> Self {
        Self {
            sharing_active: false,
            dnd_auto_activated: false,
            previous_mode: None,
        }
    }
}

impl ScreenShareDndState {
    /// Create a new default state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Called when screen sharing starts. Returns `Some(toast_message)` if DND
    /// was auto-activated, `None` if another focus mode was already active.
    ///
    /// If no focus mode is active, activates "Do Not Disturb" and records that
    /// it was auto-activated so it can be restored later. If another mode (e.g.
    /// Work) is already active, leaves it unchanged.
    pub fn on_share_start(&mut self, config: &mut FocusConfig) -> Option<&'static str> {
        self.sharing_active = true;

        // Only auto-activate DND if no other focus mode is active.
        if config.active_mode.is_some() {
            // Another mode is active — don't override it.
            self.dnd_auto_activated = false;
            return None;
        }

        // Save previous state (None since no mode was active).
        self.previous_mode = config.active_mode.clone();

        // Activate Do Not Disturb.
        if config.activate("Do Not Disturb").is_ok() {
            self.dnd_auto_activated = true;
            Some(SCREEN_SHARE_DND_TOAST)
        } else {
            // Should never happen since DND is built-in, but handle gracefully.
            self.dnd_auto_activated = false;
            None
        }
    }

    /// Called when screen sharing ends. Restores the previous focus state if
    /// DND was auto-activated by this module. Returns `true` if state was
    /// restored.
    pub fn on_share_end(&mut self, config: &mut FocusConfig) -> bool {
        self.sharing_active = false;

        if !self.dnd_auto_activated {
            // DND wasn't auto-activated by us — nothing to restore.
            return false;
        }

        // Restore previous state.
        match &self.previous_mode {
            Some(mode_name) => {
                let _ = config.activate(mode_name);
            }
            None => {
                config.deactivate();
            }
        }

        self.dnd_auto_activated = false;
        self.previous_mode = None;
        true
    }

    /// Check whether screen sharing is currently active.
    pub fn is_sharing(&self) -> bool {
        self.sharing_active
    }

    /// Check whether DND was auto-activated by screen sharing.
    pub fn is_dnd_auto_activated(&self) -> bool {
        self.dnd_auto_activated
    }
}

// ---------------------------------------------------------------------------
// BL2783 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2783_tests {
    use super::*;

    #[test]
    fn bl2783_share_start_activates_dnd_when_no_mode_active() {
        let mut config = FocusConfig::default();
        let mut state = ScreenShareDndState::new();

        assert!(config.active_mode.is_none(), "BL2783: no mode active initially");

        let toast = state.on_share_start(&mut config);

        assert!(toast.is_some(), "BL2783: must return toast message");
        assert_eq!(toast.unwrap(), SCREEN_SHARE_DND_TOAST);
        assert_eq!(
            config.active_mode.as_deref(),
            Some("Do Not Disturb"),
            "BL2783: DND must be activated"
        );
        assert!(state.is_sharing(), "BL2783: sharing must be marked active");
        assert!(
            state.is_dnd_auto_activated(),
            "BL2783: DND must be marked as auto-activated"
        );
    }

    #[test]
    fn bl2783_share_start_does_not_override_work_mode() {
        let mut config = FocusConfig::default();
        config.activate("Work").unwrap();
        let mut state = ScreenShareDndState::new();

        let toast = state.on_share_start(&mut config);

        assert!(
            toast.is_none(),
            "BL2783: must not show toast when Work mode is active"
        );
        assert_eq!(
            config.active_mode.as_deref(),
            Some("Work"),
            "BL2783: Work mode must remain unchanged"
        );
        assert!(state.is_sharing(), "BL2783: sharing must still be marked active");
        assert!(
            !state.is_dnd_auto_activated(),
            "BL2783: DND must not be marked as auto-activated"
        );
    }

    #[test]
    fn bl2783_share_end_restores_no_mode_after_auto_dnd() {
        let mut config = FocusConfig::default();
        let mut state = ScreenShareDndState::new();

        // Start sharing → DND auto-activated.
        state.on_share_start(&mut config);
        assert_eq!(config.active_mode.as_deref(), Some("Do Not Disturb"));

        // End sharing → DND deactivated, back to no mode.
        let restored = state.on_share_end(&mut config);

        assert!(restored, "BL2783: state must be restored");
        assert!(
            config.active_mode.is_none(),
            "BL2783: no mode must be active after share ends"
        );
        assert!(!state.is_sharing(), "BL2783: sharing must be marked inactive");
        assert!(
            !state.is_dnd_auto_activated(),
            "BL2783: auto-activation flag must be cleared"
        );
    }

    #[test]
    fn bl2783_share_end_does_nothing_when_dnd_not_auto_activated() {
        let mut config = FocusConfig::default();
        config.activate("Work").unwrap();
        let mut state = ScreenShareDndState::new();

        // Start sharing with Work active → no auto-DND.
        state.on_share_start(&mut config);
        assert_eq!(config.active_mode.as_deref(), Some("Work"));

        // End sharing → Work remains.
        let restored = state.on_share_end(&mut config);

        assert!(
            !restored,
            "BL2783: nothing to restore when DND wasn't auto-activated"
        );
        assert_eq!(
            config.active_mode.as_deref(),
            Some("Work"),
            "BL2783: Work mode must remain after share ends"
        );
    }

    #[test]
    fn bl2783_toast_message_is_correct() {
        assert_eq!(
            SCREEN_SHARE_DND_TOAST,
            "Do Not Disturb enabled for screen sharing",
            "BL2783: toast message must match spec"
        );
    }

    #[test]
    fn bl2783_default_state_is_idle() {
        let state = ScreenShareDndState::new();
        assert!(!state.is_sharing());
        assert!(!state.is_dnd_auto_activated());
        assert!(state.previous_mode.is_none());
    }

    #[test]
    fn bl2783_double_share_start_is_idempotent() {
        let mut config = FocusConfig::default();
        let mut state = ScreenShareDndState::new();

        // First start.
        let toast1 = state.on_share_start(&mut config);
        assert!(toast1.is_some());

        // Second start while already sharing — should still work but DND is
        // already active so activate() succeeds again.
        let toast2 = state.on_share_start(&mut config);
        // The second call sees DND is already active (active_mode is Some),
        // so it won't auto-activate again.
        assert!(
            toast2.is_none(),
            "BL2783: second share start must not re-auto-activate since a mode is now active"
        );
        assert_eq!(config.active_mode.as_deref(), Some("Do Not Disturb"));
    }

    #[test]
    fn bl2783_share_end_without_start_is_noop() {
        let mut config = FocusConfig::default();
        let mut state = ScreenShareDndState::new();

        let restored = state.on_share_end(&mut config);

        assert!(!restored, "BL2783: ending without starting must be a no-op");
        assert!(config.active_mode.is_none());
    }
}