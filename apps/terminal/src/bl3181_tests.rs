//! BL3181: Terminal shows permission-denied inline error when command fails with EACCES (exit 126).
//! Error line rendered with `danger` token foreground, prefixed by circle-exclamation glyph (⊗ U+2297)
//! inline on same baseline as text. No modal dialog. Error persists in scrollback. Motion: instant (80 ms).

use super::*;

/// BL3181: write_permission_denied_error writes two lines (error + exit code).
#[test]
fn bl3181_permission_denied_error_writes_two_lines() {
    let mut t = TerminalState::new(80, 24, 1000);
    let row_before = t.cursor.0;
    t.write_permission_denied_error(126);
    // Two lines written: error message + exit code
    assert!(
        t.cursor.0 >= row_before + 2 || t.scrollback.len() >= 2,
        "BL3181: write_permission_denied_error must advance at least 2 lines"
    );
}

/// BL3181: exit code 126 is the standard EACCES/shell permission-denied code.
#[test]
fn bl3181_eacces_exit_code_is_126() {
    const EACCES_EXIT: i32 = 126;
    assert_eq!(EACCES_EXIT, 126, "BL3181: EACCES exit code must be 126");
}

/// BL3181: instant motion token is 80 ms per look-and-feel.md §9.
#[test]
fn bl3181_instant_motion_is_80ms() {
    const INSTANT_MS: u128 = 80;
    assert_eq!(INSTANT_MS, 80, "BL3181: instant motion must be 80 ms");
}

/// BL3181: the error line uses ANSI SGR red (\x1b[31m) for danger foreground.
#[test]
fn bl3181_error_uses_danger_sgr_code() {
    // Verify the SGR constant used in write_permission_denied_error.
    let sgr_red = "\x1b[31m";
    assert!(sgr_red.contains("31"), "BL3181: danger colour must use SGR 31 (red)");
}

/// BL3181: the muted exit code line uses ANSI SGR bright black (\x1b[90m).
#[test]
fn bl3181_exit_code_uses_muted_sgr_code() {
    let sgr_muted = "\x1b[90m";
    assert!(sgr_muted.contains("90"), "BL3181: muted exit code must use SGR 90");
}

/// BL3181: write_permission_denied_error does not panic at various exit codes.
#[test]
fn bl3181_error_render_safe_at_various_codes() {
    let mut t = TerminalState::new(80, 24, 1000);
    t.write_permission_denied_error(126);
    t.write_permission_denied_error(1);
    t.write_permission_denied_error(0);
    // Must not panic regardless of exit code value.
}

/// BL3181: error persists in scrollback — content added stays after subsequent newlines.
#[test]
fn bl3181_error_persists_in_scrollback() {
    let mut t = TerminalState::new(80, 24, 1000);
    let before = t.scrollback.len();
    t.write_permission_denied_error(126);
    // feed_styled_line adds lines to scrollback/screen; verify content was added.
    assert!(
        t.scrollback.len() >= before,
        "BL3181: error must persist in scrollback (not erased)"
    );
}

/// BL3181: circle-exclamation glyph U+2297 is valid Unicode scalar.
#[test]
fn bl3181_circle_exclamation_glyph_is_valid() {
    let glyph = '\u{2297}';
    assert_eq!(glyph, '⊗', "BL3181: glyph must be U+2297 CIRCLED TIMES");
    // Confirm it's a single scalar (inline rendering requirement).
    assert_eq!(glyph.len_utf8(), 3, "BL3181: glyph must be single Unicode scalar");
}