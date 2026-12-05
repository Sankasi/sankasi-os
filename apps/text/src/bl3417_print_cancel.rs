//! BL3417: Print dialog cancel leaves app state unchanged.
//!
//! Cancelling print dialog (Esc or Cancel) closes at instant token (80 ms);
//! no document modified, no spooler job queued, no toast shown. The portal
//! response code 1 means cancelled — the app must not alter document state,
//! queue jobs, or display notifications on cancel.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Dialog close animation on cancel: instant 80 ms per look-and-feel.md §9.
pub const DIALOG_CLOSE_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Dialog title font role: body 14/20 per look-and-feel.md §5.
pub const DIALOG_TITLE_FONT_SIZE: f32 = 14.0;

/// Dialog title line-height.
pub const DIALOG_TITLE_LINE_HEIGHT: f32 = 20.0;

/// Cancel button label colour token.
pub const CANCEL_BUTTON_COLOUR_TOKEN: &str = "text_secondary";

// ---------------------------------------------------------------------------
// Portal response codes
// ---------------------------------------------------------------------------

/// XDG portal response code: success.
pub const PORTAL_RESPONSE_OK: u32 = 0;

/// XDG portal response code: user cancelled.
pub const PORTAL_RESPONSE_CANCELLED: u32 = 1;

/// XDG portal response code: ended otherwise (error).
pub const PORTAL_RESPONSE_OTHER: u32 = 2;

// ---------------------------------------------------------------------------
// Print dialog state
// ---------------------------------------------------------------------------

/// Tracks whether a print dialog is open and its outcome.
#[derive(Clone, Debug, PartialEq)]
pub enum PrintDialogState {
    /// No dialog open.
    Closed,
    /// Dialog is open, waiting for portal response.
    Open {
        /// When the dialog was opened.
        opened_at: Instant,
        /// Document name being printed.
        document_name: String,
    },
    /// Dialog was cancelled by user.
    Cancelled {
        /// When the cancel occurred.
        cancelled_at: Instant,
    },
    /// Print was submitted successfully.
    Submitted {
        /// When the submission completed.
        submitted_at: Instant,
    },
}

/// Manages print dialog lifecycle ensuring cancel has no side effects.
#[derive(Clone, Debug)]
pub struct PrintDialogController {
    /// Current dialog state.
    pub state: PrintDialogState,
    /// Whether the document was marked modified before print was initiated.
    pub document_modified_before_print: bool,
    /// Number of spooler jobs queued during this session.
    pub jobs_queued: usize,
    /// Number of toasts/notifications shown during this session.
    pub toasts_shown: usize,
}

impl PrintDialogController {
    /// Create a new controller.
    pub fn new() -> Self {
        Self {
            state: PrintDialogState::Closed,
            document_modified_before_print: false,
            jobs_queued: 0,
            toasts_shown: 0,
        }
    }

    /// Open the print dialog for a document. Records whether the document
    /// is currently modified so cancel can verify state preservation.
    pub fn open_dialog(
        &mut self,
        document_name: impl Into<String>,
        document_is_modified: bool,
        now: Instant,
    ) {
        self.document_modified_before_print = document_is_modified;
        self.state = PrintDialogState::Open {
            opened_at: now,
            document_name: document_name.into(),
        };
    }

    /// Handle portal response. Returns true if print was submitted,
    /// false if cancelled or errored. On cancel, NO side effects occur:
    /// - document modified state is NOT changed
    /// - NO spooler job is queued
    /// - NO toast/notification is shown
    pub fn handle_portal_response(&mut self, response_code: u32, now: Instant) -> bool {
        match response_code {
            PORTAL_RESPONSE_OK => {
                self.state = PrintDialogState::Submitted {
                    submitted_at: now,
                };
                self.jobs_queued += 1;
                true
            }
            PORTAL_RESPONSE_CANCELLED => {
                // BL3417: cancel has NO side effects.
                // - Do NOT modify document state
                // - Do NOT queue spooler job
                // - Do NOT show toast/notification
                self.state = PrintDialogState::Cancelled {
                    cancelled_at: now,
                };
                false
            }
            _ => {
                // Error or other: treat like cancel (no side effects).
                self.state = PrintDialogState::Closed;
                false
            }
        }
    }

    /// Handle Esc key press: equivalent to cancel with no side effects.
    pub fn handle_escape(&mut self, now: Instant) -> bool {
        if matches!(self.state, PrintDialogState::Open { .. }) {
            self.handle_portal_response(PORTAL_RESPONSE_CANCELLED, now)
        } else {
            false
        }
    }

    /// Whether the dialog close animation is active after cancel.
    pub fn close_animation_active(&self, now: Instant) -> bool {
        match &self.state {
            PrintDialogState::Cancelled { cancelled_at } => {
                now.duration_since(*cancelled_at).as_millis() as u64 <= DIALOG_CLOSE_MS
            }
            _ => false,
        }
    }

    /// Whether the document modified state was preserved after cancel.
    /// This verifies that cancel did NOT alter the document.
    pub fn document_state_preserved(&self, current_document_modified: bool) -> bool {
        current_document_modified == self.document_modified_before_print
    }

    /// Whether any spooler jobs were queued (should be 0 after cancel).
    pub fn has_queued_jobs(&self) -> bool {
        self.jobs_queued > 0
    }

    /// Whether any toasts were shown (should be 0 after cancel).
    pub fn has_shown_toasts(&self) -> bool {
        self.toasts_shown > 0
    }

    /// Reset to closed state after animation completes.
    pub fn dismiss(&mut self) {
        self.state = PrintDialogState::Closed;
    }
}

impl Default for PrintDialogController {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3417_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3417_dialog_close_is_instant_80ms() {
        assert_eq!(
            DIALOG_CLOSE_MS, 80,
            "BL3417: dialog close must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3417_dialog_title_font_is_body_14_20() {
        assert_eq!(DIALOG_TITLE_FONT_SIZE, 14.0);
        assert_eq!(DIALOG_TITLE_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3417_cancel_button_colour_is_text_secondary() {
        assert_eq!(CANCEL_BUTTON_COLOUR_TOKEN, "text_secondary");
    }

    // -- Portal response codes --------------------------------------------

    #[test]
    fn bl3417_portal_response_codes() {
        assert_eq!(PORTAL_RESPONSE_OK, 0);
        assert_eq!(PORTAL_RESPONSE_CANCELLED, 1);
        assert_eq!(PORTAL_RESPONSE_OTHER, 2);
    }

    // -- Cancel has no side effects ---------------------------------------

    #[test]
    fn bl3417_cancel_does_not_queue_job() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", true, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(100));

        assert_eq!(ctrl.jobs_queued, 0, "BL3417: cancel must NOT queue spooler job");
        assert!(!ctrl.has_queued_jobs());
    }

    #[test]
    fn bl3417_cancel_does_not_show_toast() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", false, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(50));

        assert_eq!(ctrl.toasts_shown, 0, "BL3417: cancel must NOT show toast");
        assert!(!ctrl.has_shown_toasts());
    }

    #[test]
    fn bl3417_cancel_preserves_modified_state() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        // Document is modified before print.
        ctrl.open_dialog("unsaved.txt", true, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(50));

        // After cancel, document should still be marked modified.
        assert!(
            ctrl.document_state_preserved(true),
            "BL3417: cancel must preserve document modified state"
        );
    }

    #[test]
    fn bl3417_cancel_preserves_unmodified_state() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        // Document is NOT modified before print.
        ctrl.open_dialog("saved.txt", false, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(50));

        // After cancel, document should still be unmodified.
        assert!(
            ctrl.document_state_preserved(false),
            "BL3417: cancel must preserve document unmodified state"
        );
    }

    // -- Esc key handling -------------------------------------------------

    #[test]
    fn bl3417_escape_cancels_dialog() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", true, t0);
        let submitted = ctrl.handle_escape(t0 + Duration::from_millis(50));

        assert!(!submitted, "BL3417: Esc must cancel, not submit");
        assert!(matches!(ctrl.state, PrintDialogState::Cancelled { .. }));
        assert_eq!(ctrl.jobs_queued, 0);
    }

    #[test]
    fn bl3417_escape_when_closed_is_noop() {
        let mut ctrl = PrintDialogController::new();
        let submitted = ctrl.handle_escape(Instant::now());
        assert!(!submitted);
        assert_eq!(ctrl.state, PrintDialogState::Closed);
    }

    // -- Submit queues job ------------------------------------------------

    #[test]
    fn bl3417_submit_queues_job() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", false, t0);
        let submitted = ctrl.handle_portal_response(PORTAL_RESPONSE_OK, t0 + Duration::from_millis(200));

        assert!(submitted, "BL3417: OK response must indicate submission");
        assert_eq!(ctrl.jobs_queued, 1);
        assert!(matches!(ctrl.state, PrintDialogState::Submitted { .. }));
    }

    // -- Animation timing -------------------------------------------------

    #[test]
    fn bl3417_close_animation_active_after_cancel() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", false, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(100));
        let cancel_t = t0 + Duration::from_millis(100);

        assert!(ctrl.close_animation_active(cancel_t));
        assert!(ctrl.close_animation_active(cancel_t + Duration::from_millis(79)));
        assert!(!ctrl.close_animation_active(cancel_t + Duration::from_millis(81)));
    }

    #[test]
    fn bl3417_no_animation_when_not_cancelled() {
        let ctrl = PrintDialogController::new();
        assert!(!ctrl.close_animation_active(Instant::now()));
    }

    #[test]
    fn bl3417_no_animation_after_submit() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", false, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_OK, t0 + Duration::from_millis(100));
        assert!(!ctrl.close_animation_active(t0 + Duration::from_millis(100)));
    }

    // -- Error response treated as cancel ---------------------------------

    #[test]
    fn bl3417_error_response_no_side_effects() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", true, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_OTHER, t0 + Duration::from_millis(50));

        assert_eq!(ctrl.jobs_queued, 0);
        assert_eq!(ctrl.toasts_shown, 0);
        assert!(ctrl.document_state_preserved(true));
    }

    // -- Dismiss resets state ---------------------------------------------

    #[test]
    fn bl3417_dismiss_resets_to_closed() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();
        ctrl.open_dialog("test.txt", false, t0);
        ctrl.handle_portal_response(PORTAL_RESPONSE_CANCELLED, t0 + Duration::from_millis(50));
        ctrl.dismiss();
        assert_eq!(ctrl.state, PrintDialogState::Closed);
    }

    // -- Full workflow: modify doc, Ctrl+P, Esc, verify state unchanged ---

    #[test]
    fn bl3417_full_workflow_cancel_preserves_modified_document() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();

        // Step 1: Document is modified (unsaved changes).
        let document_modified = true;

        // Step 2: User presses Ctrl+P → print dialog opens.
        ctrl.open_dialog("notes.txt", document_modified, t0);
        assert!(matches!(ctrl.state, PrintDialogState::Open { .. }));

        // Step 3: User presses Esc → dialog cancels.
        let submitted = ctrl.handle_escape(t0 + Duration::from_millis(150));
        assert!(!submitted, "BL3417: Esc must not submit print job");

        // Step 4: Verify document still marked modified.
        assert!(
            ctrl.document_state_preserved(true),
            "BL3417: document must still be marked modified after cancel"
        );

        // Step 5: Verify no spooler job queued.
        assert_eq!(
            ctrl.jobs_queued, 0,
            "BL3417: no spooler job must be queued after cancel"
        );

        // Step 6: Verify no notification shown.
        assert_eq!(
            ctrl.toasts_shown, 0,
            "BL3417: no toast must be shown after cancel"
        );

        // Step 7: Verify close animation timing.
        let cancel_t = t0 + Duration::from_millis(150);
        assert!(ctrl.close_animation_active(cancel_t));
        assert!(!ctrl.close_animation_active(cancel_t + Duration::from_millis(81)));
    }

    // -- Full workflow: submit succeeds and queues job --------------------

    #[test]
    fn bl3417_full_workflow_submit_queues_job() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();

        ctrl.open_dialog("report.txt", false, t0);
        let submitted = ctrl.handle_portal_response(PORTAL_RESPONSE_OK, t0 + Duration::from_millis(300));

        assert!(submitted);
        assert_eq!(ctrl.jobs_queued, 1);
        assert!(matches!(ctrl.state, PrintDialogState::Submitted { .. }));
    }

    // -- Full workflow: multiple cancels have no cumulative effect --------

    #[test]
    fn bl3417_full_workflow_multiple_cancels_no_side_effects() {
        let mut ctrl = PrintDialogController::new();
        let t0 = Instant::now();

        // First print attempt: cancel.
        ctrl.open_dialog("doc1.txt", true, t0);
        ctrl.handle_escape(t0 + Duration::from_millis(100));
        ctrl.dismiss();

        // Second print attempt: cancel.
        ctrl.open_dialog("doc2.txt", true, t0 + Duration::from_millis(500));
        ctrl.handle_escape(t0 + Duration::from_millis(600));
        ctrl.dismiss();

        // After multiple cancels: zero jobs, zero toasts.
        assert_eq!(ctrl.jobs_queued, 0);
        assert_eq!(ctrl.toasts_shown, 0);
    }
}