//! BL2178: polkit dialog must be fully keyboard-driven.
//!
//! Headless tests verify:
//! 1. Initial focus is in the password field (dialog accepts typing immediately).
//! 2. Enter (keycode 28) authenticates when a password is typed.
//! 3. Escape (keycode 1) cancels the dialog.
//! 4. Tab (keycode 15) cycles identity when multiple identities exist.
//! 5. Cancel and Authenticate buttons are laid out left-to-right (Cancel first).
//! 6. Dialog outcome is set after cancel or successful authentication.
//! 7. Password field starts empty and accepts input without prior focus change.
//! 8. Busy state blocks further input until the attempt finishes.
//!
//! Evidence: coordinator assignment BL2178.
//! Spec: docs/design/look-and-feel.md §System Dialogs.

use sankasi_polkit_agent::dialog::{AuthRequest, Dialog, Identity, Outcome};
use sankasi_polkit_agent::helper::{AttemptResult, ScriptedHelper};
use sankasi_polkit_agent::ui::{compute, Fonts, Layout};

fn make_request(identities: Vec<Identity>) -> AuthRequest {
    AuthRequest {
        action_id: "org.freedesktop.packagekit.package-install".into(),
        message: "Authentication is required to install software".into(),
        icon_name: String::new(),
        cookie: "bl2178-test".into(),
        identities,
    }
}

fn single_identity() -> Vec<Identity> {
    vec![Identity { uid: 1000, name: "robin".into() }]
}

fn two_identities() -> Vec<Identity> {
    vec![
        Identity { uid: 1000, name: "robin".into() },
        Identity { uid: 0, name: "root".into() },
    ]
}

/// BL2178: dialog accepts typing immediately — password field has implicit initial focus.
#[test]
fn bl2178_initial_focus_is_password_field() {
    let mut d = Dialog::new(make_request(single_identity()));
    // No explicit focus-set call needed; typing works from construction.
    assert_eq!(d.typed_len(), 0, "password field starts empty");
    d.type_text("secret");
    assert_eq!(d.typed_len(), 6, "typing works without any prior focus change");
    assert!(d.error.is_none(), "no error on fresh dialog");
    assert!(!d.busy, "not busy on fresh dialog");
}

/// BL2178: Enter (keycode 28) submits authentication when password is typed.
#[test]
fn bl2178_enter_authenticates_with_password() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.type_text("right");
    // Simulate Enter key (keycode 28) — submit() returns Some(Submit).
    let submit = d.submit();
    assert!(submit.is_some(), "Enter must submit when password is typed");
    let s = submit.unwrap();
    assert_eq!(s.username, "robin");
    assert_eq!(s.password, "right");
    assert!(d.busy, "dialog must be busy after submit");

    // Simulate helper success → outcome is Authenticated.
    d.finish_attempt(AttemptResult::Success);
    assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
    assert!(!d.busy, "busy cleared after attempt finishes");
}

/// BL2178: Enter does nothing when password field is empty.
#[test]
fn bl2178_enter_does_nothing_when_empty() {
    let mut d = Dialog::new(make_request(single_identity()));
    assert!(d.submit().is_none(), "Enter must not submit with empty password");
    assert!(!d.busy, "must not enter busy state on empty submit");
    assert!(d.outcome().is_none(), "dialog stays open");
}

/// BL2178: Escape (keycode 1) cancels the dialog.
#[test]
fn bl2178_escape_cancels_dialog() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.type_text("half-typed");
    // Simulate Escape key (keycode 1) — cancel().
    d.cancel();
    assert_eq!(d.outcome(), Some(&Outcome::Cancelled));
    assert_eq!(d.typed_len(), 0, "cancel wipes typed password");
    assert!(d.submit().is_none(), "nothing more after cancelling");
}

/// BL2178: Escape cancels even with no text typed.
#[test]
fn bl2178_escape_cancels_from_empty_state() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.cancel();
    assert_eq!(d.outcome(), Some(&Outcome::Cancelled));
}

/// BL2178: Tab (keycode 15) cycles identity when multiple identities exist.
#[test]
fn bl2178_tab_cycles_identity_with_multiple_identities() {
    let mut d = Dialog::new(make_request(two_identities()));
    assert_eq!(d.identity().unwrap().name, "robin", "starts at first identity");

    // Simulate Tab key (keycode 15) — next_identity().
    d.next_identity();
    assert_eq!(d.identity().unwrap().name, "root", "Tab advances to second identity");

    d.next_identity();
    assert_eq!(d.identity().unwrap().name, "robin", "Tab wraps back to first identity");
}

/// BL2178: Tab does nothing with a single identity.
#[test]
fn bl2178_tab_is_noop_with_single_identity() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.next_identity();
    assert_eq!(d.identity().unwrap().name, "robin", "single identity unchanged after Tab");
}

/// BL2178: submit uses the currently selected identity after Tab cycling.
#[test]
fn bl2178_submit_uses_cycled_identity() {
    let mut d = Dialog::new(make_request(two_identities()));
    d.type_text("pw");
    d.next_identity(); // Tab to root
    let s = d.submit().expect("must submit");
    assert_eq!(s.username, "root", "submit must use the cycled identity");
}

/// BL2178: Cancel and Authenticate buttons are laid out left-to-right (Cancel first).
#[test]
fn bl2178_cancel_is_left_of_authenticate() {
    let d = Dialog::new(make_request(single_identity()));
    let fonts = Fonts::new();
    let l: Layout = compute(&fonts, &d, 1280, 800);
    assert!(
        l.cancel.0 < l.ok.0,
        "Cancel ({}) must be left of Authenticate ({})",
        l.cancel.0,
        l.ok.0
    );
    // Both buttons are on the same row.
    assert_eq!(l.cancel.1, l.ok.1, "buttons must be on the same row");
}

/// BL2178: wrong password shows error, clears field, allows retry via Enter.
#[test]
fn bl2178_wrong_password_allows_retry_via_enter() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.type_text("wrong");
    let _ = d.submit();
    d.finish_attempt(AttemptResult::Failure("Authentication failure".into()));

    assert!(d.outcome().is_none(), "dialog stays open after wrong password");
    assert!(d.error.is_some(), "error message shown");
    assert_eq!(d.typed_len(), 0, "field cleared after failure");
    assert!(!d.busy, "not busy after failure");

    // Retry: type correct password and press Enter again.
    d.type_text("right");
    let s = d.submit().expect("retry submit must work");
    assert_eq!(s.password, "right");
    d.finish_attempt(AttemptResult::Success);
    assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
}

/// BL2178: typing and submit are blocked while an attempt is running (busy state).
/// Cancel is intentionally allowed during busy so the user can abort a stuck helper.
#[test]
fn bl2178_busy_blocks_typing_and_submit() {
    let mut d = Dialog::new(make_request(single_identity()));
    d.type_text("x");
    let _ = d.submit();
    assert!(d.busy);

    // Typing and backspace must be no-ops while busy.
    d.type_text("more");
    d.backspace();
    assert_eq!(d.typed_len(), 1, "typing and backspace ignored while busy");
    assert!(d.submit().is_none(), "second submit ignored while busy");

    // Cancel IS allowed during busy (user can abort a stuck helper).
    d.cancel();
    assert_eq!(d.outcome(), Some(&Outcome::Cancelled), "cancel works even while busy");
}

/// BL2178: layout places password field below description and above buttons.
#[test]
fn bl2178_password_field_between_description_and_buttons() {
    let d = Dialog::new(make_request(single_identity()));
    let fonts = Fonts::new();
    let l: Layout = compute(&fonts, &d, 1280, 800);
    let desc_bottom = l.action_line.2; // BL3249: the action text and the action id are the header; the field is under it
    assert!(
        l.field.1 > desc_bottom,
        "password field ({}) must be below description ({})",
        l.field.1,
        desc_bottom
    );
    assert!(
        l.ok.1 > l.field.1,
        "buttons ({}) must be below password field ({})",
        l.ok.1,
        l.field.1
    );
}

/// BL2178: ScriptedHelper integration — full Enter→authenticate→outcome cycle.
#[test]
fn bl2178_full_enter_authenticate_cycle_with_helper() {
    let mut d = Dialog::new(make_request(single_identity()));
    let helper = ScriptedHelper { user: "robin".into(), accepts: "correct".into() };

    // Type password and press Enter.
    d.type_text("correct");
    let s = d.submit().expect("must submit");
    let result = sankasi_polkit_agent::helper::authenticate(&helper, &s.username, &d.request.cookie, &s.password);
    d.finish_attempt(result);

    assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
    assert_eq!(d.attempts, 1);
}

/// BL2178: ScriptedHelper integration — wrong password then correct via Enter.
#[test]
fn bl2178_retry_cycle_with_helper() {
    let mut d = Dialog::new(make_request(single_identity()));
    let helper = ScriptedHelper { user: "robin".into(), accepts: "correct".into() };

    // First attempt: wrong password.
    d.type_text("wrong");
    let s = d.submit().unwrap();
    let r = sankasi_polkit_agent::helper::authenticate(&helper, &s.username, &d.request.cookie, &s.password);
    d.finish_attempt(r);
    assert!(d.outcome().is_none());
    assert_eq!(d.attempts, 1);

    // Second attempt: correct password via Enter.
    d.type_text("correct");
    let s = d.submit().unwrap();
    let r = sankasi_polkit_agent::helper::authenticate(&helper, &s.username, &d.request.cookie, &s.password);
    d.finish_attempt(r);
    assert_eq!(d.outcome(), Some(&Outcome::Authenticated));
    assert_eq!(d.attempts, 2);
}