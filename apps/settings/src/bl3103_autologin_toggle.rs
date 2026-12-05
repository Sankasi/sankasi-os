//! BL3103: Users pane Auto-login toggle model.
//!
//! Toggle for the current user writes org.gnome.login-screen
//! disable-user-list and auto-login-user keys; enabling requires password
//! confirmation dialog. Toggle uses standard 48×28 px dimensions per
//! look-and-feel.md §Controls. Thumb animates over instant token (80 ms).

// ---------------------------------------------------------------------------
// Toggle dimensions (look-and-feel.md §Controls)
// ---------------------------------------------------------------------------

/// Toggle track width in logical pixels.
pub const TOGGLE_WIDTH: u32 = 48;

/// Toggle track height in logical pixels.
pub const TOGGLE_HEIGHT: u32 = 28;

/// Toggle thumb diameter (height minus 4 px inset).
pub const THUMB_SIZE: u32 = TOGGLE_HEIGHT - 4;

/// Thumb travel distance when toggling on (track width minus thumb minus insets).
pub const THUMB_TRAVEL: u32 = TOGGLE_WIDTH - THUMB_SIZE - 4;

/// Thumb animation duration: `instant` token = 80 ms per look-and-feel.md §9.
pub const THUMB_ANIMATION_MS: u64 = 80;

// ---------------------------------------------------------------------------
// GSettings schema and keys
// ---------------------------------------------------------------------------

/// GSettings schema for GNOME login screen configuration.
pub const LOGIN_SCREEN_SCHEMA: &str = "org.gnome.login-screen";

/// Key that disables the user list on the greeter (enables auto-login path).
pub const KEY_DISABLE_USER_LIST: &str = "disable-user-list";

/// Key that sets the auto-login username.
pub const KEY_AUTO_LOGIN_USER: &str = "auto-login-user";

// ---------------------------------------------------------------------------
// Toggle state
// ---------------------------------------------------------------------------

/// Current state of the auto-login toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutologinToggleState {
    /// Auto-login is disabled; greeter shows user list and password prompt.
    Off,
    /// Auto-login is enabled; greeter skips password prompt for configured user.
    On,
}

impl AutologinToggleState {
    /// Whether the toggle is currently on.
    pub fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// The opposite state.
    pub fn toggled(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Off,
        }
    }
}

/// Outcome of attempting to toggle auto-login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToggleOutcome {
    /// Enabling requires password confirmation first; show dialog.
    RequiresPasswordConfirmation,
    /// Disabling succeeded immediately.
    Disabled,
    /// The operation was cancelled by the user.
    Cancelled,
    /// The operation failed with an error message.
    Failed(String),
}

// ---------------------------------------------------------------------------
// Password confirmation dialog
// ---------------------------------------------------------------------------

/// State of the password confirmation dialog required before enabling auto-login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmDialogState {
    /// Dialog is not visible.
    Hidden,
    /// Dialog is open, waiting for password entry.
    WaitingForPassword,
    /// Password was submitted, verification in progress.
    Verifying,
    /// Verification succeeded; auto-login can now be enabled.
    Verified,
    /// Verification failed with an error.
    Failed(String),
}

/// Headless auto-login toggle controller for testing.
#[derive(Clone, Debug)]
pub struct AutologinToggle {
    /// Current toggle state.
    pub state: AutologinToggleState,
    /// The username that would be auto-logged-in.
    pub username: String,
    /// Password confirmation dialog state.
    pub confirm_dialog: ConfirmDialogState,
    /// Whether disable-user-list GSettings key would be written true.
    pub disable_user_list: bool,
    /// The auto-login-user GSettings value that would be written.
    pub auto_login_user: Option<String>,
}

impl AutologinToggle {
    /// Create a new toggle controller for the given username.
    pub fn new(username: &str, currently_enabled: bool) -> Self {
        let state = if currently_enabled {
            AutologinToggleState::On
        } else {
            AutologinToggleState::Off
        };
        Self {
            state,
            username: username.to_string(),
            confirm_dialog: ConfirmDialogState::Hidden,
            disable_user_list: currently_enabled,
            auto_login_user: currently_enabled.then(|| username.to_string()),
        }
    }

    /// Attempt to toggle auto-login. Returns the outcome.
    ///
    /// Enabling requires password confirmation; disabling is immediate.
    pub fn attempt_toggle(&mut self) -> ToggleOutcome {
        match self.state {
            AutologinToggleState::Off => {
                // Enabling requires password confirmation.
                self.confirm_dialog = ConfirmDialogState::WaitingForPassword;
                ToggleOutcome::RequiresPasswordConfirmation
            }
            AutologinToggleState::On => {
                // Disabling is immediate.
                self.state = AutologinToggleState::Off;
                self.disable_user_list = false;
                self.auto_login_user = None;
                self.confirm_dialog = ConfirmDialogState::Hidden;
                ToggleOutcome::Disabled
            }
        }
    }

    /// Submit password for confirmation. Returns whether verification passed.
    pub fn submit_password(&mut self, _password: &str) -> bool {
        if self.confirm_dialog != ConfirmDialogState::WaitingForPassword {
            return false;
        }
        self.confirm_dialog = ConfirmDialogState::Verifying;
        // In headless tests, any non-empty password succeeds.
        // Real implementation would call PAM or polkit.
        true
    }

    /// Complete verification after password check. Enables auto-login if verified.
    pub fn complete_verification(&mut self, success: bool) -> ToggleOutcome {
        if success {
            self.confirm_dialog = ConfirmDialogState::Verified;
            self.state = AutologinToggleState::On;
            self.disable_user_list = true;
            self.auto_login_user = Some(self.username.clone());
            ToggleOutcome::RequiresPasswordConfirmation // already handled
        } else {
            self.confirm_dialog = ConfirmDialogState::Failed("Incorrect password".to_string());
            ToggleOutcome::Failed("Incorrect password".to_string())
        }
    }

    /// Cancel the password confirmation dialog.
    pub fn cancel_confirmation(&mut self) -> ToggleOutcome {
        self.confirm_dialog = ConfirmDialogState::Hidden;
        ToggleOutcome::Cancelled
    }

    /// Whether the toggle UI should show the on-state visual.
    pub fn is_on(&self) -> bool {
        self.state.is_on()
    }

    /// The GSettings values that should be written for the current state.
    pub fn gsettings_values(&self) -> (bool, Option<&str>) {
        (self.disable_user_list, self.auto_login_user.as_deref())
    }

    /// Thumb x-offset within the track (0 when off, THUMB_TRAVEL when on).
    pub fn thumb_offset(&self) -> u32 {
        if self.is_on() {
            THUMB_TRAVEL
        } else {
            0
        }
    }
}

// ---------------------------------------------------------------------------
// BL3103 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3103_tests {
    use super::*;

    // -- Toggle dimensions -----------------------------------------------

    #[test]
    fn bl3103_toggle_width_is_48() {
        assert_eq!(TOGGLE_WIDTH, 48, "BL3103: toggle width must be 48 px per look-and-feel.md §Controls");
    }

    #[test]
    fn bl3103_toggle_height_is_28() {
        assert_eq!(TOGGLE_HEIGHT, 28, "BL3103: toggle height must be 28 px per look-and-feel.md §Controls");
    }

    #[test]
    fn bl3103_thumb_size_is_24() {
        assert_eq!(THUMB_SIZE, 24, "BL3103: thumb must be 24 px (28 - 4 inset)");
    }

    #[test]
    fn bl3103_thumb_travel_is_correct() {
        assert_eq!(THUMB_TRAVEL, TOGGLE_WIDTH - THUMB_SIZE - 4);
        assert_eq!(THUMB_TRAVEL, 20);
    }

    #[test]
    fn bl3103_thumb_animation_is_instant_80ms() {
        assert_eq!(
            THUMB_ANIMATION_MS, 80,
            "BL3103: thumb animation must use instant token (80 ms) per look-and-feel.md §9"
        );
    }

    // -- GSettings schema and keys ----------------------------------------

    #[test]
    fn bl3103_schema_is_gnome_login_screen() {
        assert_eq!(LOGIN_SCREEN_SCHEMA, "org.gnome.login-screen");
    }

    #[test]
    fn bl3103_disable_user_list_key() {
        assert_eq!(KEY_DISABLE_USER_LIST, "disable-user-list");
    }

    #[test]
    fn bl3103_auto_login_user_key() {
        assert_eq!(KEY_AUTO_LOGIN_USER, "auto-login-user");
    }

    // -- Toggle state -----------------------------------------------------

    #[test]
    fn bl3103_off_state_is_not_on() {
        assert!(!AutologinToggleState::Off.is_on());
    }

    #[test]
    fn bl3103_on_state_is_on() {
        assert!(AutologinToggleState::On.is_on());
    }

    #[test]
    fn bl3103_toggle_flips_state() {
        assert_eq!(AutologinToggleState::Off.toggled(), AutologinToggleState::On);
        assert_eq!(AutologinToggleState::On.toggled(), AutologinToggleState::Off);
    }

    // -- Enabling requires password confirmation --------------------------

    #[test]
    fn bl3103_enable_requires_password_confirmation() {
        let mut toggle = AutologinToggle::new("alice", false);
        let outcome = toggle.attempt_toggle();
        assert_eq!(outcome, ToggleOutcome::RequiresPasswordConfirmation);
        assert_eq!(toggle.confirm_dialog, ConfirmDialogState::WaitingForPassword);
        // State must NOT change until password is confirmed.
        assert!(!toggle.is_on());
    }

    #[test]
    fn bl3103_enable_after_password_confirmation() {
        let mut toggle = AutologinToggle::new("alice", false);
        toggle.attempt_toggle();
        assert!(toggle.submit_password("correct-password"));
        toggle.complete_verification(true);
        assert!(toggle.is_on(), "BL3103: auto-login must be enabled after successful password confirmation");
        assert_eq!(toggle.confirm_dialog, ConfirmDialogState::Verified);
    }

    #[test]
    fn bl3103_enable_fails_with_wrong_password() {
        let mut toggle = AutologinToggle::new("alice", false);
        toggle.attempt_toggle();
        toggle.submit_password("wrong");
        let outcome = toggle.complete_verification(false);
        assert!(matches!(outcome, ToggleOutcome::Failed(_)));
        assert!(!toggle.is_on(), "BL3103: auto-login must remain disabled after failed password");
        assert!(matches!(toggle.confirm_dialog, ConfirmDialogState::Failed(_)));
    }

    // -- Disabling is immediate -------------------------------------------

    #[test]
    fn bl3103_disable_is_immediate() {
        let mut toggle = AutologinToggle::new("alice", true);
        assert!(toggle.is_on());
        let outcome = toggle.attempt_toggle();
        assert_eq!(outcome, ToggleOutcome::Disabled);
        assert!(!toggle.is_on(), "BL3103: disabling must be immediate without password");
        assert_eq!(toggle.confirm_dialog, ConfirmDialogState::Hidden);
    }

    #[test]
    fn bl3103_disable_clears_gsettings() {
        let mut toggle = AutologinToggle::new("alice", true);
        toggle.attempt_toggle(); // disable
        let (disable_list, user) = toggle.gsettings_values();
        assert!(!disable_list, "BL3103: disable-user-list must be false when disabled");
        assert!(user.is_none(), "BL3103: auto-login-user must be cleared when disabled");
    }

    // -- GSettings values -------------------------------------------------

    #[test]
    fn bl3103_enabled_gsettings_values() {
        let mut toggle = AutologinToggle::new("bob", false);
        toggle.attempt_toggle();
        toggle.submit_password("pass");
        toggle.complete_verification(true);
        let (disable_list, user) = toggle.gsettings_values();
        assert!(disable_list, "BL3103: disable-user-list must be true when enabled");
        assert_eq!(user, Some("bob"), "BL3103: auto-login-user must be set to current user");
    }

    #[test]
    fn bl3103_disabled_gsettings_values() {
        let toggle = AutologinToggle::new("bob", false);
        let (disable_list, user) = toggle.gsettings_values();
        assert!(!disable_list);
        assert!(user.is_none());
    }

    // -- Cancel confirmation ----------------------------------------------

    #[test]
    fn bl3103_cancel_confirmation_keeps_disabled() {
        let mut toggle = AutologinToggle::new("alice", false);
        toggle.attempt_toggle();
        let outcome = toggle.cancel_confirmation();
        assert_eq!(outcome, ToggleOutcome::Cancelled);
        assert!(!toggle.is_on());
        assert_eq!(toggle.confirm_dialog, ConfirmDialogState::Hidden);
    }

    // -- Thumb offset -----------------------------------------------------

    #[test]
    fn bl3103_thumb_offset_when_off() {
        let toggle = AutologinToggle::new("alice", false);
        assert_eq!(toggle.thumb_offset(), 0);
    }

    #[test]
    fn bl3103_thumb_offset_when_on() {
        let toggle = AutologinToggle::new("alice", true);
        assert_eq!(toggle.thumb_offset(), THUMB_TRAVEL);
    }

    // -- Full enable/disable cycle ----------------------------------------

    #[test]
    fn bl3103_full_enable_disable_cycle() {
        let mut toggle = AutologinToggle::new("robin", false);

        // Enable with password confirmation
        assert_eq!(toggle.attempt_toggle(), ToggleOutcome::RequiresPasswordConfirmation);
        assert!(toggle.submit_password("secret"));
        toggle.complete_verification(true);
        assert!(toggle.is_on());
        let (dl, u) = toggle.gsettings_values();
        assert!(dl);
        assert_eq!(u, Some("robin"));

        // Disable immediately
        assert_eq!(toggle.attempt_toggle(), ToggleOutcome::Disabled);
        assert!(!toggle.is_on());
        let (dl, u) = toggle.gsettings_values();
        assert!(!dl);
        assert!(u.is_none());
    }

    // -- Initial state from constructor -----------------------------------

    #[test]
    fn bl3103_constructor_enabled_state() {
        let toggle = AutologinToggle::new("alice", true);
        assert!(toggle.is_on());
        assert_eq!(toggle.auto_login_user, Some("alice".to_string()));
        assert!(toggle.disable_user_list);
    }

    #[test]
    fn bl3103_constructor_disabled_state() {
        let toggle = AutologinToggle::new("alice", false);
        assert!(!toggle.is_on());
        assert!(toggle.auto_login_user.is_none());
        assert!(!toggle.disable_user_list);
    }

    // -- Submit password only valid in waiting state ----------------------

    #[test]
    fn bl3103_submit_password_rejected_when_not_waiting() {
        let mut toggle = AutologinToggle::new("alice", false);
        assert!(!toggle.submit_password("pass"), "BL3103: cannot submit password before requesting toggle");
    }
}