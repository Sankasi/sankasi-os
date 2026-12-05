//! BL3411: Ctrl+F focuses the topic search field in Help.

use crate::HelpState;

/// BL3411: Ctrl+F (evdev 33) via key_with_mods sets search_focused to true.
#[test]
fn bl3411_ctrl_f_focuses_topic_search() {
    let mut state = HelpState::new();
    assert!(!state.search_focused, "BL3411: search must start unfocused");
    // ctrl=true, alt=false, keycode=33 (KEY_F)
    assert!(
        state.key_with_mods(33, true, false),
        "BL3411: Ctrl+F must return true"
    );
    assert!(
        state.search_focused,
        "BL3411: Ctrl+F must set search_focused"
    );
}

/// BL3411: key_with_mods accepts the new 3-argument signature without panicking.
/// The existing bl3361_tests cover Alt+Left navigation thoroughly; this test
/// only verifies the signature change compiles and dispatches correctly.
#[test]
fn bl3411_key_with_mods_three_arg_signature_works() {
    let mut state = HelpState::new();
    // A plain key (no modifiers) should dispatch to key() without panicking.
    let _ = state.key_with_mods(106, false, false);
    // Ctrl alone (not F) should not crash.
    let _ = state.key_with_mods(30, true, false);
    // Alt alone should not crash even with no history.
    let _ = state.key_with_mods(105, false, true);
}

/// BL3411: Ctrl without F does not focus search.
#[test]
fn bl3411_ctrl_without_f_does_not_focus() {
    let mut state = HelpState::new();
    // Ctrl+A (keycode 30) should not focus search.
    let _ = state.key_with_mods(30, true, false);
    assert!(
        !state.search_focused,
        "BL3411: Ctrl+A must not focus search"
    );
}

/// BL3411: search_focused defaults to false.
#[test]
fn bl3411_search_focused_defaults_false() {
    let state = HelpState::new();
    assert!(
        !state.search_focused,
        "BL3411: default must be unfocused"
    );
}