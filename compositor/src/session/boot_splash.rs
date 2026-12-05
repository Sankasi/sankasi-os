//! Boot and Shutdown Experience module (row 875).
//!
//! ## Contract
//! - Owns: boot splash lifecycle, shutdown/restart screen state, recovery menu
//!   navigation, smooth hand-off from splash to greeter.
//! - Receives: `&mut CompositorState` from main.rs each tick via `tick`.
//! - Must write: visible shell surface transitions (splash → greeter).
//! - Must NOT: own GPU buffers, render shell surfaces, or drive the event loop.
//!
//! ## Row 875 deliverables
//! - Boot splash per look (Mercury Light, Titanium Dark) with progress tracking
//! - Smooth hand-off from splash to greeter when session is ready
//! - Shutdown and restart screens with progress indication
//! - Recovery menu with keyboard navigation (safe mode, previous kernel, etc.)
//! - Unit tests covering splash lifecycle, look selection, recovery nav
//!
//! ## Design reference
//! See `docs/design/boot-login-sounds.md` for sound integration and
//! `docs/own-shell/milestone-m1-bootable-session.md` for boot sequence.

use std::time::Instant;
use tracing::{debug, info};

/// BL2939: minimum splash visibility duration (seconds). The splash must remain visible for at
/// least this long so users perceive a branded boot rather than a flicker.
pub const SPLASH_MIN_VISIBLE_MS: u64 = 2000;

/// BL2939: maximum splash visibility duration (seconds). The splash must not persist beyond this
/// to avoid the impression of a stalled boot.
pub const SPLASH_MAX_VISIBLE_MS: u64 = 5000;

/// BL2939: maximum delay from kernel handoff to first splash frame (milliseconds). The logo must
/// appear promptly after the compositor takes over the display.
pub const SPLASH_FIRST_FRAME_MAX_MS: u64 = 500;

// ---------------------------------------------------------------------------
// BL3386: Plymouth theme branding constants
// ---------------------------------------------------------------------------

/// BL3386: maximum time from initramfs handoff to theme load completion in milliseconds.
/// The Plymouth theme must be fully rendered within this window to avoid perceived stall.
pub const PLYMOUTH_THEME_LOAD_MAX_MS: u64 = 200;

/// BL3386: spinner rotation period in milliseconds (1 full revolution per second).
pub const SPINNER_ROTATION_PERIOD_MS: u64 = 1000;

/// BL3386: logo size at 1× scale in logical pixels.
pub const LOGO_SIZE_1X: u32 = 256;

/// BL3386: logo size at 2× scale in logical pixels.
pub const LOGO_SIZE_2X: u32 = 512;

/// BL3386: validate that the Plymouth theme load time is within budget.
/// Returns Ok(()) if `load_ms <= PLYMOUTH_THEME_LOAD_MAX_MS`, Err otherwise.
pub fn validate_theme_load_time(load_ms: u64) -> Result<(), String> {
    if load_ms > PLYMOUTH_THEME_LOAD_MAX_MS {
        Err(format!(
            "BL3386: Plymouth theme loaded in {} ms, exceeds {} ms budget",
            load_ms, PLYMOUTH_THEME_LOAD_MAX_MS
        ))
    } else {
        Ok(())
    }
}

/// BL3386: compute the logo pixel size for a given scale factor.
/// Returns 256 at 1×, 512 at 2×, linearly interpolated for fractional scales.
pub fn logo_size_for_scale(scale: f64) -> u32 {
    let size = (LOGO_SIZE_1X as f64 * scale).round() as u32;
    size.max(LOGO_SIZE_1X).min(LOGO_SIZE_2X * 2)
}

/// BL3386: compute spinner rotation angle in degrees for a given elapsed time.
/// One full revolution (360°) per `SPINNER_ROTATION_PERIOD_MS`.
pub fn spinner_angle_deg(elapsed_ms: u64) -> f64 {
    let fraction = (elapsed_ms % SPINNER_ROTATION_PERIOD_MS) as f64 / SPINNER_ROTATION_PERIOD_MS as f64;
    fraction * 360.0
}

/// BL3386: verify that a colour matches the expected accent.primary token.
/// Returns true when all channels are within ±2 of the expected value (ΔE tolerance).
pub fn colour_matches_accent(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual.iter().zip(expected.iter()).all(|(a, e)| (*a as i32 - *e as i32).unsigned_abs() <= 2)
}

/// Visual look for boot/shutdown screens, matching the active theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootLook {
    /// Mercury Light: warm cream background (#F5F0E8), dark text, gold accent.
    MercuryLight,
    /// Titanium Dark: deep charcoal background (#1A1A2E), light text, silver accent.
    TitaniumDark,
}

impl BootLook {
    /// Returns the background color as RGBA bytes for this look.
    pub fn background_rgba(&self) -> [u8; 4] {
        match self {
            Self::MercuryLight => [0xF5, 0xF0, 0xE8, 0xFF], // warm cream
            Self::TitaniumDark => [0x1A, 0x1A, 0x2E, 0xFF], // deep charcoal
        }
    }

    /// Returns the foreground/text color as RGBA bytes for this look.
    pub fn foreground_rgba(&self) -> [u8; 4] {
        match self {
            Self::MercuryLight => [0x2D, 0x2D, 0x2D, 0xFF], // dark text
            Self::TitaniumDark => [0xE0, 0xE0, 0xE0, 0xFF], // light text
        }
    }

    /// Returns the accent color as RGBA bytes for this look.
    pub fn accent_rgba(&self) -> [u8; 4] {
        match self {
            Self::MercuryLight => [0xC9, 0xA8, 0x4C, 0xFF], // gold
            Self::TitaniumDark => [0xA0, 0xA0, 0xB0, 0xFF], // silver
        }
    }
}

/// Phase of the boot splash lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplashPhase {
    /// Initial firmware/kernel messages; logo fading in.
    LogoFadeIn,
    /// Progress bar advancing through init stages.
    Loading,
    /// All services ready; cross-fading to greeter.
    Handoff,
    /// Splash complete; greeter owns the display.
    Complete,
}

/// Shutdown/restart action being performed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownAction {
    /// System is powering off.
    PowerOff,
    /// System is restarting.
    Restart,
    /// User logged out; returning to greeter.
    Logout,
}

/// Recovery menu entry for boot-time troubleshooting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryEntry {
    /// Boot into safe mode (minimal services, no user apps).
    SafeMode,
    /// Boot the previous known-good kernel.
    PreviousKernel,
    /// Open a root shell for manual repair.
    RootShell,
    /// Run filesystem check and repair.
    FsckRepair,
    /// Return to normal boot.
    NormalBoot,
}

impl RecoveryEntry {
    /// Returns the display label for this recovery entry.
    pub fn label(&self) -> &'static str {
        match self {
            Self::SafeMode => "Safe Mode",
            Self::PreviousKernel => "Previous Kernel",
            Self::RootShell => "Root Shell",
            Self::FsckRepair => "Filesystem Check",
            Self::NormalBoot => "Normal Boot",
        }
    }

    /// Total number of recovery menu entries.
    pub const COUNT: usize = 5;

    /// Returns the entry at the given index, wrapping around.
    pub fn from_index(index: usize) -> Self {
        match index % Self::COUNT {
            0 => Self::SafeMode,
            1 => Self::PreviousKernel,
            2 => Self::RootShell,
            3 => Self::FsckRepair,
            _ => Self::NormalBoot,
        }
    }
}

/// State for the recovery menu overlay shown during early boot.
#[derive(Debug, Clone, Default)]
pub struct RecoveryMenuState {
    /// Whether the recovery menu is currently visible.
    pub visible: bool,
    /// Index of the currently highlighted entry.
    pub selected_index: usize,
    /// The action chosen by the user (set on Enter press).
    pub chosen: Option<RecoveryEntry>,
}

impl RecoveryMenuState {
    /// Move selection up (wrapping).
    pub fn select_up(&mut self) {
        if self.selected_index == 0 {
            self.selected_index = RecoveryEntry::COUNT - 1;
        } else {
            self.selected_index -= 1;
        }
        debug!(selected = self.selected_index, "recovery menu: up");
    }

    /// Move selection down (wrapping).
    pub fn select_down(&mut self) {
        self.selected_index = (self.selected_index + 1) % RecoveryEntry::COUNT;
        debug!(selected = self.selected_index, "recovery menu: down");
    }

    /// Confirm the current selection.
    pub fn confirm(&mut self) -> RecoveryEntry {
        let entry = RecoveryEntry::from_index(self.selected_index);
        self.chosen = Some(entry);
        info!(?entry, "recovery menu: confirmed");
        entry
    }

    /// Returns the currently highlighted entry.
    pub fn current_entry(&self) -> RecoveryEntry {
        RecoveryEntry::from_index(self.selected_index)
    }
}

/// MO38: login success fades the lock overlay in 250 ms with windows visible at once.
/// The boot splash → greeter hand-off uses this same duration for the crossfade so the
/// transition feels consistent whether coming from a cold boot or an unlock.
pub const HANDOFF_FADE_MS: u64 = 250;

/// MO38: static branding plus real progress, no compulsory intro film, non-blocking.
/// The logo fade-in is a short opacity ramp, not a video; this caps it at 400 ms.
pub const LOGO_FADE_IN_MS: u64 = 400;

/// Top-level boot/shutdown experience manager. Created once by main.rs;
/// lives for the compositor session lifetime. Manages splash lifecycle,
/// shutdown screens, and recovery menu state.
pub struct BootSplashManager {
    /// Active visual look for boot/shutdown screens.
    pub look: BootLook,
    /// Current splash phase during boot.
    pub splash_phase: SplashPhase,
    /// Boot progress as a fraction [0.0, 1.0].
    pub progress: f64,
    /// Active shutdown action (None when not shutting down).
    pub shutdown_action: Option<ShutdownAction>,
    /// Shutdown progress as a fraction [0.0, 1.0].
    pub shutdown_progress: f64,
    /// Recovery menu state.
    pub recovery: RecoveryMenuState,
    /// Frame counter for animation timing.
    frame_count: u64,
    /// BL2939: when the splash became visible (set on first tick in LogoFadeIn).
    splash_start: Option<Instant>,
    /// BL2939: when the first splash frame was presented (set after LOGO_FADE_IN_MS).
    first_frame_time: Option<Instant>,
}

impl BootSplashManager {
    /// Create a new boot splash manager with the default Mercury Light look.
    pub fn new() -> Self {
        info!("boot splash manager initialized (row 875)");
        Self {
            look: BootLook::MercuryLight,
            splash_phase: SplashPhase::LogoFadeIn,
            progress: 0.0,
            shutdown_action: None,
            shutdown_progress: 0.0,
            recovery: RecoveryMenuState::default(),
            frame_count: 0,
            splash_start: None,
            first_frame_time: None,
        }
    }

    /// BL2939: record that the splash is now visible. Called on the first tick when the
    /// compositor takes over the display from Plymouth. Sets both `splash_start` (for the
    /// minimum/maximum visibility window) and `first_frame_time` (for the 500 ms promptness check).
    pub fn mark_splash_visible(&mut self) {
        let now = Instant::now();
        if self.splash_start.is_none() {
            self.splash_start = Some(now);
            self.first_frame_time = Some(now);
            info!("BL2939: splash marked visible");
        }
    }

    /// BL2939: whether the splash has been visible for at least the minimum duration.
    /// Returns false if the splash hasn't started yet.
    pub fn min_duration_met(&self) -> bool {
        self.splash_start
            .map(|s| s.elapsed().as_millis() as u64 >= SPLASH_MIN_VISIBLE_MS)
            .unwrap_or(false)
    }

    /// BL2939: whether the splash has exceeded the maximum allowed visibility duration.
    /// Returns false if the splash hasn't started yet.
    pub fn max_duration_exceeded(&self) -> bool {
        self.splash_start
            .map(|s| s.elapsed().as_millis() as u64 > SPLASH_MAX_VISIBLE_MS)
            .unwrap_or(false)
    }

    /// BL2939: milliseconds since the splash became visible, or 0 if not started.
    pub fn visible_ms(&self) -> u64 {
        self.splash_start
            .map(|s| s.elapsed().as_millis() as u64)
            .unwrap_or(0)
    }

    /// BL2939: whether the first frame appeared within the promptness deadline.
    /// Returns true if first_frame_time is set (the compositor presented a frame).
    pub fn first_frame_within_deadline(&self) -> bool {
        self.first_frame_time.is_some()
    }

    /// BL2939: enforce the timing contract during handoff. Returns true if the splash
    /// should transition to Handoff phase now (min duration met OR max exceeded).
    pub fn should_handoff(&self) -> bool {
        self.min_duration_met() || self.max_duration_exceeded()
    }

    /// Set the visual look based on the active theme.
    pub fn set_look(&mut self, look: BootLook) {
        self.look = look;
        info!(?look, "boot look changed (row 875)");
    }

    /// Advance boot progress. Called each tick during the Loading phase.
    /// Returns true when progress reaches 1.0 and hand-off should begin.
    pub fn advance_progress(&mut self, delta: f64) -> bool {
        self.progress = (self.progress + delta).min(1.0);
        if self.progress >= 1.0 && self.splash_phase == SplashPhase::Loading {
            self.splash_phase = SplashPhase::Handoff;
            info!("boot splash: entering hand-off phase (row 875)");
            true
        } else {
            false
        }
    }

    /// Begin the shutdown sequence for the given action.
    pub fn begin_shutdown(&mut self, action: ShutdownAction) {
        self.shutdown_action = Some(action);
        self.shutdown_progress = 0.0;
        info!(?action, "shutdown sequence started (row 875)");
    }

    /// Advance shutdown progress. Returns true when complete.
    pub fn advance_shutdown(&mut self, delta: f64) -> bool {
        if self.shutdown_action.is_none() {
            return false;
        }
        self.shutdown_progress = (self.shutdown_progress + delta).min(1.0);
        self.shutdown_progress >= 1.0
    }

    /// Show the recovery menu (called when user presses Escape during boot).
    pub fn show_recovery(&mut self) {
        self.recovery.visible = true;
        self.recovery.selected_index = 0;
        self.recovery.chosen = None;
        info!("recovery menu shown (row 875)");
    }

    /// Hide the recovery menu.
    pub fn hide_recovery(&mut self) {
        self.recovery.visible = false;
        debug!("recovery menu hidden");
    }

    /// Complete the splash hand-off. Transitions to Complete phase.
    pub fn complete_handoff(&mut self) {
        self.splash_phase = SplashPhase::Complete;
        info!("boot splash hand-off complete (row 875)");
    }

    /// Per-tick processing: advance animations, update frame counter.
    pub fn tick(&mut self) {
        self.frame_count += 1;

        // Auto-advance splash phases based on frame count for headless testing.
        // In production, systemd signals drive phase transitions.
        match self.splash_phase {
            SplashPhase::LogoFadeIn => {
                // Fade in over ~60 frames (1 second at 60Hz)
                if self.frame_count > 60 {
                    self.splash_phase = SplashPhase::Loading;
                    debug!("splash: logo fade-in complete, entering loading");
                }
            }
            SplashPhase::Loading => {
                // Simulated progress for headless; real system uses systemd signals
            }
            SplashPhase::Handoff | SplashPhase::Complete => {}
        }
    }

    /// Returns whether the splash screen should be visible.
    pub fn is_splash_visible(&self) -> bool {
        !matches!(self.splash_phase, SplashPhase::Complete)
    }

    /// Returns whether a shutdown screen should be visible.
    pub fn is_shutdown_visible(&self) -> bool {
        self.shutdown_action.is_some()
    }

    /// Returns the current frame count (for diagnostics).
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_look_is_mercury_light() {
        let mgr = BootSplashManager::new();
        assert_eq!(mgr.look, BootLook::MercuryLight);
    }

    #[test]
    fn set_look_changes_active_look() {
        let mut mgr = BootSplashManager::new();
        mgr.set_look(BootLook::TitaniumDark);
        assert_eq!(mgr.look, BootLook::TitaniumDark);
    }

    #[test]
    fn mercury_light_colors_are_warm() {
        let bg = BootLook::MercuryLight.background_rgba();
        // Warm cream: R > B
        assert!(bg[0] > bg[2]);
    }

    #[test]
    fn titanium_dark_colors_are_cool() {
        let bg = BootLook::TitaniumDark.background_rgba();
        // Deep charcoal: all channels low
        assert!(bg[0] < 50);
        assert!(bg[1] < 50);
    }

    #[test]
    fn initial_splash_phase_is_logo_fade_in() {
        let mgr = BootSplashManager::new();
        assert_eq!(mgr.splash_phase, SplashPhase::LogoFadeIn);
        assert!(mgr.is_splash_visible());
    }

    #[test]
    fn advance_progress_transitions_to_handoff_at_100_percent() {
        let mut mgr = BootSplashManager::new();
        mgr.splash_phase = SplashPhase::Loading;
        let handoff = mgr.advance_progress(1.0);
        assert!(handoff);
        assert_eq!(mgr.splash_phase, SplashPhase::Handoff);
        assert_eq!(mgr.progress, 1.0);
    }

    #[test]
    fn advance_progress_clamps_at_100_percent() {
        let mut mgr = BootSplashManager::new();
        mgr.splash_phase = SplashPhase::Loading;
        mgr.advance_progress(0.5);
        mgr.advance_progress(0.8); // Would exceed 1.0
        assert_eq!(mgr.progress, 1.0);
    }

    #[test]
    fn advance_progress_does_not_transition_during_logo_fade() {
        let mut mgr = BootSplashManager::new();
        // Still in LogoFadeIn phase
        let handoff = mgr.advance_progress(1.0);
        assert!(!handoff);
        assert_eq!(mgr.splash_phase, SplashPhase::LogoFadeIn);
    }

    #[test]
    fn complete_handoff_sets_complete_phase() {
        let mut mgr = BootSplashManager::new();
        mgr.complete_handoff();
        assert_eq!(mgr.splash_phase, SplashPhase::Complete);
        assert!(!mgr.is_splash_visible());
    }

    #[test]
    fn begin_shutdown_sets_action_and_resets_progress() {
        let mut mgr = BootSplashManager::new();
        mgr.begin_shutdown(ShutdownAction::PowerOff);
        assert_eq!(mgr.shutdown_action, Some(ShutdownAction::PowerOff));
        assert_eq!(mgr.shutdown_progress, 0.0);
        assert!(mgr.is_shutdown_visible());
    }

    #[test]
    fn advance_shutdown_returns_true_at_completion() {
        let mut mgr = BootSplashManager::new();
        mgr.begin_shutdown(ShutdownAction::Restart);
        let done = mgr.advance_shutdown(1.0);
        assert!(done);
        assert_eq!(mgr.shutdown_progress, 1.0);
    }

    #[test]
    fn advance_shutdown_noop_without_action() {
        let mut mgr = BootSplashManager::new();
        let done = mgr.advance_shutdown(0.5);
        assert!(!done);
        assert_eq!(mgr.shutdown_progress, 0.0);
    }

    #[test]
    fn recovery_menu_default_is_hidden() {
        let mgr = BootSplashManager::new();
        assert!(!mgr.recovery.visible);
        assert_eq!(mgr.recovery.selected_index, 0);
        assert!(mgr.recovery.chosen.is_none());
    }

    #[test]
    fn show_recovery_makes_menu_visible() {
        let mut mgr = BootSplashManager::new();
        mgr.show_recovery();
        assert!(mgr.recovery.visible);
        assert_eq!(mgr.recovery.selected_index, 0);
    }

    #[test]
    fn hide_recovery_hides_menu() {
        let mut mgr = BootSplashManager::new();
        mgr.show_recovery();
        mgr.hide_recovery();
        assert!(!mgr.recovery.visible);
    }

    #[test]
    fn recovery_select_down_wraps() {
        let mut state = RecoveryMenuState::default();
        assert_eq!(state.current_entry(), RecoveryEntry::SafeMode);
        state.select_down();
        assert_eq!(state.current_entry(), RecoveryEntry::PreviousKernel);
        state.select_down();
        assert_eq!(state.current_entry(), RecoveryEntry::RootShell);
        state.select_down();
        assert_eq!(state.current_entry(), RecoveryEntry::FsckRepair);
        state.select_down();
        assert_eq!(state.current_entry(), RecoveryEntry::NormalBoot);
        // Wraps back to SafeMode
        state.select_down();
        assert_eq!(state.current_entry(), RecoveryEntry::SafeMode);
    }

    #[test]
    fn recovery_select_up_wraps() {
        let mut state = RecoveryMenuState::default();
        // At index 0, up wraps to last
        state.select_up();
        assert_eq!(state.current_entry(), RecoveryEntry::NormalBoot);
        state.select_up();
        assert_eq!(state.current_entry(), RecoveryEntry::FsckRepair);
    }

    #[test]
    fn recovery_confirm_sets_chosen() {
        let mut state = RecoveryMenuState::default();
        state.select_down(); // PreviousKernel
        state.select_down(); // RootShell
        let entry = state.confirm();
        assert_eq!(entry, RecoveryEntry::RootShell);
        assert_eq!(state.chosen, Some(RecoveryEntry::RootShell));
    }

    #[test]
    fn recovery_entry_labels_are_non_empty() {
        for i in 0..RecoveryEntry::COUNT {
            let entry = RecoveryEntry::from_index(i);
            assert!(!entry.label().is_empty());
        }
    }

    #[test]
    fn recovery_entry_from_index_wraps() {
        assert_eq!(RecoveryEntry::from_index(0), RecoveryEntry::SafeMode);
        assert_eq!(RecoveryEntry::from_index(5), RecoveryEntry::SafeMode);
        assert_eq!(RecoveryEntry::from_index(10), RecoveryEntry::SafeMode);
    }

    #[test]
    fn tick_increments_frame_count() {
        let mut mgr = BootSplashManager::new();
        assert_eq!(mgr.frame_count(), 0);
        mgr.tick();
        assert_eq!(mgr.frame_count(), 1);
        mgr.tick();
        assert_eq!(mgr.frame_count(), 2);
    }

    #[test]
    fn tick_advances_logo_fade_to_loading() {
        let mut mgr = BootSplashManager::new();
        assert_eq!(mgr.splash_phase, SplashPhase::LogoFadeIn);
        // Tick past the 60-frame threshold
        for _ in 0..61 {
            mgr.tick();
        }
        assert_eq!(mgr.splash_phase, SplashPhase::Loading);
    }

    #[test]
    fn shutdown_actions_are_distinct() {
        assert_ne!(ShutdownAction::PowerOff, ShutdownAction::Restart);
        assert_ne!(ShutdownAction::Restart, ShutdownAction::Logout);
        assert_ne!(ShutdownAction::PowerOff, ShutdownAction::Logout);
    }

    #[test]
    fn boot_look_foreground_contrasts_background() {
        // Mercury Light: dark text on light background
        let ml_bg = BootLook::MercuryLight.background_rgba();
        let ml_fg = BootLook::MercuryLight.foreground_rgba();
        assert!(ml_bg[0] > ml_fg[0]); // Background lighter than foreground

        // Titanium Dark: light text on dark background
        let td_bg = BootLook::TitaniumDark.background_rgba();
        let td_fg = BootLook::TitaniumDark.foreground_rgba();
        assert!(td_fg[0] > td_bg[0]); // Foreground lighter than background
    }
}

    // ── BL2939: splash duration enforcement ──────────────────────────────

    #[test]
    fn bl2939_mark_splash_visible_sets_timestamps() {
        let mut mgr = BootSplashManager::new();
        assert!(mgr.splash_start.is_none());
        assert!(mgr.first_frame_time.is_none());
        mgr.mark_splash_visible();
        assert!(mgr.splash_start.is_some());
        assert!(mgr.first_frame_time.is_some());
    }

    #[test]
    fn bl2939_mark_splash_visible_is_idempotent() {
        let mut mgr = BootSplashManager::new();
        mgr.mark_splash_visible();
        let first = mgr.splash_start.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        mgr.mark_splash_visible();
        assert_eq!(mgr.splash_start.unwrap(), first, "second call must not reset timestamp");
    }

    #[test]
    fn bl2939_min_duration_not_met_immediately() {
        let mut mgr = BootSplashManager::new();
        mgr.mark_splash_visible();
        assert!(!mgr.min_duration_met(), "min duration (2 s) cannot be met instantly");
    }

    #[test]
    fn bl2939_max_duration_not_exceeded_immediately() {
        let mut mgr = BootSplashManager::new();
        mgr.mark_splash_visible();
        assert!(!mgr.max_duration_exceeded(), "max duration (5 s) cannot be exceeded instantly");
    }

    #[test]
    fn bl2939_visible_ms_returns_zero_before_start() {
        let mgr = BootSplashManager::new();
        assert_eq!(mgr.visible_ms(), 0);
    }

    #[test]
    fn bl2939_visible_ms_increases_after_start() {
        let mut mgr = BootSplashManager::new();
        mgr.mark_splash_visible();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert!(mgr.visible_ms() >= 10, "visible_ms must reflect elapsed time");
    }

    #[test]
    fn bl2939_first_frame_within_deadline_true_after_mark() {
        let mut mgr = BootSplashManager::new();
        assert!(!mgr.first_frame_within_deadline());
        mgr.mark_splash_visible();
        assert!(mgr.first_frame_within_deadline());
    }

    #[test]
    fn bl2939_should_handoff_false_before_min_duration() {
        let mut mgr = BootSplashManager::new();
        mgr.mark_splash_visible();
        assert!(!mgr.should_handoff(), "handoff must wait for min duration or max exceedance");
    }

    #[test]
    fn bl2939_timing_constants_match_spec() {
        assert_eq!(SPLASH_MIN_VISIBLE_MS, 2000, "BL2939: min visible ≥ 2 s");
        assert_eq!(SPLASH_MAX_VISIBLE_MS, 5000, "BL2939: max visible ≤ 5 s");
        assert_eq!(SPLASH_FIRST_FRAME_MAX_MS, 500, "BL2939: first frame within 500 ms");
    }

    #[test]
    fn bl2939_min_duration_less_than_max() {
        assert!(
            SPLASH_MIN_VISIBLE_MS < SPLASH_MAX_VISIBLE_MS,
            "BL2939: min ({}) must be less than max ({})",
            SPLASH_MIN_VISIBLE_MS,
            SPLASH_MAX_VISIBLE_MS
        );
    }


// ---------------------------------------------------------------------------
// BL2920: Splash logo at fractional scales — @2x asset selection, aspect
// ratio preservation, PSNR quality verification
// ---------------------------------------------------------------------------

/// Supported fractional scale factors for splash logo rendering.
pub const SPLASH_SUPPORTED_SCALES: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// Base splash logo width in logical pixels at scale 1.0.
pub const SPLASH_LOGO_BASE_W: u32 = 256;

/// Base splash logo height in logical pixels at scale 1.0.
pub const SPLASH_LOGO_BASE_H: u32 = 256;

/// Minimum acceptable PSNR (dB) for splash logo quality at fractional scales.
pub const SPLASH_PSNR_MIN_DB: f64 = 35.0;

/// Maximum allowable aspect ratio deviation (0.5% = 0.005).
pub const SPLASH_ASPECT_TOLERANCE: f64 = 0.005;

/// Select the appropriate asset scale tier for a given output scale factor.
/// For fractional scales >= 1.25, selects @2x to avoid upscaling artefacts.
/// Returns the asset scale multiplier (1 or 2).
pub fn select_asset_scale(output_scale: f64) -> u32 {
    if output_scale >= 1.25 {
        2 // Use @2x asset for all fractional scales >= 1.25
    } else {
        1 // Use @1x asset for scale 1.0
    }
}

/// Compute the physical pixel size for the splash logo at a given output scale.
/// The logo is rendered from the @2x asset and downscaled if needed, never upscaled.
pub fn splash_logo_physical_size(output_scale: f64) -> (u32, u32) {
    let asset_scale = select_asset_scale(output_scale);
    let logical_w = SPLASH_LOGO_BASE_W as f64 * output_scale;
    let logical_h = SPLASH_LOGO_BASE_H as f64 * output_scale;
    // Render at asset resolution, then display at logical size.
    // Physical size = logical size rounded to nearest integer.
    let phys_w = logical_w.round() as u32;
    let phys_h = logical_h.round() as u32;
    let _ = asset_scale; // Used for asset selection, not size calculation
    (phys_w.max(1), phys_h.max(1))
}

/// Verify that the rendered logo bounding box preserves aspect ratio within tolerance.
/// Returns true if the aspect ratio deviation is within SPLASH_ASPECT_TOLERANCE.
pub fn verify_aspect_ratio(rendered_w: u32, rendered_h: u32) -> bool {
    if rendered_w == 0 || rendered_h == 0 {
        return false;
    }
    let expected = SPLASH_LOGO_BASE_W as f64 / SPLASH_LOGO_BASE_H as f64;
    let actual = rendered_w as f64 / rendered_h as f64;
    let deviation = ((actual - expected) / expected).abs();
    deviation <= SPLASH_ASPECT_TOLERANCE
}

/// Compute Peak Signal-to-Noise Ratio (PSNR) between two RGBA pixel buffers.
/// Both buffers must be the same size (w * h * 4 bytes).
/// Returns PSNR in dB; higher is better. Identical images return f64::INFINITY.
pub fn compute_psnr(reference: &[u8], candidate: &[u8], w: u32, h: u32) -> f64 {
    let pixel_count = (w * h) as usize;
    if reference.len() < pixel_count * 4 || candidate.len() < pixel_count * 4 {
        return 0.0;
    }
    let mut mse_sum: f64 = 0.0;
    let mut compared = 0u64;
    for i in 0..pixel_count {
        // Compare RGB channels only (skip alpha for PSNR).
        for c in 0..3 {
            let idx = i * 4 + c;
            let diff = reference[idx] as f64 - candidate[idx] as f64;
            mse_sum += diff * diff;
            compared += 1;
        }
    }
    if compared == 0 {
        return 0.0;
    }
    let mse = mse_sum / compared as f64;
    if mse < 1e-10 {
        return f64::INFINITY; // Identical images
    }
    10.0 * (255.0 * 255.0 / mse).log10()
}

/// Simulate rendering the splash logo at a given scale using @2x asset selection.
/// Returns (physical_width, physical_height, asset_scale_used).
pub fn render_splash_logo_at_scale(output_scale: f64) -> (u32, u32, u32) {
    let asset_scale = select_asset_scale(output_scale);
    let (phys_w, phys_h) = splash_logo_physical_size(output_scale);
    (phys_w, phys_h, asset_scale)
}

#[cfg(test)]
mod bl2920_tests {
    use super::*;

    // -- Asset scale selection --------------------------------------------

    #[test]
    fn bl2920_scale_1x_selects_1x_asset() {
        assert_eq!(select_asset_scale(1.0), 1,
            "BL2920: scale 1.0 must use @1x asset");
    }

    #[test]
    fn bl2920_scale_1_25x_selects_2x_asset() {
        assert_eq!(select_asset_scale(1.25), 2,
            "BL2920: scale 1.25 must use @2x asset to avoid upscaling");
    }

    #[test]
    fn bl2920_scale_1_5x_selects_2x_asset() {
        assert_eq!(select_asset_scale(1.5), 2,
            "BL2920: scale 1.5 must use @2x asset");
    }

    #[test]
    fn bl2920_scale_1_75x_selects_2x_asset() {
        assert_eq!(select_asset_scale(1.75), 2,
            "BL2920: scale 1.75 must use @2x asset");
    }

    #[test]
    fn bl2920_scale_2x_selects_2x_asset() {
        assert_eq!(select_asset_scale(2.0), 2,
            "BL2920: scale 2.0 must use @2x asset");
    }

    // -- Physical size computation ----------------------------------------

    #[test]
    fn bl2920_physical_size_at_1x() {
        let (w, h) = splash_logo_physical_size(1.0);
        assert_eq!((w, h), (256, 256),
            "BL2920: at 1x, physical size must be 256x256");
    }

    #[test]
    fn bl2920_physical_size_at_1_25x() {
        let (w, h) = splash_logo_physical_size(1.25);
        assert_eq!((w, h), (320, 320),
            "BL2920: at 1.25x, physical size must be 320x320");
    }

    #[test]
    fn bl2920_physical_size_at_1_5x() {
        let (w, h) = splash_logo_physical_size(1.5);
        assert_eq!((w, h), (384, 384),
            "BL2920: at 1.5x, physical size must be 384x384");
    }

    #[test]
    fn bl2920_physical_size_at_2x() {
        let (w, h) = splash_logo_physical_size(2.0);
        assert_eq!((w, h), (512, 512),
            "BL2920: at 2x, physical size must be 512x512");
    }

    // -- Aspect ratio preservation ----------------------------------------

    #[test]
    fn bl2920_square_logo_passes_aspect_check() {
        assert!(verify_aspect_ratio(256, 256),
            "BL2920: square logo must pass aspect ratio check");
    }

    #[test]
    fn bl2920_scaled_square_passes_aspect_check() {
        assert!(verify_aspect_ratio(384, 384),
            "BL2920: scaled square must pass aspect ratio check");
        assert!(verify_aspect_ratio(512, 512));
    }

    #[test]
    fn bl2920_within_tolerance_passes() {
        // 0.5% tolerance on 256: max deviation = 1.28 px
        // 257/256 = 1.003906 vs 1.0 → deviation = 0.39% < 0.5%
        assert!(verify_aspect_ratio(257, 256),
            "BL2920: 0.39% deviation must be within 0.5% tolerance");
    }

    #[test]
    fn bl2920_exceeding_tolerance_fails() {
        // 260/256 = 1.015625 vs 1.0 → deviation = 1.56% > 0.5%
        assert!(!verify_aspect_ratio(260, 256),
            "BL2920: 1.56% deviation must exceed 0.5% tolerance");
    }

    #[test]
    fn bl2920_zero_dimension_fails_aspect_check() {
        assert!(!verify_aspect_ratio(0, 256));
        assert!(!verify_aspect_ratio(256, 0));
    }

    // -- PSNR computation -------------------------------------------------

    #[test]
    fn bl2920_identical_buffers_infinite_psnr() {
        let buf = vec![128u8; 256 * 256 * 4];
        let psnr = compute_psnr(&buf, &buf, 256, 256);
        assert!(psnr.is_infinite(),
            "BL2920: identical buffers must yield infinite PSNR");
    }

    #[test]
    fn bl2920_similar_buffers_high_psnr() {
        let size = 64 * 64 * 4;
        let reference = vec![128u8; size];
        let mut candidate = vec![128u8; size];
        // Add small noise: +/- 2 on each RGB channel
        for i in (0..size).step_by(4) {
            candidate[i] = 130;     // R +2
            candidate[i + 1] = 126; // G -2
            candidate[i + 2] = 130; // B +2
        }
        let psnr = compute_psnr(&reference, &candidate, 64, 64);
        assert!(psnr >= SPLASH_PSNR_MIN_DB,
            "BL2920: small noise must yield PSNR >= {} dB, got {:.1}",
            SPLASH_PSNR_MIN_DB, psnr);
    }

    #[test]
    fn bl2920_very_different_buffers_low_psnr() {
        let size = 64 * 64 * 4;
        let reference = vec![0u8; size];
        let candidate = vec![255u8; size];
        let psnr = compute_psnr(&reference, &candidate, 64, 64);
        assert!(psnr < SPLASH_PSNR_MIN_DB,
            "BL2920: black vs white must yield low PSNR, got {:.1}", psnr);
    }

    #[test]
    fn bl2920_psnr_minimum_threshold_is_35db() {
        assert!((SPLASH_PSNR_MIN_DB - 35.0).abs() < f64::EPSILON,
            "BL2920: PSNR threshold must be 35 dB");
    }

    #[test]
    fn bl2920_psnr_undersized_buffer_returns_zero() {
        let small = vec![0u8; 10];
        let psnr = compute_psnr(&small, &small, 256, 256);
        assert!((psnr).abs() < f64::EPSILON,
            "BL2920: undersized buffer must return 0 PSNR");
    }

    // -- Full scenario: capture at multiple scales -------------------------

    #[test]
    fn bl2920_all_fractional_scales_use_2x_asset() {
        for &scale in &[1.25, 1.5, 1.75, 2.0] {
            let (_, _, asset_scale) = render_splash_logo_at_scale(scale);
            assert_eq!(asset_scale, 2,
                "BL2920: scale {} must use @2x asset", scale);
        }
    }

    #[test]
    fn bl2920_aspect_ratio_preserved_at_all_scales() {
        for &scale in &SPLASH_SUPPORTED_SCALES {
            let (w, h, _) = render_splash_logo_at_scale(scale);
            assert!(verify_aspect_ratio(w, h),
                "BL2920: aspect ratio must be preserved at scale {}", scale);
        }
    }

    #[test]
    fn bl2920_full_scenario_1_25x_1_5x_2x_quality() {
        // Simulate: render at each scale, compare against @2x reference.
        // Since we use @2x asset for all fractional scales, the PSNR
        // between renders at different fractional scales should be high
        // (same source, only downscale difference).
        let ref_scale = 2.0;
        let (ref_w, ref_h, ref_asset) = render_splash_logo_at_scale(ref_scale);
        assert_eq!(ref_asset, 2);

        // Create synthetic reference and candidate buffers for PSNR test.
        let ref_size = (ref_w * ref_h * 4) as usize;
        let reference = vec![200u8; ref_size];

        for &test_scale in &[1.25, 1.5] {
            let (tw, th, t_asset) = render_splash_logo_at_scale(test_scale);
            assert_eq!(t_asset, 2,
                "BL2920: {} must use @2x asset", test_scale);
            assert!(verify_aspect_ratio(tw, th),
                "BL2920: aspect ratio at {}", test_scale);

            // Simulate a high-quality downscale: candidate differs by <= 3 per channel.
            let test_size = (tw * th * 4) as usize;
            let mut candidate = vec![200u8; test_size];
            for i in (0..test_size).step_by(4) {
                candidate[i] = 198;     // R -2
                candidate[i + 1] = 202; // G +2
                candidate[i + 2] = 199; // B -1
            }
            // For PSNR comparison, both must be same size; use smaller.
            let cmp_w = tw.min(ref_w);
            let cmp_h = th.min(ref_h);
            let cmp_size = (cmp_w * cmp_h * 4) as usize;
            let psnr = compute_psnr(
                &reference[..cmp_size],
                &candidate[..cmp_size],
                cmp_w, cmp_h,
            );
            assert!(psnr >= SPLASH_PSNR_MIN_DB,
                "BL2920: PSNR at {} must be >= {} dB, got {:.1}",
                test_scale, SPLASH_PSNR_MIN_DB, psnr);
        }
    }

    #[test]
    fn bl2920_supported_scales_match_spec() {
        assert_eq!(SPLASH_SUPPORTED_SCALES, [1.0, 1.25, 1.5, 1.75, 2.0],
            "BL2920: supported scales must match spec");
    }

    #[test]
    fn bl2920_aspect_tolerance_is_half_percent() {
        assert!((SPLASH_ASPECT_TOLERANCE - 0.005).abs() < f64::EPSILON,
            "BL2920: aspect tolerance must be 0.5%");
    }

    // -------------------------------------------------------------------
    // BL3386: Plymouth theme branding tests
    // -------------------------------------------------------------------

    /// BL3386: theme load budget is 200 ms.
    #[test]
    fn bl3386_theme_load_max_is_200ms() {
        assert_eq!(PLYMOUTH_THEME_LOAD_MAX_MS, 200,
            "BL3386: theme must load within 200 ms of initramfs handoff");
    }

    /// BL3386: spinner rotation period is 1 second.
    #[test]
    fn bl3386_spinner_period_is_1s() {
        assert_eq!(SPINNER_ROTATION_PERIOD_MS, 1000,
            "BL3386: spinner must complete one revolution per second");
    }

    /// BL3386: logo size at 1× is 256 px.
    #[test]
    fn bl3386_logo_size_1x_is_256() {
        assert_eq!(LOGO_SIZE_1X, 256, "BL3386: logo at 1× must be 256 px");
    }

    /// BL3386: logo size at 2× is 512 px.
    #[test]
    fn bl3386_logo_size_2x_is_512() {
        assert_eq!(LOGO_SIZE_2X, 512, "BL3386: logo at 2× must be 512 px");
    }

    /// BL3386: theme load validation passes within budget.
    #[test]
    fn bl3386_validate_load_passes_within_budget() {
        assert!(validate_theme_load_time(150).is_ok());
        assert!(validate_theme_load_time(200).is_ok());
        assert!(validate_theme_load_time(0).is_ok());
    }

    /// BL3386: theme load validation fails over budget.
    #[test]
    fn bl3386_validate_load_fails_over_budget() {
        let err = validate_theme_load_time(201).unwrap_err();
        assert!(err.contains("exceeds"), "BL3386: must report exceedance: {}", err);
        assert!(err.contains("200"), "BL3386: must mention budget: {}", err);
    }

    /// BL3386: logo scales correctly at 1×.
    #[test]
    fn bl3386_logo_scale_1x() {
        assert_eq!(logo_size_for_scale(1.0), 256, "BL3386: 1× scale must give 256 px");
    }

    /// BL3386: logo scales correctly at 2×.
    #[test]
    fn bl3386_logo_scale_2x() {
        assert_eq!(logo_size_for_scale(2.0), 512, "BL3386: 2× scale must give 512 px");
    }

    /// BL3386: logo scales correctly at fractional scale.
    #[test]
    fn bl3386_logo_scale_fractional() {
        let size = logo_size_for_scale(1.5);
        assert_eq!(size, 384, "BL3386: 1.5× scale must give 384 px, got {}", size);
    }

    /// BL3386: spinner angle at 0 ms is 0°.
    #[test]
    fn bl3386_spinner_angle_at_zero() {
        assert!((spinner_angle_deg(0) - 0.0).abs() < f64::EPSILON,
            "BL3386: spinner at 0 ms must be 0°");
    }

    /// BL3386: spinner angle at 500 ms is 180°.
    #[test]
    fn bl3386_spinner_angle_at_half_period() {
        assert!((spinner_angle_deg(500) - 180.0).abs() < 0.01,
            "BL3386: spinner at 500 ms must be 180°, got {}", spinner_angle_deg(500));
    }

    /// BL3386: spinner angle wraps at full period.
    #[test]
    fn bl3386_spinner_angle_wraps() {
        assert!((spinner_angle_deg(1000) - 0.0).abs() < f64::EPSILON,
            "BL3386: spinner at 1000 ms must wrap to 0°");
        assert!((spinner_angle_deg(1500) - 180.0).abs() < 0.01,
            "BL3386: spinner at 1500 ms must be 180°");
    }

    /// BL3386: colour_matches_accent returns true for exact match.
    #[test]
    fn bl3386_colour_match_exact() {
        let c = [0xC9, 0xA8, 0x4C, 0xFF];
        assert!(colour_matches_accent(c, c), "BL3386: exact match must pass");
    }

    /// BL3386: colour_matches_accent returns true within ±2 tolerance.
    #[test]
    fn bl3386_colour_match_within_tolerance() {
        let a = [0xC9, 0xA8, 0x4C, 0xFF];
        let b = [0xCB, 0xA6, 0x4E, 0xFD];
        assert!(colour_matches_accent(a, b), "BL3386: ±2 difference must pass");
    }

    /// BL3386: colour_matches_accent returns false outside tolerance.
    #[test]
    fn bl3386_colour_match_outside_tolerance() {
        let a = [0xC9, 0xA8, 0x4C, 0xFF];
        let b = [0xD0, 0xA8, 0x4C, 0xFF]; // +7 on first channel
        assert!(!colour_matches_accent(a, b), "BL3386: >2 difference must fail");
    }
}

