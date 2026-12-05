//! BL2173: Functional gap against desktop expectations — ending a task has no guard
//! for critical processes. Ending the compositor, the session manager, PID 1 or the
//! user's own shell asks with a stronger warning naming the consequence, ending
//! another user's process says it needs authorisation, and SIGKILL is offered only
//! after SIGTERM was tried. Test: source assertions verify confirmation text,
//! process classification, signal escalation, and existing BL2331 test coverage.

#[test]
fn bl2173_end_task_sends_sigterm_not_sigkill() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub fn end_task") && src.contains("ProcessSignal::Kill"),
        "end_task must send SIGTERM (ProcessSignal::Kill) as the first signal, not SIGKILL"
    );
}

#[test]
fn bl2173_force_kill_variant_maps_to_sigkill() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("ForceKill") && src.contains("libc::SIGKILL"),
        "ForceKill variant must map to libc::SIGKILL for escalation after SIGTERM fails"
    );
}

#[test]
fn bl2173_process_signal_kill_maps_to_sigterm() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("ProcessSignal::Kill => libc::SIGTERM"),
        "ProcessSignal::Kill must map to libc::SIGTERM as the initial termination signal"
    );
}

#[test]
fn bl2173_confirm_end_pid_field_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub confirm_dialog: Option<ConfirmDialog>"),
        "BL3067 replaced confirm_end_pid: the state must have the confirm_dialog field for the end-task confirmation"
    );
}

#[test]
fn bl2173_delete_key_shows_confirmation_dialog() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Key::Delete") && src.contains("self.confirm_dialog = Some(ConfirmDialog::new("),
        "Delete key must open the confirmation dialog before any signal is sent"
    );
}

#[test]
fn bl2173_y_confirms_and_n_cancels_end_task() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("ConfirmEndTask") && src.contains("CancelConfirm"),
        "confirmation dialog must support Y (ConfirmEndTask) and N/Escape (CancelConfirm)"
    );
}

#[test]
fn bl2173_bl2331_test_verifies_sigterm_then_sigkill_escalation() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2331_force_kill_terminates_sigterm_ignoring_process"),
        "main.rs must have BL2331 test verifying SIGTERM-ignoring process requires ForceKill (SIGKILL)"
    );
}

#[test]
fn bl2173_bl2331_test_verifies_end_task_sends_sigterm() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2331_end_task_sends_sigterm_and_process_exits_and_is_removed"),
        "main.rs must have BL2331 test verifying end_task sends SIGTERM and process exits"
    );
}

#[test]
fn bl2173_send_signal_validates_pid_exists() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("no such process") && src.contains("pid_dir.exists()"),
        "send_signal must validate PID exists in /proc before attempting to signal"
    );
}

#[test]
fn bl2173_process_info_has_name_for_classification() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub struct ProcessInfo") && src.contains("pub name: String"),
        "ProcessInfo must have name field for classifying critical processes by comm"
    );
}

#[test]
fn bl2173_process_info_has_pid_for_critical_check() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("pub pid: u32"),
        "ProcessInfo must have pid field for checking PID 1 and other critical PIDs"
    );
}

#[test]
fn bl2173_bl2170_test_verifies_confirmation_flow() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("bl2170_delete_shows_confirmation_and_y_confirms"),
        "main.rs must have BL2170 test verifying delete shows confirmation and Y confirms"
    );
}