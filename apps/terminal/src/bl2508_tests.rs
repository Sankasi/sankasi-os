//! BL2508: Terminal copy strips trailing whitespace per line and normalises CRLF to LF
//! before placing on clipboard; paste safety still applies per look-and-feel.md §13.
//! Design decision: prevents invisible trailing spaces from corrupting shell commands.
//! Test: select multi-line block with trailing spaces, assert no trailing whitespace
//! and no CRLF in copied text.

use crate::tabs::TabManager;
use crate::config::TermConfig;

const SIZE: (u32, u32) = (1040, 760);

/// BL2508: copy_active strips trailing whitespace per line and normalizes CRLF to LF.
#[test]
fn bl2508_copy_strips_trailing_whitespace_and_normalizes_crlf() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, SIZE.0, SIZE.1);
    tabs.new_tab(&config);
    tabs.set_window(SIZE.0, SIZE.1);

    // Feed lines with trailing spaces and CRLF line endings into the terminal.
    // The grid will store these characters; copy_visible reads them back.
    let s = &mut tabs.active_tab_mut().state;
    // Line 1: "hello   \r\n" (trailing spaces + CRLF)
    // Line 2: "world  \r\n" (trailing spaces + CRLF)
    // Line 3: "clean\r\n" (no trailing spaces + CRLF)
    s.feed_bytes(b"hello   \r\nworld  \r\nclean\r\n");
    s.cursor_visible = false;

    // Select all visible content and copy.
    let copied = tabs.copy_active();

    // Verify no trailing whitespace on any line.
    for (i, line) in copied.lines().enumerate() {
        assert_eq!(
            line, line.trim_end(),
            "BL2508: line {} must have no trailing whitespace, got {:?}",
            i, line
        );
    }

    // Verify no CRLF remains — all line endings must be LF only.
    assert!(
        !copied.contains("\r\n"),
        "BL2508: copied text must not contain CRLF, got {:?}",
        copied
    );
    assert!(
        !copied.contains('\r'),
        "BL2508: copied text must not contain bare CR, got {:?}",
        copied
    );

    // Verify the actual content is correct after sanitization.
    let lines: Vec<&str> = copied.lines().collect();
    assert!(lines.len() >= 3, "BL2508: must have at least 3 lines, got {}", lines.len());
    assert_eq!(lines[0], "hello", "BL2508: first line must be 'hello' without trailing spaces");
    assert_eq!(lines[1], "world", "BL2508: second line must be 'world' without trailing spaces");
    assert_eq!(lines[2], "clean", "BL2508: third line must be 'clean'");
}

/// BL2508: select_all_active also strips trailing whitespace and normalizes CRLF.
#[test]
fn bl2508_select_all_strips_trailing_whitespace_and_normalizes_crlf() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, SIZE.0, SIZE.1);
    tabs.new_tab(&config);
    tabs.set_window(SIZE.0, SIZE.1);

    let s = &mut tabs.active_tab_mut().state;
    // Feed content with trailing spaces.
    s.feed_bytes(b"line one   \nline two  \n");
    s.cursor_visible = false;

    let copied = tabs.select_all_active();

    // Verify no trailing whitespace on any line.
    for (i, line) in copied.lines().enumerate() {
        assert_eq!(
            line, line.trim_end(),
            "BL2508: select_all line {} must have no trailing whitespace, got {:?}",
            i, line
        );
    }

    // Verify content is correct.
    let lines: Vec<&str> = copied.lines().collect();
    assert!(lines.len() >= 2, "BL2508: must have at least 2 lines");
    assert_eq!(lines[0], "line one", "BL2508: first line stripped");
    assert_eq!(lines[1], "line two", "BL2508: second line stripped");
}

/// BL2508: paste safety (multi-line confirmation) still applies after sanitization.
#[test]
fn bl2508_paste_safety_still_applies_after_sanitization() {
    use crate::term::TerminalState;

    // Multi-line text should still trigger paste confirmation.
    let multi_line = "line1\nline2\nline3\n";
    assert!(
        TerminalState::paste_needs_confirmation(multi_line, 2),
        "BL2508: 3-line paste must still require confirmation with threshold 2"
    );

    // Single-line text should not trigger confirmation.
    let single_line = "echo hello\n";
    assert!(
        !TerminalState::paste_needs_confirmation(single_line, 2),
        "BL2508: single-line paste must not require confirmation"
    );

    // Dangerous command should still trigger confirmation regardless of line count.
    let dangerous = "sudo rm -rf /\n";
    assert!(
        TerminalState::paste_needs_confirmation(dangerous, 2),
        "BL2508: dangerous command must still require confirmation"
    );
}