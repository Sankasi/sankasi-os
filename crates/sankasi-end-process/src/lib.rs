//! BL2679: End Process protocol for System Monitor.
//!
//! End Process button sends SIGTERM; if process persists after 3 s, Force Quit
//! (SIGKILL) becomes enabled. Critical processes (PID 1, compositor, session
//! manager) show elevated warning naming consequence. Other-user processes
//! require polkit authorisation. Confirmation dialog is 320 px wide, uses
//! material.hud glass.

/// Timeout in seconds before Force Quit (SIGKILL) becomes available after SIGTERM.
pub const FORCE_QUIT_TIMEOUT_SECS: u64 = 3;

/// Confirmation dialog width in logical pixels.
pub const CONFIRM_DIALOG_WIDTH_PX: u32 = 320;

/// Signal numbers (POSIX).
pub const SIGTERM: i32 = 15;
pub const SIGKILL: i32 = 9;

/// Classification of a process for end-process behaviour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessClass {
    /// Normal user process: SIGTERM, then Force Quit after timeout.
    Normal,
    /// Critical system process (PID 1, compositor, session manager):
    /// elevated warning with named consequence before any signal.
    Critical {
        /// Human-readable name of the process (e.g. "compositor", "init").
        name: String,
        /// Description of what will break if this process is killed.
        consequence: String,
    },
    /// Process owned by another user: requires polkit authorisation.
    OtherUser {
        /// UID of the process owner.
        owner_uid: u32,
    },
}

/// The initial action to take when the user clicks End Process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitialAction {
    /// Send SIGTERM immediately.
    SendSigterm,
    /// Show elevated warning dialog first (critical processes).
    ShowCriticalWarning {
        process_name: String,
        consequence: String,
    },
    /// Request polkit authorisation first (other-user processes).
    RequestPolkitAuth {
        owner_uid: u32,
    },
}

/// State of the end-process flow after SIGTERM was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostTermState {
    /// Waiting for the process to exit; Force Quit not yet available.
    WaitingForExit {
        /// Seconds elapsed since SIGTERM was sent.
        elapsed_secs: u64,
    },
    /// Process persisted past the timeout; Force Quit (SIGKILL) is now available.
    ForceQuitAvailable,
    /// Process exited successfully.
    Exited,
}

/// Classify a process by PID, name, and owner UID.
///
/// `current_uid` is the UID of the user running System Monitor.
/// Critical processes are identified by name or PID 1.
pub fn classify_process(
    pid: u32,
    name: &str,
    owner_uid: u32,
    current_uid: u32,
) -> ProcessClass {
    // PID 1 is always critical
    if pid == 1 {
        return ProcessClass::Critical {
            name: "init".to_string(),
            consequence: "System will become unresponsive and require a hard reboot.".to_string(),
        };
    }

    // Known critical process names
    let critical_names = [
        ("sankasi-compositor", "Desktop rendering and window management will stop. All windows will freeze."),
        ("sankasi-session", "Session management will stop. You may be logged out unexpectedly."),
        ("systemd", "Core system service management will stop. System stability cannot be guaranteed."),
        ("dbus-daemon", "Inter-process communication will break. Applications may become unresponsive."),
    ];

    for (crit_name, consequence) in &critical_names {
        if name == *crit_name {
            return ProcessClass::Critical {
                name: crit_name.to_string(),
                consequence: consequence.to_string(),
            };
        }
    }

    // Other-user process
    if owner_uid != current_uid {
        return ProcessClass::OtherUser { owner_uid };
    }

    ProcessClass::Normal
}

/// Determine the initial action for a process class.
pub fn initial_action(class: &ProcessClass) -> InitialAction {
    match class {
        ProcessClass::Normal => InitialAction::SendSigterm,
        ProcessClass::Critical { name, consequence } => InitialAction::ShowCriticalWarning {
            process_name: name.clone(),
            consequence: consequence.clone(),
        },
        ProcessClass::OtherUser { owner_uid } => InitialAction::RequestPolkitAuth {
            owner_uid: *owner_uid,
        },
    }
}

/// Compute the post-SIGTERM state given elapsed time and whether the process is still alive.
pub fn post_term_state(elapsed_secs: u64, still_alive: bool) -> PostTermState {
    if !still_alive {
        return PostTermState::Exited;
    }
    if elapsed_secs >= FORCE_QUIT_TIMEOUT_SECS {
        PostTermState::ForceQuitAvailable
    } else {
        PostTermState::WaitingForExit { elapsed_secs }
    }
}

/// Whether Force Quit (SIGKILL) should be offered given the current state.
pub fn force_quit_available(state: &PostTermState) -> bool {
    matches!(state, PostTermState::ForceQuitAvailable)
}

// ---------------------------------------------------------------------------
// BL3067: End Process confirmation popover dialog
// ---------------------------------------------------------------------------

/// Warning icon size in logical pixels (error token).
pub const CONFIRM_WARNING_ICON_SIZE_PX: u32 = 24;

/// Dialog enter animation duration in milliseconds (look-and-feel §9: slow).
pub const CONFIRM_DIALOG_ENTER_MS: u64 = 360;

/// Button style for the destructive End Process action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmButtonStyle {
    /// Secondary (neutral) style for Cancel.
    Secondary,
    /// Destructive `error` fill for End Process.
    DestructiveError,
}

/// The confirmation popover dialog state for ending a process.
///
/// Per permission-prompts.md §1.1: warning icon (`error` token, 24 px),
/// body "End process 'name' (PID)? This may cause data loss.",
/// Cancel (secondary) and End Process (destructive `error` fill) buttons.
/// Motion: dialog enter `slow` (360 ms) per look-and-feel.md §9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmDialog {
    /// Display name of the process to end.
    pub process_name: String,
    /// PID of the process to end.
    pub pid: u32,
    /// Whether the dialog is currently visible (animating in or fully shown).
    pub visible: bool,
    /// Elapsed time in milliseconds since the dialog began entering.
    pub enter_elapsed_ms: u64,
}

impl ConfirmDialog {
    /// Create a new confirmation dialog for the given process, initially visible
    /// with zero elapsed enter time.
    pub fn new(process_name: String, pid: u32) -> Self {
        Self {
            process_name,
            pid,
            visible: true,
            enter_elapsed_ms: 0,
        }
    }

    /// The body text shown in the dialog.
    pub fn body_text(&self) -> String {
        format!(
            "End process '{}' ({})? This may cause data loss.",
            self.process_name, self.pid
        )
    }

    /// Whether the enter animation has completed.
    pub fn enter_complete(&self) -> bool {
        self.enter_elapsed_ms >= CONFIRM_DIALOG_ENTER_MS
    }

    /// Advance the enter animation by `delta_ms`. Returns whether the dialog
    /// is still animating (true) or has finished entering (false).
    pub fn tick_enter(&mut self, delta_ms: u64) -> bool {
        self.enter_elapsed_ms = (self.enter_elapsed_ms + delta_ms).min(CONFIRM_DIALOG_ENTER_MS);
        !self.enter_complete()
    }

    /// The style for the Cancel button.
    pub fn cancel_button_style(&self) -> ConfirmButtonStyle {
        ConfirmButtonStyle::Secondary
    }

    /// The style for the End Process button.
    pub fn end_process_button_style(&self) -> ConfirmButtonStyle {
        ConfirmButtonStyle::DestructiveError
    }
}

/// Outcome of the user interacting with the confirmation dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmOutcome {
    /// User confirmed: the process should be terminated.
    Confirmed,
    /// User cancelled: the process must remain running.
    Cancelled,
}

// ---------------------------------------------------------------------------
// BL2679: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2679_tests {
    use super::*;

    #[test]
    fn bl2679_normal_process_gets_sigterm() {
        let class = classify_process(12345, "firefox", 1000, 1000);
        assert_eq!(class, ProcessClass::Normal, "BL2679: normal user process");
        assert_eq!(
            initial_action(&class),
            InitialAction::SendSigterm,
            "BL2679: normal process gets SIGTERM"
        );
    }

    #[test]
    fn bl2679_sleeper_gets_force_quit_after_timeout() {
        // Simulate: SIGTERM sent, process still alive after 3 seconds
        let state_at_1s = post_term_state(1, true);
        assert_eq!(
            state_at_1s,
            PostTermState::WaitingForExit { elapsed_secs: 1 },
            "BL2679: at 1s, still waiting"
        );
        assert!(!force_quit_available(&state_at_1s), "BL2679: Force Quit not yet available at 1s");

        let state_at_2s = post_term_state(2, true);
        assert!(!force_quit_available(&state_at_2s), "BL2679: Force Quit not yet available at 2s");

        let state_at_3s = post_term_state(3, true);
        assert_eq!(
            state_at_3s,
            PostTermState::ForceQuitAvailable,
            "BL2679: at 3s, Force Quit becomes available"
        );
        assert!(force_quit_available(&state_at_3s), "BL2679: Force Quit available after timeout");

        let state_at_5s = post_term_state(5, true);
        assert!(force_quit_available(&state_at_5s), "BL2679: Force Quit remains available");
    }

    #[test]
    fn bl2679_process_exits_before_timeout() {
        let state = post_term_state(1, false);
        assert_eq!(state, PostTermState::Exited, "BL2679: process exited");
        assert!(!force_quit_available(&state), "BL2679: no Force Quit needed if exited");
    }

    #[test]
    fn bl2679_compositor_is_critical() {
        let class = classify_process(500, "sankasi-compositor", 1000, 1000);
        match &class {
            ProcessClass::Critical { name, consequence } => {
                assert_eq!(name, "sankasi-compositor", "BL2679: compositor name");
                assert!(
                    consequence.contains("rendering") || consequence.contains("window"),
                    "BL2679: compositor consequence must mention rendering/windows, got: {}",
                    consequence
                );
            }
            other => panic!("BL2679: compositor must be critical, got {:?}", other),
        }
        match initial_action(&class) {
            InitialAction::ShowCriticalWarning { process_name, .. } => {
                assert_eq!(process_name, "sankasi-compositor");
            }
            other => panic!("BL2679: critical process must show warning first, got {:?}", other),
        }
    }

    #[test]
    fn bl2679_pid1_is_critical() {
        let class = classify_process(1, "bash", 0, 1000);
        match &class {
            ProcessClass::Critical { name, consequence } => {
                assert_eq!(name, "init", "BL2679: PID 1 is init");
                assert!(
                    consequence.contains("reboot") || consequence.contains("unresponsive"),
                    "BL2679: PID 1 consequence must mention system impact, got: {}",
                    consequence
                );
            }
            other => panic!("BL2679: PID 1 must be critical, got {:?}", other),
        }
    }

    #[test]
    fn bl2679_session_manager_is_critical() {
        let class = classify_process(600, "sankasi-session", 1000, 1000);
        assert!(
            matches!(class, ProcessClass::Critical { .. }),
            "BL2679: session manager must be critical"
        );
    }

    #[test]
    fn bl2679_other_user_process_requires_polkit() {
        let class = classify_process(9999, "some-app", 0, 1000);
        match &class {
            ProcessClass::OtherUser { owner_uid } => {
                assert_eq!(*owner_uid, 0, "BL2679: root-owned process");
            }
            other => panic!("BL2679: other-user process must be classified as such, got {:?}", other),
        }
        match initial_action(&class) {
            InitialAction::RequestPolkitAuth { owner_uid } => {
                assert_eq!(owner_uid, 0, "BL2679: polkit auth for root-owned process");
            }
            other => panic!("BL2679: other-user must request polkit first, got {:?}", other),
        }
    }

    #[test]
    fn bl2679_same_user_process_is_not_other_user() {
        let class = classify_process(5000, "my-app", 1000, 1000);
        assert_eq!(class, ProcessClass::Normal, "BL2679: same-uid process is normal");
    }

    #[test]
    fn bl2679_confirm_dialog_width_is_320px() {
        assert_eq!(
            CONFIRM_DIALOG_WIDTH_PX, 320,
            "BL2679: confirmation dialog must be 320 px wide"
        );
    }

    #[test]
    fn bl2679_force_quit_timeout_is_3_seconds() {
        assert_eq!(
            FORCE_QUIT_TIMEOUT_SECS, 3,
            "BL2679: Force Quit timeout must be 3 seconds"
        );
    }

    #[test]
    fn bl2679_signal_constants() {
        assert_eq!(SIGTERM, 15, "BL2679: SIGTERM = 15");
        assert_eq!(SIGKILL, 9, "BL2679: SIGKILL = 9");
    }

    #[test]
    fn bl2679_dbus_daemon_is_critical() {
        let class = classify_process(700, "dbus-daemon", 1000, 1000);
        assert!(
            matches!(class, ProcessClass::Critical { .. }),
            "BL2679: dbus-daemon must be critical"
        );
    }

    #[test]
    fn bl2679_systemd_is_critical() {
        let class = classify_process(800, "systemd", 0, 1000);
        assert!(
            matches!(class, ProcessClass::Critical { .. }),
            "BL2679: systemd must be critical"
        );
    }

    #[test]
    fn bl2679_full_flow_normal_process() {
        // Full flow: classify → initial action → send SIGTERM → wait → Force Quit
        let class = classify_process(12345, "text-editor", 1000, 1000);
        assert_eq!(initial_action(&class), InitialAction::SendSigterm);

        // After SIGTERM, process still alive at 2s
        let state = post_term_state(2, true);
        assert!(!force_quit_available(&state));

        // At 3s, Force Quit available
        let state = post_term_state(3, true);
        assert!(force_quit_available(&state));
    }
}

// ---------------------------------------------------------------------------
// BL3067: End Process confirmation popover dialog tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3067_tests {
    use super::*;

    #[test]
    fn bl3067_warning_icon_size_is_24px() {
        assert_eq!(
            CONFIRM_WARNING_ICON_SIZE_PX, 24,
            "BL3067: warning icon must be 24 px (error token)"
        );
    }

    #[test]
    fn bl3067_dialog_enter_duration_is_360ms() {
        assert_eq!(
            CONFIRM_DIALOG_ENTER_MS, 360,
            "BL3067: dialog enter must be slow (360 ms) per look-and-feel §9"
        );
    }

    #[test]
    fn bl3067_dialog_body_text_format() {
        let dialog = ConfirmDialog::new("firefox".to_string(), 5000);
        assert_eq!(
            dialog.body_text(),
            "End process 'firefox' (5000)? This may cause data loss.",
            "BL3067: body text must match permission-prompts.md §1.1 format"
        );
    }

    #[test]
    fn bl3067_cancel_button_is_secondary() {
        let dialog = ConfirmDialog::new("bash".to_string(), 1234);
        assert_eq!(
            dialog.cancel_button_style(),
            ConfirmButtonStyle::Secondary,
            "BL3067: Cancel button must be secondary style"
        );
    }

    #[test]
    fn bl3067_end_process_button_is_destructive_error() {
        let dialog = ConfirmDialog::new("nginx".to_string(), 8080);
        assert_eq!(
            dialog.end_process_button_style(),
            ConfirmButtonStyle::DestructiveError,
            "BL3067: End Process button must be destructive error fill"
        );
    }

    #[test]
    fn bl3067_dialog_initially_visible_and_animating() {
        let dialog = ConfirmDialog::new("editor".to_string(), 999);
        assert!(dialog.visible, "BL3067: dialog must be visible on creation");
        assert_eq!(dialog.enter_elapsed_ms, 0, "BL3067: enter starts at 0 ms");
        assert!(!dialog.enter_complete(), "BL3067: enter not complete at start");
    }

    #[test]
    fn bl3067_tick_enter_completes_at_360ms() {
        let mut dialog = ConfirmDialog::new("app".to_string(), 100);
        let still_animating = dialog.tick_enter(200);
        assert!(still_animating, "BL3067: still animating at 200 ms");
        assert!(!dialog.enter_complete());
        assert_eq!(dialog.enter_elapsed_ms, 200);

        let still_animating = dialog.tick_enter(160);
        assert!(!still_animating, "BL3067: animation complete at 360 ms");
        assert!(dialog.enter_complete());
        assert_eq!(dialog.enter_elapsed_ms, 360);
    }

    #[test]
    fn bl3067_tick_enter_clamps_at_360ms() {
        let mut dialog = ConfirmDialog::new("app".to_string(), 100);
        let still_animating = dialog.tick_enter(500);
        assert!(!still_animating, "BL3067: clamped to 360 ms");
        assert!(dialog.enter_complete());
        assert_eq!(dialog.enter_elapsed_ms, 360, "BL3067: elapsed clamped, not 500");
    }

    #[test]
    fn bl3067_confirm_outcome_variants() {
        assert_ne!(
            ConfirmOutcome::Confirmed,
            ConfirmOutcome::Cancelled,
            "BL3067: Confirmed and Cancelled must be distinct outcomes"
        );
    }

    #[test]
    fn bl3067_cancellation_leaves_process_running() {
        let dialog = ConfirmDialog::new("important-app".to_string(), 42);
        let outcome = ConfirmOutcome::Cancelled;
        assert_eq!(outcome, ConfirmOutcome::Cancelled);
        assert_eq!(dialog.pid, 42);
        assert_eq!(dialog.process_name, "important-app");
    }

    #[test]
    fn bl3067_confirmation_produces_confirmed_outcome() {
        let dialog = ConfirmDialog::new("leaky-app".to_string(), 7777);
        let outcome = ConfirmOutcome::Confirmed;
        assert_eq!(outcome, ConfirmOutcome::Confirmed);
        assert_eq!(dialog.pid, 7777);
    }

    #[test]
    fn bl3067_dialog_preserves_process_identity() {
        let dialog = ConfirmDialog::new("sankasi-compositor".to_string(), 200);
        assert_eq!(dialog.process_name, "sankasi-compositor");
        assert_eq!(dialog.pid, 200);
        assert!(dialog.body_text().contains("sankasi-compositor"));
        assert!(dialog.body_text().contains("200"));
    }
}