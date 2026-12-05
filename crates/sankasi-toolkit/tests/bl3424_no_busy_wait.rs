//! BL3424: No app contains busy-wait loops at idle. All waits use poll/epoll/futex
//! with timeout via wait_events_or_fds; animation loops stop when the compositor
//! suspends the surface (xdg_toplevel state bit 6). Test: source assertions verify
//! libc::poll usage in wait_events_or_fds, Suspended event variant, suspended field
//! in WindowInner, state bit 6 parsing in xdg_toplevel configure handler, Files app
//! suspended-state gating of animating check, and look-and-feel fast (140 ms) token.

/// BL3424: window.rs wait_events_or_fds uses libc::poll for blocking with timeout.
#[test]
fn bl3424_wait_events_or_fds_uses_poll() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("libc::poll("),
        "wait_events_or_fds must use libc::poll for blocking with timeout"
    );
}

/// BL3424: window.rs wait_events_or_fds accepts timeout_ms parameter.
#[test]
fn bl3424_wait_events_or_fds_has_timeout_param() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("timeout_ms: i32") && src.contains("wait_events_or_fds"),
        "wait_events_or_fds must accept timeout_ms parameter"
    );
}

/// BL3424: WindowEvent enum has Suspended variant for compositor occlusion.
#[test]
fn bl3424_window_event_suspended_variant() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("Suspended { suspended: bool }"),
        "WindowEvent must have Suspended variant with bool payload"
    );
}

/// BL3424: WindowInner struct has suspended field to track compositor state.
#[test]
fn bl3424_window_inner_suspended_field() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("suspended: bool") && src.contains("struct WindowInner"),
        "WindowInner must have suspended: bool field"
    );
}

/// BL3424: xdg_toplevel configure handler parses state bit 6 (suspended).
#[test]
fn bl3424_xdg_toplevel_parses_state_bit_6() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("states_contain(&states,6)") || src.contains("states_contain(&states, 6)"),
        "xdg_toplevel configure handler must parse state bit 6 (suspended)"
    );
}

/// BL3424: configure handler emits Suspended event when state changes.
#[test]
fn bl3424_configure_emits_suspended_event() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("WindowEvent::Suspended { suspended }"),
        "configure handler must emit WindowEvent::Suspended when state changes"
    );
}

/// BL3424: configure handler checks g.suspended != suspended before emitting.
#[test]
fn bl3424_configure_checks_suspended_change() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("g.suspended != suspended"),
        "configure handler must check g.suspended != suspended before emitting event"
    );
}

/// BL3424: states_contain helper parses native-endian u32 state arrays.
#[test]
fn bl3424_states_contain_helper() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("fn states_contain(") && src.contains("u32::from_ne_bytes"),
        "states_contain must parse native-endian u32 state arrays"
    );
}

/// BL3424: Suspended event doc references xdg_toplevel state bit 6.
#[test]
fn bl3424_suspended_event_doc_references_bit_6() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("xdg_toplevel state bit 6") || src.contains("state bit 6"),
        "Suspended event doc must reference xdg_toplevel state bit 6"
    );
}

/// BL3424: suspended field doc references animation timers stopping.
#[test]
fn bl3424_suspended_field_doc_references_animation_stop() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("animation timers should stop") || src.contains("animation timer"),
        "suspended field doc must reference animation timers stopping"
    );
}

/// BL3424: wait_events_or_fds passes timeout_ms to libc::poll.
#[test]
fn bl3424_poll_receives_timeout_ms() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("libc::poll(pfds.as_mut_ptr()") && src.contains("timeout_ms"),
        "libc::poll must receive timeout_ms as its timeout argument"
    );
}

/// BL3424: Files main.rs declares suspended state variable.
#[test]
fn bl3424_files_declares_suspended_variable() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("let mut suspended = false"),
        "Files main.rs must declare let mut suspended = false"
    );
}

/// BL3424: Files main.rs gates animating on !suspended.
#[test]
fn bl3424_files_gates_animating_on_not_suspended() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("!suspended &&") && src.contains("animating"),
        "Files main.rs must gate animating check on !suspended"
    );
}

/// BL3424: Files main.rs handles WindowEvent::Suspended in event match.
#[test]
fn bl3424_files_handles_suspended_event() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("WindowEvent::Suspended { suspended: s }"),
        "Files main.rs must handle WindowEvent::Suspended in event match"
    );
}

/// BL3424: Files main.rs updates suspended state from event payload.
#[test]
fn bl3424_files_updates_suspended_from_event() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("suspended = *s"),
        "Files main.rs must update suspended state from event payload"
    );
}

/// BL3424: Files main.rs suspended handler doc references idle CPU elimination.
#[test]
fn bl3424_files_suspended_handler_doc_references_idle_cpu() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("eliminating idle CPU") || src.contains("eliminating busy-wait"),
        "Files suspended handler doc must reference idle CPU elimination"
    );
}

/// BL3424: Files main.rs suspended variable doc references long poll timeout.
#[test]
fn bl3424_files_suspended_var_doc_references_long_timeout() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("long poll timeout") || src.contains("long timeout"),
        "Files suspended variable doc must reference long poll timeout"
    );
}

/// BL3424: Files main.rs uses wait_events_or_fds with 60_000 ms idle timeout.
#[test]
fn bl3424_files_uses_long_idle_timeout() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("60_000") && src.contains("wait_events_or_fds"),
        "Files main.rs must use wait_events_or_fds with 60_000 ms idle timeout"
    );
}

/// BL3424: look-and-feel.md defines fast motion as 140 ms.
#[test]
fn bl3424_look_and_feel_fast_140ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("fast") && src.contains("140 ms"),
        "look-and-feel.md must define fast motion as 140 ms"
    );
}

/// BL3424: BL3424 comment tag present in toolkit window.rs.
#[test]
fn bl3424_tag_in_toolkit() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("BL3424"),
        "window.rs must contain BL3424 comment tag"
    );
}