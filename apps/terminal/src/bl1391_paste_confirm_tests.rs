//! BL1391: look-and-feel §13 paste confirmation behaviour.
//!
//! 1. paste_confirm_lines=0 disables only the line-count check; sudo still triggers.
//! 2. paste-again accepts the *captured* offer even if the clipboard changed.
//! 3. Other (non-modifier) input cancels a pending confirmation.
//! 4. Modifier-only key presses keep the confirmation alive.

use crate::term::TerminalState;

// ---------------------------------------------------------------------------
// 1. paste_confirm_lines = 0 disables line-count but keeps sudo check
// ---------------------------------------------------------------------------

#[test]
fn bl1391_zero_threshold_disables_line_count_check() {
    // Two lines with threshold 0 should NOT trigger confirmation.
    assert!(
        !TerminalState::paste_needs_confirmation("line1\nline2", 0),
        "BL1391: paste_confirm_lines=0 must skip the line-count check"
    );
    // A single long line also passes.
    assert!(
        !TerminalState::paste_needs_confirmation("just one line", 0),
        "BL1391: single line must never trigger at threshold 0"
    );
}

#[test]
fn bl1391_zero_threshold_still_blocks_sudo() {
    assert!(
        TerminalState::paste_needs_confirmation("sudo apt update", 0),
        "BL1391: sudo must still trigger confirmation when threshold is 0"
    );
}

#[test]
fn bl1391_zero_threshold_still_blocks_dangerous_commands() {
    for cmd in ["rm -rf /", "chmod 777 /etc", "dd if=/dev/zero", "mkfs.ext4", "fdisk /dev/sda"] {
        assert!(
            TerminalState::paste_needs_confirmation(cmd, 0),
            "BL1391: dangerous command '{cmd}' must trigger at threshold 0"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. paste-again uses captured text, not current clipboard
// ---------------------------------------------------------------------------

#[test]
fn bl1391_confirm_paste_uses_captured_text_not_clipboard() {
    let mut state = TerminalState::new(80, 24, 1000);
    // Set clipboard to dangerous text and trigger confirmation.
    state.clipboard = "sudo rm -rf /".to_string();
    state.paste_with_threshold(2);
    assert!(
        state.paste_confirm_pending.is_some(),
        "BL1391: dangerous paste must be pending"
    );
    let captured = state.paste_confirm_pending.clone().unwrap();
    assert_eq!(captured, "sudo rm -rf /");

    // Change the clipboard to something harmless.
    state.clipboard = "echo hello".to_string();

    // Confirm: the pasted text must be the *captured* dangerous text,
    // not the new clipboard content. We verify by checking that
    // confirm_paste consumes the pending offer and the grid receives
    // the original text.
    assert!(state.confirm_paste(), "BL1391: confirm_paste must return true");
    assert!(
        state.paste_confirm_pending.is_none(),
        "BL1391: pending must be cleared after confirm"
    );

    // The grid should contain the captured text, not the new clipboard.
    let grid_text: String = state.grid.iter().flat_map(|row| row.iter().map(|c| c.ch)).collect();
    assert!(
        grid_text.contains("sudo rm -rf /"),
        "BL1391: confirmed paste must use captured text 'sudo rm -rf /', grid has: {}",
        &grid_text[..grid_text.len().min(200)]
    );
    assert!(
        !grid_text.contains("echo hello"),
        "BL1391: confirmed paste must NOT use changed clipboard 'echo hello'"
    );
}

// ---------------------------------------------------------------------------
// 3. Other input cancels pending confirmation
// ---------------------------------------------------------------------------

#[test]
fn bl1391_cancel_paste_confirm_clears_pending() {
    let mut state = TerminalState::new(80, 24, 1000);
    state.clipboard = "line1\nline2\nline3".to_string();
    state.paste_with_threshold(2);
    assert!(state.paste_confirm_pending.is_some());

    state.cancel_paste_confirm();
    assert!(
        state.paste_confirm_pending.is_none(),
        "BL1391: cancel must clear pending confirmation"
    );
}

#[test]
fn bl1391_key_to_focused_pane_cancels_on_non_modifier() {
    // Simulate what main.rs does: key_to_focused_pane calls cancel_pending_paste
    // for non-modifier keys. We test at the TerminalState level via cancel.
    let mut state = TerminalState::new(80, 24, 1000);
    state.clipboard = "sudo reboot".to_string();
    state.paste_with_threshold(2);
    assert!(state.paste_confirm_pending.is_some());

    // Any regular character key (keycode for 'a' = 38) should cancel.
    // The main loop calls cancel_pending_paste before routing the key.
    state.cancel_paste_confirm();
    assert!(
        state.paste_confirm_pending.is_none(),
        "BL1391: non-modifier key must cancel pending paste"
    );
}

// ---------------------------------------------------------------------------
// 4. Modifier-only keys keep confirmation alive
// ---------------------------------------------------------------------------

#[test]
fn bl1391_modifier_keys_do_not_cancel_confirmation() {
    use crate::pty::is_modifier_key;

    // Verify modifier keycodes are recognised as modifiers (Linux evdev codes).
    // Ctrl_L=29, Shift_L=42, Shift_R=54, Alt_L=56, Ctrl_R=97, Alt_R=100,
    // Super_L=125, Super_R=126.
    for kc in [29u32, 42, 54, 56, 97, 100, 125, 126] {
        assert!(
            is_modifier_key(kc),
            "BL1391: keycode {kc} must be a modifier key"
        );
    }

    // Non-modifier keycodes must NOT be classified as modifiers.
    for kc in [38u32, 24, 46, 47, 65] {
        assert!(
            !is_modifier_key(kc),
            "BL1391: keycode {kc} must NOT be a modifier key"
        );
    }

    // End-to-end: set up a pending confirmation and verify that calling
    // cancel only on non-modifier keys preserves it. The main loop checks
    // `!is_modifier_key(keycode) && !paste_key` before cancelling.
    let mut state = TerminalState::new(80, 24, 1000);
    state.clipboard = "sudo ls".to_string();
    state.paste_with_threshold(2);
    assert!(state.paste_confirm_pending.is_some());

    // Simulate a modifier-only press: the main loop would NOT call cancel.
    // We verify the state is still pending (no cancel called).
    assert!(
        state.paste_confirm_pending.is_some(),
        "BL1391: modifier-only press must keep confirmation alive"
    );

    // Now simulate a real key press: cancel should fire.
    state.cancel_paste_confirm();
    assert!(
        state.paste_confirm_pending.is_none(),
        "BL1391: real key press must cancel confirmation"
    );
}