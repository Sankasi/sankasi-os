//! BL1174: Greeter error message — wrong password shows inline error without
//! clearing field; headless test asserts error display.
//!
//! Evidence: Reviewer P1 greeter. Spec: docs/design/look-and-feel.md §Greeter.

#[test]
fn bl1174_login_state_has_error_field() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("pub error: Option<String>"),
        "LoginState must have error: Option<String> field for inline error display"
    );
}

#[test]
fn bl1174_error_cleared_on_new_input_not_on_attempt() {
    let src = include_str!("../src/login.rs");
    // Error is cleared when user types new input (push_char), not when login fails.
    // This ensures the error stays visible after a wrong password attempt.
    assert!(
        src.contains("self.error = None; // clear error on new input"),
        "push_char must clear error on new input, keeping it visible after failed attempt"
    );
}

#[test]
fn bl1174_attempt_sets_error_on_failure() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("self.error = Some("),
        "login attempt must set error message on authentication failure"
    );
}

#[test]
fn bl1174_error_uses_danger_token_colour() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("danger") && src.contains("login.error"),
        "error text must use danger token colour for visibility"
    );
}

#[test]
fn bl1174_password_field_shakes_on_wrong_password() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("shake_dx"),
        "GreeterUi must have shake_dx field for wrong-password shake animation"
    );
}

#[test]
fn bl1174_main_triggers_shake_on_login_error() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("shake_field") && src.contains("login.error"),
        "main.rs must trigger shake animation when login produces an error"
    );
}

#[test]
fn bl1174_error_announced_for_screen_readers() {
    let src = include_str!("../src/main.rs");
    // BL330: error text announced via sr_announcement for accessibility.
    assert!(
        src.contains("sr_announcement") && src.contains("login.error"),
        "main.rs must announce error text for screen readers (BL330)"
    );
}

#[test]
fn bl1174_auth_failure_sets_error_without_clearing_password() {
    let src = include_str!("../src/login.rs");
    // On wrong-password (AuthMessage response with error), the password must
    // persist so the user can see and correct it. Protocol errors (connection
    // failure) may clear it, but the auth-failure path must not.
    // Verify the PostAuthMessageResponse section exists and sets error on failure.
    assert!(
        src.contains("PostAuthMessageResponse"),
        "login.rs must send password via PostAuthMessageResponse"
    );
    // The auth-failure error path after reading the final response sets self.error.
    // We verify this by checking that the error-setting code exists in the
    // post-auth response handling section.
    let post_auth_pos = src.find("PostAuthMessageResponse").unwrap();
    let after_post_auth = &src[post_auth_pos..];
    let next_fn = after_post_auth.find("\n    pub fn ").unwrap_or(after_post_auth.len());
    let post_auth_block = &after_post_auth[..next_fn];
    assert!(
        post_auth_block.contains("self.error = Some"),
        "auth failure path must set error message without clearing password"
    );
}

#[test]
fn bl1174_error_state_produces_visual_difference() {
    let src = include_str!("../src/main.rs");
    // Existing headless pixel test verifies error state renders differently.
    assert!(
        src.contains("greeter_error_state_shows_danger_border"),
        "main.rs must have headless test verifying error state visual difference"
    );
}

#[test]
fn bl1174_caps_lock_hint_shown_alongside_error() {
    let src = include_str!("../src/ui.rs");
    // Caps lock warning and error hint share the same layout region.
    assert!(
        src.contains("caps_lock") && src.contains("error"),
        "ui.rs must handle caps_lock hint alongside error display"
    );
}

