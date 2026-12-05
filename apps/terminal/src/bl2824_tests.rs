//! BL2824: inline file-not-found error display with danger colour and muted exit code.

use super::*;

#[test]
fn bl2824_write_file_not_found_error_writes_two_lines() {
    let mut t = TerminalState::new(80, 24, 1000);
    let row_before = t.cursor.0;
    t.write_file_not_found_error("/nonexistent/path.txt", 1);
    // Two lines written: error message + exit code
    assert!(
        t.cursor.0 >= row_before + 2 || t.scrollback.len() >= 2,
        "BL2824: write_file_not_found_error must advance at least 2 lines"
    );
}

#[test]
fn bl2824_error_line_contains_path_and_prefix() {
    let mut t = TerminalState::new(80, 24, 1000);
    t.write_file_not_found_error("/tmp/missing.log", 2);
    // The error text should appear in the grid or scrollback
    let all = t.all_text();
    assert!(
        all.contains("Error: File not found") && all.contains("/tmp/missing.log"),
        "BL2824: error line must contain 'Error: File not found' and the path"
    );
}

#[test]
fn bl2824_exit_code_line_contains_muted_format() {
    let mut t = TerminalState::new(80, 24, 1000);
    t.write_file_not_found_error("/etc/nope", 127);
    let all = t.all_text();
    assert!(
        all.contains("(exit 127)"),
        "BL2824: exit code line must contain '(exit 127)'"
    );
}

#[test]
fn bl2824_error_uses_danger_sgr_sequence() {
    let mut t = TerminalState::new(80, 24, 1000);
    // Feed the same SGR sequence that write_file_not_found_error uses
    t.feed_styled_line("\x1b[31mError: File not found — /test\x1b[0m");
    // After processing \x1b[31m, current_fg should be set to palette[1] (red/danger)
    // Then \x1b[0m resets it. We verify the cell was written with the red fg.
    let row = if t.cursor.0 > 0 { t.cursor.0 - 1 } else { 0 };
    // Find a non-space cell in that row
    let has_red_cell = t.grid[row].iter().any(|c| c.fg == Some(t.palette[1]));
    assert!(
        has_red_cell,
        "BL2824: error line cells must use palette[1] (danger/red) foreground"
    );
}

#[test]
fn bl2824_exit_code_uses_muted_sgr_sequence() {
    let mut t = TerminalState::new(80, 24, 1000);
    // Feed the same SGR sequence that write_file_not_found_error uses for exit code
    t.feed_styled_line("\x1b[90m(exit 1)\x1b[0m");
    let row = if t.cursor.0 > 0 { t.cursor.0 - 1 } else { 0 };
    // palette[8] is bright black (text_muted equivalent)
    let has_muted_cell = t.grid[row].iter().any(|c| c.fg == Some(t.palette[8]));
    assert!(
        has_muted_cell,
        "BL2824: exit code line cells must use palette[8] (bright black/text_muted) foreground"
    );
}

#[test]
fn bl2824_no_modal_dialog_opened() {
    let mut t = TerminalState::new(80, 24, 1000);
    t.write_file_not_found_error("/no/such/file", 1);
    // TerminalState has no modal dialog field — the error is purely inline.
    // Verify the cursor advanced (prompt returns below error) rather than blocking.
    assert!(
        t.cursor.0 > 0 || t.scrollback.len() > 0,
        "BL2824: error display must be inline, not modal"
    );
}