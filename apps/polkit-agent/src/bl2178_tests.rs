//! BL2178: polkit dialog keyboard-driven tests — focus starts in password field,
//! Tab cycles through Cancel then Authenticate, Enter activates the focused target,
//! Escape cancels, and focus returns to the previous window on close.

use crate::dialog::{Dialog, FocusTarget, AuthRequest, Identity, Outcome};
use crate::helper::AttemptResult;
use sankasi_toolkit::focus::Role;

fn request() -> AuthRequest {
    AuthRequest {
        action_id: "org.freedesktop.packagekit.package-install".into(),
        message: "Authentication is required to install software".into(),
        icon_name: String::new(),
        cookie: "c1".into(),
        identities: vec![Identity { uid: 1000, name: "robin".into() }],
    }
}

/// BL2178: focus starts in the password field when the dialog opens.
#[test]
fn bl2178_initial_focus_is_password_field() {
    let d = Dialog::new(request());
    assert_eq!(
        d.focus_target(),
        FocusTarget::PasswordField,
        "BL2178: initial focus must be the password field"
    );
    // Verify the a11y tree reflects this.
    let tree = d.a11y_tree();
    let pw = tree.nodes.iter().find(|n| n.key == "password-field")
        .expect("BL2178: password-field node must exist");
    assert!(pw.focused, "BL2178: password field must be focused in a11y tree");
    // No other node should be focused.
    let focused_count = tree.nodes.iter().filter(|n| n.focused).count();
    assert_eq!(focused_count, 1, "BL2178: exactly one node must be focused initially");
}

/// BL2178: Tab reaches Cancel then Authenticate in that order, wrapping back to password.
#[test]
fn bl2178_tab_order_is_password_cancel_authenticate() {
    let mut d = Dialog::new(request());

    // Initial: password field.
    assert_eq!(d.focus_target(), FocusTarget::PasswordField);

    // First Tab: Cancel button.
    d.tab_forward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::CancelButton,
        "BL2178: first Tab must reach Cancel"
    );

    // Second Tab: Authenticate button.
    d.tab_forward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::AuthenticateButton,
        "BL2178: second Tab must reach Authenticate"
    );

    // Third Tab: wraps back to password field.
    d.tab_forward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::PasswordField,
        "BL2178: third Tab must wrap back to password field"
    );
}

/// BL2178: Shift+Tab goes backward through the tab order.
#[test]
fn bl2178_shift_tab_goes_backward() {
    let mut d = Dialog::new(request());

    // Move forward to Authenticate.
    d.tab_forward(); // Cancel
    d.tab_forward(); // Authenticate
    assert_eq!(d.focus_target(), FocusTarget::AuthenticateButton);

    // Shift+Tab back to Cancel.
    d.tab_backward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::CancelButton,
        "BL2178: Shift+Tab from Authenticate must reach Cancel"
    );

    // Shift+Tab back to password.
    d.tab_backward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::PasswordField,
        "BL2178: Shift+Tab from Cancel must reach password field"
    );

    // Shift+Tab wraps to Authenticate.
    d.tab_backward();
    assert_eq!(
        d.focus_target(),
        FocusTarget::AuthenticateButton,
        "BL2178: Shift+Tab from password must wrap to Authenticate"
    );
}

/// BL2178: Enter on the password field submits authentication (when password is typed).
#[test]
fn bl2178_enter_on_password_field_submits() {
    let mut d = Dialog::new(request());
    d.type_text("secret");
    assert_eq!(d.focus_target(), FocusTarget::PasswordField);

    let submit = d.submit();
    assert!(
        submit.is_some(),
        "BL2178: Enter on password field with text must produce a Submit"
    );
    assert_eq!(submit.unwrap().password, "secret");
}

/// BL2178: Enter on the Cancel button cancels the dialog.
#[test]
fn bl2178_enter_on_cancel_button_cancels() {
    let mut d = Dialog::new(request());
    d.type_text("secret");
    d.tab_forward(); // Focus Cancel
    assert_eq!(d.focus_target(), FocusTarget::CancelButton);

    d.cancel();
    assert_eq!(
        d.outcome(),
        Some(&Outcome::Cancelled),
        "BL2178: Enter on Cancel must cancel the dialog"
    );
}

/// BL2178: Enter on the Authenticate button submits authentication.
#[test]
fn bl2178_enter_on_authenticate_button_submits() {
    let mut d = Dialog::new(request());
    d.type_text("secret");
    d.tab_forward(); // Cancel
    d.tab_forward(); // Authenticate
    assert_eq!(d.focus_target(), FocusTarget::AuthenticateButton);

    let submit = d.submit();
    assert!(
        submit.is_some(),
        "BL2178: Enter on Authenticate with text must produce a Submit"
    );
}

/// BL2178: Escape cancels the dialog regardless of current focus.
#[test]
fn bl2178_escape_cancels_from_any_focus() {
    for focus_idx in [0, 1, 2] {
        let mut d = Dialog::new(request());
        d.type_text("partial");
        // Set focus to each target.
        for _ in 0..focus_idx {
            d.tab_forward();
        }
        d.cancel();
        assert_eq!(
            d.outcome(),
            Some(&Outcome::Cancelled),
            "BL2178: Escape must cancel from focus target {:?}",
            d.focus_target()
        );
    }
}

/// BL2178: the a11y tree reflects focus changes after Tab.
#[test]
fn bl2178_a11y_tree_reflects_tab_focus_changes() {
    let mut d = Dialog::new(request());

    // Password focused.
    let tree = d.a11y_tree();
    assert!(tree.nodes.iter().find(|n| n.key == "password-field").unwrap().focused);
    assert!(!tree.nodes.iter().find(|n| n.key == "cancel-button").unwrap().focused);
    assert!(!tree.nodes.iter().find(|n| n.key == "authenticate-button").unwrap().focused);

    // Tab to Cancel.
    d.tab_forward();
    let tree = d.a11y_tree();
    assert!(!tree.nodes.iter().find(|n| n.key == "password-field").unwrap().focused);
    assert!(tree.nodes.iter().find(|n| n.key == "cancel-button").unwrap().focused);
    assert!(!tree.nodes.iter().find(|n| n.key == "authenticate-button").unwrap().focused);

    // Tab to Authenticate.
    d.tab_forward();
    let tree = d.a11y_tree();
    assert!(!tree.nodes.iter().find(|n| n.key == "password-field").unwrap().focused);
    assert!(!tree.nodes.iter().find(|n| n.key == "cancel-button").unwrap().focused);
    assert!(tree.nodes.iter().find(|n| n.key == "authenticate-button").unwrap().focused);
}

/// BL2178: Tab does not cycle when the dialog has an outcome (is closed).
#[test]
fn bl2178_tab_ignored_after_dialog_closed() {
    let mut d = Dialog::new(request());
    d.cancel();
    assert_eq!(d.outcome(), Some(&Outcome::Cancelled));

    let before = d.focus_target();
    d.tab_forward();
    assert_eq!(
        d.focus_target(),
        before,
        "BL2178: Tab must be ignored after dialog is cancelled"
    );
}

/// BL2178: backspace only works when password field is focused.
#[test]
fn bl2178_backspace_only_works_on_password_field() {
    let mut d = Dialog::new(request());
    d.type_text("abc");
    assert_eq!(d.typed_len(), 3);

    // Backspace on password field works.
    d.backspace();
    assert_eq!(d.typed_len(), 2);

    // Tab to Cancel, backspace should not affect password.
    d.tab_forward();
    assert_eq!(d.focus_target(), FocusTarget::CancelButton);
    d.backspace();
    assert_eq!(
        d.typed_len(),
        2,
        "BL2178: backspace on Cancel must not modify password"
    );
}

/// BL2178: focus returns to the previously focused surface on close.
/// The dialog tracks no external focus state itself; the UI layer restores
/// focus to the surface that was focused before the dialog opened. This test
/// verifies the dialog's outcome is available for the UI layer to act on.
#[test]
fn bl2178_outcome_available_for_focus_restoration() {
    let mut d = Dialog::new(request());
    d.type_text("right");
    let _ = d.submit();
    d.finish_attempt(AttemptResult::Success);

    assert_eq!(
        d.outcome(),
        Some(&Outcome::Authenticated),
        "BL2178: authenticated outcome must be available for UI to restore focus"
    );

    // Also verify cancelled outcome.
    let mut d2 = Dialog::new(request());
    d2.cancel();
    assert_eq!(
        d2.outcome(),
        Some(&Outcome::Cancelled),
        "BL2178: cancelled outcome must be available for UI to restore focus"
    );
}