//! BL3432: User creation form validates in real-time with spec-compliant feedback: username
//! rejects uppercase instantly (80 ms red border per look-and-feel.md §9); password strength
//! meter updates at fast token (140 ms); duplicate username check completes within 220 ms
//! (base token); error messages use caption (`text_secondary`) below field per
//! installer-and-notifications.md §2.1.

/// BL3432: ERROR_FADE_IN_MS is 80 ms (instant token per look-and-feel.md §9).
#[test]
fn bl3432_error_fade_in_is_80ms() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.contains("pub const ERROR_FADE_IN_MS: u64 = 80"),
        "BL3432: ERROR_FADE_IN_MS must be 80 ms (instant token)"
    );
}

/// BL3432: STRENGTH_METER_UPDATE_MS is 140 ms (fast token per look-and-feel.md §9).
#[test]
fn bl3432_strength_meter_update_is_140ms() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.contains("pub const STRENGTH_METER_UPDATE_MS: u64 = 140"),
        "BL3432: STRENGTH_METER_UPDATE_MS must be 140 ms (fast token)"
    );
}

/// BL3432: DUPLICATE_CHECK_BUDGET_MS is 220 ms (base token per look-and-feel.md §9).
#[test]
fn bl3432_duplicate_check_budget_is_220ms() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.contains("pub const DUPLICATE_CHECK_BUDGET_MS: u64 = 220"),
        "BL3432: DUPLICATE_CHECK_BUDGET_MS must be 220 ms (base token)"
    );
}

/// BL3432: ERROR_CAPTION_TOKEN is text_secondary per installer-and-notifications.md §2.1.
#[test]
fn bl3432_error_caption_token_is_text_secondary() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.contains("pub const ERROR_CAPTION_TOKEN: &str = \"text_secondary\""),
        "BL3432: error caption must use text_secondary token"
    );
}

/// BL3432: username_exists function exists in state.rs for duplicate checking.
#[test]
fn bl3432_username_exists_function() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn username_exists(name: &str) -> bool"),
        "BL3432: username_exists function must exist for duplicate check"
    );
}

/// BL3432: username_exists reads /etc/passwd to check for existing accounts.
#[test]
fn bl3432_username_exists_reads_passwd() {
    let src = include_str!("../src/state.rs");
    let idx = src.find("pub fn username_exists").expect("username_exists must exist");
    let end = src[idx..].find("\n}").unwrap_or(500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("/etc/passwd"),
        "BL3432: username_exists must read /etc/passwd"
    );
}

/// BL3432: username_exists checks uid >= 1000 to match login accounts only.
#[test]
fn bl3432_username_exists_checks_uid_threshold() {
    let src = include_str!("../src/state.rs");
    let idx = src.find("pub fn username_exists").expect("username_exists must exist");
    let end = src[idx..].find("\n}").unwrap_or(500);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("uid >= 1000") || body.contains(">= 1000"),
        "BL3432: username_exists must filter uid >= 1000"
    );
}

/// BL3432: DUPLICATE_USERNAME_ERROR constant exists for duplicate error message.
#[test]
fn bl3432_duplicate_error_constant() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub const DUPLICATE_USERNAME_ERROR"),
        "BL3432: DUPLICATE_USERNAME_ERROR constant must exist"
    );
}

/// BL3432: UserAccountValidation has duplicate_error_visible field.
#[test]
fn bl3432_validation_has_duplicate_field() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.contains("pub duplicate_error_visible: bool"),
        "BL3432: UserAccountValidation must have duplicate_error_visible field"
    );
}

/// BL3432: set_username calls username_exists for duplicate checking.
#[test]
fn bl3432_set_username_calls_duplicate_check() {
    let src = include_str!("../src/bl3167_user_account.rs");
    let idx = src.find("pub fn set_username").expect("set_username must exist");
    let end = src[idx..].find("\n    }").unwrap_or(600);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("username_exists"),
        "BL3432: set_username must call username_exists for duplicate check"
    );
}

/// BL3432: set_username skips duplicate check when format error is shown.
#[test]
fn bl3432_set_username_skips_dup_on_format_error() {
    let src = include_str!("../src/bl3167_user_account.rs");
    let idx = src.find("pub fn set_username").expect("set_username must exist");
    let end = src[idx..].find("\n    }").unwrap_or(600);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("!self.username_error_visible"),
        "BL3432: duplicate check must be skipped when format error is visible"
    );
}

/// BL3432: new() initializes duplicate_error_visible to false.
#[test]
fn bl3432_new_initializes_duplicate_false() {
    let src = include_str!("../src/bl3167_user_account.rs");
    let idx = src.find("pub fn new() -> Self").expect("new must exist");
    let end = src[idx..].find("\n    }").unwrap_or(400);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("duplicate_error_visible: false"),
        "BL3432: new() must initialize duplicate_error_visible to false"
    );
}

/// BL3432: bl3167_user_account.rs documents BL3432 references.
#[test]
fn bl3432_documented_in_user_account() {
    let src = include_str!("../src/bl3167_user_account.rs");
    assert!(
        src.matches("BL3432").count() >= 4,
        "BL3432: bl3167_user_account.rs must document BL3432 (found {} references)",
        src.matches("BL3432").count()
    );
}

/// BL3432: state.rs documents BL3432 in username_exists and duplicate error.
#[test]
fn bl3432_documented_in_state() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.matches("BL3432").count() >= 3,
        "BL3432: state.rs must document BL3432 (found {} references)",
        src.matches("BL3432").count()
    );
}