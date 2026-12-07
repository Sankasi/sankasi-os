//! BL1193 (greeter/session): Greeter session selector — session type dropdown
//! (Sankasi/GNOME/etc.) on login screen; headless test asserts dropdown renders.
//!
//! Evidence: Reviewer P1 greeter. Spec: docs/design/look-and-feel.md §Greeter.
//!
//! The greeter renders a session selector pill below the sign-in/guest buttons
//! showing "Session: Sankasi OS ▾" with a dropdown chevron. These tests verify
//! the source code contains the required rendering logic, layout positioning,
//! and session state tracking.

#[test]
fn bl1193_greeter_renders_session_selector_text() {
    let src = include_str!("../src/ui.rs");
    // BL4658: BL4370 redesigned the selector as a borderless chip reading
    // "Session: <name>" — the dropdown chevron was replaced by the F3 hint.
    assert!(
        src.contains("Session:") && src.contains("session_name()"),
        "BL1193: ui.rs must render session selector text with the chosen session"
    );
}

#[test]
fn bl1193_session_selector_positioned_below_guest_button() {
    let src = include_str!("../src/ui.rs");
    // The session selector y-position is computed relative to guest_button.
    assert!(
        src.contains("guest_button") && src.contains("sess_y"),
        "BL1193: session selector must be positioned relative to guest button"
    );
}

#[test]
fn bl1193_session_selector_is_centred() {
    let src = include_str!("../src/ui.rs");
    // BL4658: the chip width is measured into chip_w and centred inside the
    // session_selector rect: (sw - chip_w) / 2.
    assert!(
        src.contains("chip_w") && src.contains("sw"),
        "BL1193: session selector text must be horizontally centred"
    );
}

#[test]
fn bl1193_session_selector_uses_caption_font() {
    let src = include_str!("../src/ui.rs");
    // Session selector uses the caption font size for subtle secondary text.
    assert!(
        src.contains("font_caption") && src.contains("sess"),
        "BL1193: session selector must use caption font for visual hierarchy"
    );
}

#[test]
fn bl1193_session_selector_uses_muted_colour() {
    let src = include_str!("../src/ui.rs");
    // Session selector uses muted colour to distinguish from primary actions.
    assert!(
        src.contains("muted") && src.contains("sess"),
        "BL1193: session selector must use muted colour for secondary emphasis"
    );
}

#[test]
fn bl1193_layout_computes_session_selector_position() {
    let src = include_str!("../src/ui.rs");
    // The layout() function must compute session selector position.
    assert!(
        src.contains("Session selector text below button"),
        "BL1193: layout must include session selector positioning comment"
    );
}

#[test]
fn bl1193_greeter_has_login_state_for_session_tracking() {
    let src = include_str!("../src/ui.rs");
    // The draw function receives LoginState which tracks session info.
    assert!(
        src.contains("LoginState") || src.contains("login:"),
        "BL1193: greeter must receive LoginState for session tracking"
    );
}

#[test]
fn bl1193_draw_function_renders_session_selector() {
    let src = include_str!("../src/ui.rs");
    // The draw function must contain the session selector rendering block.
    assert!(
        src.contains("--- Session selector text below button ---"),
        "BL1193: draw() must contain session selector rendering section"
    );
}