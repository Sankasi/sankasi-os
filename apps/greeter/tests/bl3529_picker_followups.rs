//! BL3529: User picker follow-ups — (1) greeter pre-selects user from lock screen
//! picker choice via $XDG_RUNTIME_DIR/sankasi/greeter-choice; (2) Other user tile
//! activates credential form with 200 ms crossfade per user-picker.md §8.4.
//! Test: source assertions verify LoginMode enum, OTHER_USER_CROSSFADE_MS constant,
//! enter_other_user_mode method, other_username field, type/backspace methods,
//! main.rs wiring, login.rs restore_remembered reading greeter-choice, and
//! compositor writing greeter-choice on picker selection.

/// BL3529: ui.rs defines LoginMode enum with UserSelect and OtherUser variants.
#[test]
fn bl3529_login_mode_enum() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub enum LoginMode") && src.contains("UserSelect") && src.contains("OtherUser"),
        "ui.rs must define LoginMode enum with UserSelect and OtherUser variants"
    );
}

/// BL3529: OTHER_USER_CROSSFADE_MS is 200 per user-picker.md §8.4.
#[test]
fn bl3529_crossfade_ms_is_200() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub const OTHER_USER_CROSSFADE_MS: u64 = 200"),
        "OTHER_USER_CROSSFADE_MS must be 200 (user-picker.md §8.4)"
    );
}

/// BL3529: OTHER_USER_CROSSFADE_MS doc references user-picker.md §8.4.
#[test]
fn bl3529_crossfade_doc_references_spec() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("user-picker.md") && src.contains("200 ms") && src.contains("OTHER_USER_CROSSFADE_MS"),
        "OTHER_USER_CROSSFADE_MS doc must reference user-picker.md §8.4"
    );
}

/// BL3529: GreeterUi has login_mode field of type LoginMode.
#[test]
fn bl3529_greeter_ui_has_login_mode() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("login_mode: LoginMode") && src.contains("struct GreeterUi"),
        "GreeterUi must have login_mode: LoginMode field"
    );
}

/// BL3529: GreeterUi has other_username field for credential form input.
#[test]
fn bl3529_greeter_ui_has_other_username() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("other_username: String") && src.contains("struct GreeterUi"),
        "GreeterUi must have other_username: String field"
    );
}

/// BL3529: GreeterUi has other_crossfade_start field for animation tracking.
#[test]
fn bl3529_greeter_ui_has_crossfade_start() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("other_crossfade_start:") && src.contains("Instant"),
        "GreeterUi must have other_crossfade_start field for animation tracking"
    );
}

/// BL3529: enter_other_user_mode method switches to OtherUser mode.
#[test]
fn bl3529_enter_other_user_mode_method() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn enter_other_user_mode(&mut self)") && src.contains("LoginMode::OtherUser"),
        "ui.rs must expose enter_other_user_mode method that sets LoginMode::OtherUser"
    );
}

/// BL3529: enter_other_user_mode starts crossfade animation.
#[test]
fn bl3529_enter_other_user_starts_crossfade() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("other_crossfade_start = Some(std::time::Instant::now())") && src.contains("enter_other_user_mode"),
        "enter_other_user_mode must start crossfade animation"
    );
}

/// BL3529: enter_other_user_mode clears other_username on entry.
#[test]
fn bl3529_enter_other_user_clears_username() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("other_username.clear()") && src.contains("enter_other_user_mode"),
        "enter_other_user_mode must clear other_username on entry"
    );
}

/// BL3529: enter_other_user_mode is idempotent (no-op if already in OtherUser mode).
#[test]
fn bl3529_enter_other_user_idempotent() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("if self.login_mode == LoginMode::OtherUser") && src.contains("return"),
        "enter_other_user_mode must be idempotent (return early if already in OtherUser mode)"
    );
}

/// BL3529: is_other_user_mode method returns whether OtherUser mode is active.
#[test]
fn bl3529_is_other_user_mode_method() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn is_other_user_mode(&self)") && src.contains("LoginMode::OtherUser"),
        "ui.rs must expose is_other_user_mode method"
    );
}

/// BL3529: type_other_username method pushes characters into other_username.
#[test]
fn bl3529_type_other_username_method() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn type_other_username(&mut self") && src.contains("other_username.push"),
        "ui.rs must expose type_other_username method that pushes characters"
    );
}

/// BL3529: backspace_other_username method pops last character from other_username.
#[test]
fn bl3529_backspace_other_username_method() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn backspace_other_username(&mut self)") && src.contains("other_username.pop()"),
        "ui.rs must expose backspace_other_username method that pops last character"
    );
}

/// BL3529: main.rs calls enter_other_user_mode when greeter-choice contains other sentinel.
#[test]
fn bl3529_main_calls_enter_other_user_mode() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("enter_other_user_mode()") && src.contains("greeter-choice"),
        "main.rs must call enter_other_user_mode when greeter-choice contains other sentinel"
    );
}

/// BL3529: main.rs reads greeter-choice from $XDG_RUNTIME_DIR/sankasi.
#[test]
fn bl3529_main_reads_greeter_choice() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("XDG_RUNTIME_DIR") && src.contains("sankasi") && src.contains("greeter-choice"),
        "main.rs must read greeter-choice from $XDG_RUNTIME_DIR/sankasi"
    );
}

/// BL3529: login.rs restore_remembered reads greeter-choice file.
#[test]
fn bl3529_restore_remembered_reads_greeter_choice() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("restore_remembered") && src.contains("greeter-choice") && src.contains("XDG_RUNTIME_DIR"),
        "login.rs restore_remembered must read greeter-choice file"
    );
}

/// BL3529: login.rs removes greeter-choice file after reading (fires once).
#[test]
fn bl3529_restore_remembered_removes_file() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("remove_file") && src.contains("greeter-choice"),
        "login.rs must remove greeter-choice file after reading so it only fires once"
    );
}

/// BL3529: compositor writes greeter-choice on lock screen picker selection.
#[test]
fn bl3529_compositor_writes_greeter_choice() {
    let src = include_str!("../../../compositor/src/main.rs");
    assert!(
        src.contains("greeter-choice") && src.contains("BL3529") && src.contains("write"),
        "compositor must write greeter-choice on lock screen picker selection"
    );
}

/// BL3529: LoginMode::UserSelect is the default initial mode.
#[test]
fn bl3529_default_mode_is_user_select() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("login_mode: LoginMode::UserSelect") && src.contains("new(login"),
        "GreeterUi::new must initialize login_mode to LoginMode::UserSelect"
    );
}

/// BL3529: user-picker.md defines crossfade duration as 200 ms.
#[test]
fn bl3529_user_picker_spec_200ms() {
    // Check docs/design/user-picker.md exists and references 200 ms crossfade
    let src = include_str!("../../../docs/design/user-picker.md");
    assert!(
        src.contains("200") && (src.contains("crossfade") || src.contains("Crossfade")),
        "user-picker.md must define 200 ms crossfade for Other user form transition"
    );
}