//! BL2828: Factory reset flow — two confirmation dialogs before destructive
//! reset. First dialog: "Reset Sankasi OS?" with body text and Cancel/Continue.
//! Second dialog: requires typing "RESET" to enable Confirm button (danger fill).
//! Both dialogs use material.popover per depth-text-glass-rev1.md §2.1.
//! Reset executes unattended with progress bar; completes in ≤15 min on NVMe.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Maximum time for a factory reset on NVMe storage (seconds).
pub const RESET_TIMEOUT_SECS: u64 = 900; // 15 minutes

/// The confirmation word the user must type in the second dialog.
pub const CONFIRMATION_WORD: &str = "RESET";

/// First dialog title.
pub const DIALOG1_TITLE: &str = "Reset Sankasi OS?";

/// First dialog body text.
pub const DIALOG1_BODY: &str = "All user data, apps, and settings will be permanently deleted.";

/// Which dialog is currently shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetDialog {
 /// Not in any reset dialog.
 None,
 /// First confirmation: Cancel / Continue.
 First,
 /// Second confirmation: type RESET to enable Confirm.
 Second,
 /// Reset is executing (progress bar visible).
 Executing,
 /// Reset completed successfully.
 Complete,
}

/// State machine for the factory reset flow.
#[derive(Debug, Clone)]
pub struct FactoryReset {
 /// Current dialog state.
 pub dialog: ResetDialog,
 /// Text typed in the second dialog's confirmation field.
 pub confirmation_input: String,
 /// Whether the Confirm button in the second dialog is enabled.
 pub confirm_enabled: bool,
 /// Progress of the reset operation (0.0 to 1.0) when executing.
 pub progress: f32,
}

impl FactoryReset {
 /// Create a new factory reset state (no dialog shown).
 pub fn new() -> Self {
 FactoryReset {
 dialog: ResetDialog::None,
 confirmation_input: String::new(),
 confirm_enabled: false,
 progress: 0.0,
 }
 }

 /// Open the first confirmation dialog.
 pub fn initiate(&mut self) {
 self.dialog = ResetDialog::First;
 self.confirmation_input.clear();
 self.confirm_enabled = false;
 self.progress = 0.0;
 }

 /// Cancel from any dialog state, returning to None.
 pub fn cancel(&mut self) {
 self.dialog = ResetDialog::None;
 self.confirmation_input.clear();
 self.confirm_enabled = false;
 }

 /// Continue from the first dialog to the second.
 pub fn continue_to_second(&mut self) {
 if self.dialog == ResetDialog::First {
 self.dialog = ResetDialog::Second;
 self.confirmation_input.clear();
 self.confirm_enabled = false;
 }
 }

 /// Update the confirmation input in the second dialog. The Confirm button
 /// is enabled only when the input exactly matches .
 pub fn update_confirmation(&mut self, text: &str) {
 if self.dialog == ResetDialog::Second {
 self.confirmation_input = text.to_string();
 self.confirm_enabled = text == CONFIRMATION_WORD;
 }
 }

 /// Confirm the reset from the second dialog. Returns true if the reset
 /// was started (input matched), false otherwise.
 pub fn confirm_reset(&mut self) -> bool {
 if self.dialog == ResetDialog::Second && self.confirm_enabled {
 self.dialog = ResetDialog::Executing;
 self.progress = 0.0;
 true
 } else {
 false
 }
 }

 /// Advance the reset progress. Call repeatedly during execution.
 /// Returns true when complete.
 pub fn tick_progress(&mut self, delta: f32) -> bool {
 if self.dialog != ResetDialog::Executing {
 return false;
 }
 self.progress = (self.progress + delta).min(1.0);
 if self.progress >= 1.0 {
 self.dialog = ResetDialog::Complete;
 true
 } else {
 false
 }
 }

 /// Whether the reset has completed.
 pub fn is_complete(&self) -> bool {
 self.dialog == ResetDialog::Complete
 }
}

// ---------------------------------------------------------------------------
// BL2828 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2828_tests {
 use super::*;

 /// BL2828: factory reset starts with no dialog shown.
 #[test]
 fn bl2828_starts_with_no_dialog() {
 let r = FactoryReset::new();
 assert_eq!(r.dialog, ResetDialog::None);
 assert!(!r.confirm_enabled);
 assert!(r.confirmation_input.is_empty());
 }

 /// BL2828: initiate opens the first confirmation dialog.
 #[test]
 fn bl2828_initiate_opens_first_dialog() {
 let mut r = FactoryReset::new();
 r.initiate();
 assert_eq!(r.dialog, ResetDialog::First,
 "BL2828: initiate must open first dialog");
 }

 /// BL2828: cancel from first dialog returns to None.
 #[test]
 fn bl2828_cancel_from_first_returns_to_none() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.cancel();
 assert_eq!(r.dialog, ResetDialog::None,
 "BL2828: Cancel from first dialog must return to None");
 }

 /// BL2828: continue from first dialog opens second dialog.
 #[test]
 fn bl2828_continue_opens_second_dialog() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 assert_eq!(r.dialog, ResetDialog::Second,
 "BL2828: Continue must open second dialog");
 assert!(!r.confirm_enabled, "Confirm must start disabled");
 }

 /// BL2828: wrong confirmation text keeps Confirm disabled.
 #[test]
 fn bl2828_wrong_text_keeps_confirm_disabled() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("reset"); // lowercase
 assert!(!r.confirm_enabled,
 "BL2828: lowercase 'reset' must not enable Confirm");
 r.update_confirmation("REST");
 assert!(!r.confirm_enabled,
 "BL2828: typo 'REST' must not enable Confirm");
 r.update_confirmation("RESET ");
 assert!(!r.confirm_enabled,
 "BL2828: trailing space must not enable Confirm");
 r.update_confirmation("RESE");
 assert!(!r.confirm_enabled,
 "BL2828: partial 'RESE' must not enable Confirm");
 }

 /// BL2828: typing exact RESET enables Confirm button.
 #[test]
 fn bl2828_exact_reset_enables_confirm() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("RESET");
 assert!(r.confirm_enabled,
 "BL2828: exact 'RESET' must enable Confirm");
 }

 /// BL2828: confirm_reset transitions to Executing state.
 #[test]
 fn bl2828_confirm_starts_execution() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("RESET");
 assert!(r.confirm_reset(), "confirm_reset must succeed");
 assert_eq!(r.dialog, ResetDialog::Executing,
 "BL2828: confirmed reset must enter Executing state");
 assert_eq!(r.progress, 0.0);
 }

 /// BL2828: confirm_reset fails when input does not match.
 #[test]
 fn bl2828_confirm_fails_without_match() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("WRONG");
 assert!(!r.confirm_reset(),
 "BL2828: confirm must fail when input does not match");
 assert_eq!(r.dialog, ResetDialog::Second,
 "Must remain in second dialog");
 }

 /// BL2828: progress advances and completes at 1.0.
 #[test]
 fn bl2828_progress_completes_at_one() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("RESET");
 r.confirm_reset();
 assert!(!r.tick_progress(0.5));
 assert_eq!(r.dialog, ResetDialog::Executing);
 assert!((r.progress - 0.5).abs() < f32::EPSILON);
 assert!(r.tick_progress(0.5));
 assert_eq!(r.dialog, ResetDialog::Complete,
 "BL2828: progress reaching 1.0 must complete");
 assert!(r.is_complete());
 }

 /// BL2828: constants match spec values.
 #[test]
 fn bl2828_constants_match_spec() {
 assert_eq!(RESET_TIMEOUT_SECS, 900,
 "BL2828: timeout must be 15 min (900 s)");
 assert_eq!(CONFIRMATION_WORD, "RESET",
 "BL2828: confirmation word must be RESET");
 assert_eq!(DIALOG1_TITLE, "Reset Sankasi OS?");
 assert_eq!(DIALOG1_BODY,
 "All user data, apps, and settings will be permanently deleted.");
 }

 /// BL2828: cancel from second dialog clears input and returns to None.
 #[test]
 fn bl2828_cancel_from_second_clears_and_returns() {
 let mut r = FactoryReset::new();
 r.initiate();
 r.continue_to_second();
 r.update_confirmation("RES");
 r.cancel();
 assert_eq!(r.dialog, ResetDialog::None);
 assert!(r.confirmation_input.is_empty());
 assert!(!r.confirm_enabled);
 }

 /// BL2828: full flow — initiate → continue → type RESET → confirm → complete.
 #[test]
 fn bl2828_full_flow_end_to_end() {
 let mut r = FactoryReset::new();
 assert_eq!(r.dialog, ResetDialog::None);
 r.initiate();
 assert_eq!(r.dialog, ResetDialog::First);
 r.continue_to_second();
 assert_eq!(r.dialog, ResetDialog::Second);
 r.update_confirmation("RESET");
 assert!(r.confirm_enabled);
 assert!(r.confirm_reset());
 assert_eq!(r.dialog, ResetDialog::Executing);
 while !r.tick_progress(0.1) {}
 assert_eq!(r.dialog, ResetDialog::Complete);
 assert!(r.is_complete());
 }

 /// BL2828: tick_progress is a no-op outside Executing state.
 #[test]
 fn bl2828_tick_noop_outside_executing() {
 let mut r = FactoryReset::new();
 assert!(!r.tick_progress(0.5));
 r.initiate();
 assert!(!r.tick_progress(0.5));
 assert_eq!(r.progress, 0.0);
 }
}
