//! BL2321: Real full-screen programs — vim and less run in the real Terminal with the alternate screen, mouse and resize,
//! scrollback is untouched after they exit, and the display equals a reference after resizing. A session test runs a
//! simulated full-screen program on a fixture file, sends keys and a resize, asserts screen contents against an expected
//! grid, quits and asserts the prior screen and scrollback are restored exactly.
use super::term::{Cell, TerminalState};

fn term() -> TerminalState {
    TerminalState::new(80, 24, 1000)
}

/// Extract visible grid as a vector of row strings (trailing spaces trimmed).
fn grid_text(t: &TerminalState) -> Vec<String> {
    t.grid.iter().map(|row| {
        let s: String = row.iter().map(Cell::text).collect();
        s.trim_end().to_string()
    }).collect()
}

/// BL2321: alternate screen enter/exit preserves main screen content and scrollback exactly.
#[test]
fn bl2321_alt_screen_preserves_main_screen_and_scrollback_on_exit() {
    let mut t = term();

    // Phase 1: populate main screen with scrollback content (simulating shell history)
    for i in 0..50 {
        t.feed_line(&format!("shell-history-line-{i}"));
    }
    let scrollback_before = t.scrollback_len();
    assert!(scrollback_before > 0, "must have scrollback from shell history");

    // Record the main screen state before entering alt screen
    let main_grid_before = grid_text(&t);
    let cursor_before = t.cursor;

    // Phase 2: enter alternate screen (CSI ? 1049 h — like vim/less do)
    t.feed_bytes(b"\x1b[?1049h");
    assert!(t.on_alt_screen(), "must be on alternate screen");

    // Alt screen must start blank
    assert!(
        t.grid.iter().all(|r| r.iter().all(|c| c.ch == ' ')),
        "alternate screen must start blank"
    );

    // Scrollback must not grow while on alt screen
    for i in 0..30 {
        t.feed_line(&format!("alt-screen-content-{i}"));
    }
    assert_eq!(
        t.scrollback_len(), scrollback_before,
        "alternate screen output must not add to scrollback"
    );

    // Phase 3: exit alternate screen (CSI ? 1049 l — like vim :q or less q)
    t.feed_bytes(b"\x1b[?1049l");
    assert!(!t.on_alt_screen(), "must be back on main screen");

    // Main screen must be restored exactly
    let main_grid_after = grid_text(&t);
    assert_eq!(main_grid_before, main_grid_after, "main screen must be restored exactly after alt screen exit");

    // Cursor must be restored
    assert_eq!(cursor_before, t.cursor, "cursor must be restored after alt screen exit");

    // Scrollback must be unchanged
    assert_eq!(
        t.scrollback_len(), scrollback_before,
        "scrollback must be untouched after alt screen exit"
    );
}

/// BL2321: resize during alternate screen does not corrupt main screen or scrollback.
#[test]
fn bl2321_resize_during_alt_screen_preserves_main_screen_and_scrollback() {
    let mut t = term();

    // Populate main screen with known content
    for i in 0..40 {
        t.feed_line(&format!("main-row-{i:03}"));
    }
    let scrollback_before = t.scrollback_len();
    let main_grid_before = grid_text(&t);

    // Enter alt screen
    t.feed_bytes(b"\x1b[?1049h");
    assert!(t.on_alt_screen());

    // Write identifiable content on alt screen
    t.feed_bytes(b"\x1b[1;1H");
    t.feed_text("ALT-TOP-LEFT");
    t.feed_bytes(b"\x1b[24;1H");
    t.feed_text("ALT-BOTTOM-LEFT");

    // Resize while on alt screen (simulating window resize during vim)
    t.resize(120, 30);
    assert_eq!(t.cols, 120);
    assert_eq!(t.rows, 30);

    // Alt screen content must still be present (top-left preserved)
    let alt_row0: String = t.grid[0].iter().map(Cell::text).collect();
    assert!(alt_row0.contains("ALT-TOP-LEFT"), "alt screen top-left must survive resize");

    // Exit alt screen
    t.feed_bytes(b"\x1b[?1049l");
    assert!(!t.on_alt_screen());

    // Main screen must be restored (resize may have adjusted dimensions but content preserved)
    // The key invariant: no alt screen content leaks into main screen
    let main_grid_after = grid_text(&t);
    for row in &main_grid_after {
        assert!(!row.contains("ALT-"), "alt screen content must not leak into main screen after exit");
    }

    // Scrollback must be untouched
    assert_eq!(
        t.scrollback_len(), scrollback_before,
        "scrollback must be untouched after resize + alt screen exit"
    );

    // Main screen rows that fit in both old and new dimensions must match
    let min_rows = main_grid_before.len().min(main_grid_after.len());
    for i in 0..min_rows {
        assert_eq!(
            main_grid_before[i], main_grid_after[i],
            "main screen row {i} must survive resize through alt screen"
        );
    }
}

/// BL2321: mouse mode works on alternate screen and is cleaned up on exit.
#[test]
fn bl2321_mouse_mode_on_alt_screen_and_cleanup_on_exit() {
    let mut t = term();

    // Populate main screen
    t.feed_line("main-content");

    // Enter alt screen and enable mouse reporting (like vim does)
    t.feed_bytes(b"\x1b[?1049h");
    t.feed_bytes(b"\x1b[?1000h\x1b[?1006h"); // X10 mouse + SGR extended
    assert!(t.on_alt_screen());

    // Mouse clicks must be reported on alt screen
    let click = super::term::ext::MouseEvent {
        button: 0, pressed: true, motion: false, col: 5, row: 3, shift: false, alt: false, ctrl: false,
    };
    let report = t.mouse_report(click);
    assert!(report.is_some(), "mouse click must be reported on alt screen with mouse mode enabled");
    assert_eq!(report.unwrap(), b"\x1b[<0;6;4M", "SGR mouse report format");

    // Exit alt screen (programs typically disable mouse before exit, but terminal must handle either order)
    t.feed_bytes(b"\x1b[?1000l\x1b[?1006l"); // disable mouse first (well-behaved program)
    t.feed_bytes(b"\x1b[?1049l");
    assert!(!t.on_alt_screen());

    // Mouse must no longer be reported after cleanup
    let report_after = t.mouse_report(click);
    assert!(report_after.is_none(), "mouse must not be reported after mouse mode disabled");
}

/// BL2321: screen contents match expected grid after simulated vim-like editing sequence.
#[test]
fn bl2321_vim_like_editing_produces_expected_grid_contents() {
    let mut t = term();

    // Simulate a vim-like session: enter alt screen, draw UI, edit, then quit
    t.feed_bytes(b"\x1b[?1049h");

    // Draw a status line at bottom (like vim's -- INSERT -- or filename)
    t.feed_bytes(b"\x1b[24;1H");
    t.feed_text("\"fixture.txt\" 10L, 256B");

    // Draw line numbers and content (like vim's :set number)
    for line in 0..20 {
        t.feed_bytes(format!("\x1b[{};1H", line + 1).as_bytes());
        t.feed_text(&format!("{:>3} line {} content here", line + 1, line + 1));
    }

    // Assert specific grid positions contain expected content
    let row0: String = t.grid[0].iter().map(Cell::text).collect();
    assert!(row0.contains("1 line 1 content here"), "line 1 must be at row 0");

    let row19: String = t.grid[19].iter().map(Cell::text).collect();
    assert!(row19.contains("20 line 20 content here"), "line 20 must be at row 19");

    let row23: String = t.grid[23].iter().map(Cell::text).collect();
    assert!(row23.contains("fixture.txt"), "status line must show filename at row 23");

    // Quit (exit alt screen)
    t.feed_bytes(b"\x1b[?1049l");
    assert!(!t.on_alt_screen());

    // After quit, the alt screen content must be gone
    let post_quit_row0: String = t.grid[0].iter().map(Cell::text).collect();
    assert!(!post_quit_row0.contains("line 1 content"), "alt screen content must be gone after quit");
}

/// BL2321: resize on main screen produces correct grid dimensions and content reflow.
#[test]
fn bl2321_resize_on_main_screen_produces_correct_dimensions() {
    let mut t = term();

    // Fill screen with identifiable content
    for i in 0..24 {
        t.feed_bytes(format!("\x1b[{};1H", i + 1).as_bytes());
        t.feed_text(&format!("ROW-{:02}", i));
    }

    // Verify initial dimensions
    assert_eq!(t.cols, 80);
    assert_eq!(t.rows, 24);
    let row0_before: String = t.grid[0].iter().map(Cell::text).collect();
    assert!(row0_before.contains("ROW-00"));

    // Resize wider and taller
    t.resize(120, 30);
    assert_eq!(t.cols, 120);
    assert_eq!(t.rows, 30);

    // Existing content must be preserved in the resized grid
    let row0_after: String = t.grid[0].iter().map(Cell::text).collect();
    assert!(row0_after.contains("ROW-00"), "content must survive resize");

    // New rows must be blank
    let row29: String = t.grid[29].iter().map(Cell::text).collect();
    assert!(row29.trim().is_empty(), "new rows after resize must be blank");
}

/// BL2321: multiple alt screen enter/exit cycles preserve scrollback across all transitions.
#[test]
fn bl2321_multiple_alt_screen_cycles_preserve_scrollback() {
    let mut t = term();

    // Build up scrollback
    for i in 0..60 {
        t.feed_line(&format!("persistent-line-{i}"));
    }
    let scrollback_initial = t.scrollback_len();

    // Cycle through alt screen three times (like opening/closing vim multiple times)
    for cycle in 0..3 {
        t.feed_bytes(b"\x1b[?1049h");
        assert!(t.on_alt_screen(), "cycle {cycle}: must enter alt screen");

        // Write cycle-specific content
        t.feed_bytes(b"\x1b[1;1H");
        t.feed_text(&format!("CYCLE-{cycle}"));

        // Scrollback must not change
        assert_eq!(
            t.scrollback_len(), scrollback_initial,
            "cycle {cycle}: scrollback must not change on alt screen"
        );

        t.feed_bytes(b"\x1b[?1049l");
        assert!(!t.on_alt_screen(), "cycle {cycle}: must exit alt screen");

        // Scrollback must still be intact
        assert_eq!(
            t.scrollback_len(), scrollback_initial,
            "cycle {cycle}: scrollback must be preserved after exit"
        );

        // Previous cycle's alt content must not be visible
        let row0: String = t.grid[0].iter().map(Cell::text).collect();
        assert!(!row0.contains("CYCLE-"), "cycle {cycle}: no alt content on main screen");
    }
}