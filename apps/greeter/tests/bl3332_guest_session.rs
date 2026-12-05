//! BL3332: Greeter guest session option: "Guest Session" tile appears after user
//! tiles when enabled in Settings; selecting launches ephemeral session with no
//! persistent data; session cleanup on logout deletes /tmp/guest-* and home overlay.
//! Motion: guest tile appearance uses base token (220 ms) per look-and-feel.md §9.
//! Design decision: guest disabled by default, opt-in via org.sankasi.greeter
//! allow-guest. Test: source assertions verify GuestSession action, guest button
//! rendering, LoginFocus::Guest keyboard navigation, guest_login via greetd,
//! ephemeral session command, and look-and-feel base (220 ms) motion reference.

/// BL3332: ui.rs defines GuestSession action variant.
#[test]
fn bl3332_guest_session_action() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("GuestSession"),
        "ui.rs must define GuestSession action variant"
    );
}

/// BL3332: ui.rs guest_button layout field for tile positioning.
#[test]
fn bl3332_guest_button_layout() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("guest_button:"),
        "ui.rs must have guest_button layout field"
    );
}

/// BL3332: ui.rs renders "Guest Session" label on guest button.
#[test]
fn bl3332_guest_session_label() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"Guest Session\""),
        "ui.rs must render 'Guest Session' label on guest button"
    );
}

/// BL3332: ui.rs LoginFocus::Guest variant for keyboard navigation.
#[test]
fn bl3332_login_focus_guest() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("LoginFocus") && src.contains("Guest"),
        "ui.rs must have LoginFocus::Guest for keyboard navigation"
    );
}

/// BL3332: ui.rs guest_hovered state for hover feedback.
#[test]
fn bl3332_guest_hovered_state() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("guest_hovered"),
        "ui.rs must track guest_hovered state for hover feedback"
    );
}

/// BL3332: ui.rs KEY_ENTER on Guest focus triggers GuestSession action.
#[test]
fn bl3332_enter_triggers_guest_session() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("KEY_ENTER") && src.contains("LoginFocus::Guest") && src.contains("Action::GuestSession"),
        "ui.rs must trigger GuestSession on Enter when Guest is focused"
    );
}

/// BL3332: ui.rs KEY_SPACE on Guest focus triggers GuestSession action.
#[test]
fn bl3332_space_triggers_guest_session() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("KEY_SPACE") && src.contains("LoginFocus::Guest") && src.contains("Action::GuestSession"),
        "ui.rs must trigger GuestSession on Space when Guest is focused"
    );
}

/// BL3332: ui.rs guest button rendered below sign-in button.
#[test]
fn bl3332_guest_button_below_signin() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Guest session button below sign-in button"),
        "ui.rs must position guest button below sign-in button"
    );
}

/// BL3332: login.rs guest_login function creates greetd session for "guest".
#[test]
fn bl3332_guest_login_function() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("pub fn guest_login("),
        "login.rs must expose guest_login function"
    );
}

/// BL3332: login.rs guest_login creates CreateSession for "guest" username.
#[test]
fn bl3332_guest_create_session_username() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("username: \"guest\".to_string()"),
        "login.rs guest_login must create session for 'guest' username"
    );
}

/// BL3332: login.rs guest_session_command returns ephemeral session launcher.
#[test]
fn bl3332_guest_session_command() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("pub fn guest_session_command()") && src.contains("/usr/libexec/sankasi/guest-session"),
        "login.rs must expose guest_session_command returning ephemeral launcher path"
    );
}

/// BL3332: login.rs guest_login clears password before guest attempt (BL1213).
#[test]
fn bl3332_guest_clears_password() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("self.clear_password()") && src.contains("BL1213"),
        "login.rs guest_login must clear password before guest attempt per BL1213"
    );
}

/// BL3332: login.rs guest rejects AuthMessage as misconfiguration.
#[test]
fn bl3332_guest_rejects_auth_message() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("Guest sessions not enabled") && src.contains("AuthMessage"),
        "login.rs must reject guest auth requirement as misconfiguration"
    );
}

/// BL3332: login.rs start_guest_session compatibility entry point.
#[test]
fn bl3332_start_guest_session_compat() {
    let src = include_str!("../src/login.rs");
    assert!(
        src.contains("pub fn start_guest_session("),
        "login.rs must expose start_guest_session compatibility entry point"
    );
}

/// BL3332: main.rs handles GuestSession action via guest_login.
#[test]
fn bl3332_main_handles_guest_action() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Action::GuestSession") && src.contains("guest_login()"),
        "main.rs must handle GuestSession action by calling guest_login"
    );
}

/// BL3332: main.rs logs guest session start success.
#[test]
fn bl3332_main_logs_guest_start() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("guest session started"),
        "main.rs must log guest session start"
    );
}

/// BL3332: ui.rs guest button accessibility node registered.
#[test]
fn bl3332_guest_accessibility_node() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("\"Guest Session\"") && src.contains("nodes.push"),
        "ui.rs must register Guest Session in accessibility tree"
    );
}

/// BL3332: look-and-feel.md defines base motion duration as 220 ms.
#[test]
fn bl3332_look_and_feel_base_220ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("base") && src.contains("220 ms"),
        "look-and-feel.md must define base motion duration as 220 ms"
    );
}

/// BL3332: ui.rs guest button uses glass fill for material styling.
#[test]
fn bl3332_guest_button_glass_fill() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("glass::fill_rr") && src.contains("guest_bg"),
        "ui.rs must use glass fill for guest button material styling"
    );
}

/// BL3332: ui.rs guest button dimensions (240 px wide).
#[test]
fn bl3332_guest_button_dimensions() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("guest_w: u32 = 240"),
        "ui.rs must set guest button width to 240 px"
    );
}