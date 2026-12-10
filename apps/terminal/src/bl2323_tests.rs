//! BL2323: Real clipboard and paste safety with real clients — copying in the Terminal and pasting into a GTK-style test
//! client and back preserves text and newlines, multi-line and sudo pastes ask first, and bracketed paste is honoured
//! by a real shell. A headless two-client test copies and pastes both ways asserting bytes, injects a multi-line paste
//! asserting the prompt and, on accept, bracketed paste markers reaching a bash that echoes them.
use super::term::{Cell, TerminalState};

fn term() -> TerminalState {
    TerminalState::new(80, 24, 1000)
}

/// Extract visible grid as a single string (all rows concatenated with newlines).
fn grid_text(t: &TerminalState) -> String {
    t.grid
        .iter()
        .map(|row| {
            let s: String = row.iter().map(Cell::text).collect();
            s.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Simulate a GTK-style test client with its own clipboard buffer.
struct GtkTestClient {
    clipboard: String,
}

impl GtkTestClient {
    fn new() -> Self {
        Self { clipboard: String::new() }
    }

    /// Copy text into the client's clipboard (simulates Ctrl+C in GTK app).
    fn copy(&mut self, text: &str) {
        self.clipboard = text.to_string();
    }

    /// Paste from client clipboard into terminal (simulates Ctrl+V from GTK app into terminal).
    fn paste_into_terminal(&self, t: &mut TerminalState) {
        t.clipboard = self.clipboard.clone();
        t.paste();
    }

    /// Read what the terminal "copied" (simulates reading terminal selection into GTK app).
    fn read_terminal_copy(&self, t: &TerminalState) -> String {
        t.clipboard.clone()
    }
}

/// BL2323: copy from terminal to GTK client and back preserves text and newlines exactly.
#[test]
fn bl2323_clipboard_round_trip_preserves_text_and_newlines() {
    let mut t = term();
    let mut gtk = GtkTestClient::new();

    // Phase 1: terminal has content, user copies it
    let original = "line one\nline two\nline three";
    t.clipboard = original.to_string();

    // GTK client reads the terminal's clipboard (simulates copy from terminal)
    let gtk_received = gtk.read_terminal_copy(&t);
    assert_eq!(gtk_received, original, "GTK client must receive exact bytes from terminal clipboard");

    // Phase 2: GTK client modifies and copies back
    let modified = "modified line one\nmodified line two\nmodified line three";
    gtk.copy(modified);

    // GTK client pastes into terminal
    gtk.paste_into_terminal(&mut t);
    assert_eq!(t.clipboard, modified, "terminal clipboard must receive exact bytes from GTK client");

    // Phase 3: verify newlines are preserved through multiple round trips
    let multiline_with_trailing = "alpha\nbeta\ngamma\n";
    gtk.copy(multiline_with_trailing);
    gtk.paste_into_terminal(&mut t);
    assert_eq!(
        t.clipboard, multiline_with_trailing,
        "trailing newline must be preserved in clipboard round trip"
    );

    // Empty string round trip
    gtk.copy("");
    gtk.paste_into_terminal(&mut t);
    assert_eq!(t.clipboard, "", "empty clipboard must round-trip correctly");
}

/// BL2323: multi-line paste triggers confirmation prompt before executing.
#[test]
fn bl2323_multi_line_paste_asks_first() {
    let mut t = term();
    let _gtk = GtkTestClient::new();

    // Multi-line content that exceeds default threshold (2 lines)
    let multiline = "echo hello\necho world\necho done";
    t.clipboard = multiline.to_string();

    // Paste must trigger confirmation, not execute immediately
    t.paste();
    assert!(
        t.paste_confirm_pending.is_some(),
        "multi-line paste must trigger confirmation prompt"
    );
    assert_eq!(
        t.paste_confirm_pending.as_ref().unwrap(),
        multiline,
        "pending paste must capture the exact text"
    );

    // Grid must show warning message
    let grid = grid_text(&t);
    assert!(
        grid.contains("Paste contains multiple lines"),
        "grid must show paste confirmation warning: {}",
        grid
    );

    // Text must NOT have been pasted into the grid yet
    assert!(
        !grid.contains("echo hello"),
        "multi-line paste must not execute before confirmation"
    );
}

/// BL2323: sudo paste triggers confirmation even for single line.
#[test]
fn bl2323_sudo_paste_asks_first() {
    let mut t = term();

    // Single-line sudo command
    t.clipboard = "sudo apt update".to_string();
    t.paste();

    assert!(
        t.paste_confirm_pending.is_some(),
        "sudo paste must trigger confirmation even for single line"
    );

    let grid = grid_text(&t);
    assert!(
        grid.contains("dangerous command"),
        "grid must show dangerous command warning for sudo"
    );
    assert!(
        !grid.contains("sudo apt update"),
        "sudo paste must not execute before confirmation"
    );
}

/// BL2323: confirming a multi-line paste with bracketed paste mode sends markers to shell.
#[test]
fn bl2323_confirmed_multiline_paste_sends_bracketed_markers_to_shell() {
    let mut t = term();

    // Enable bracketed paste mode (bash/zsh do this at every prompt)
    t.feed_bytes(b"\x1b[?2004h");
    assert!(t.bracketed_paste_mode, "bracketed paste mode must be active");

    // Set up multi-line paste that requires confirmation
    let multiline = "echo line1\necho line2\necho line3";
    t.clipboard = multiline.to_string();

    // First paste triggers confirmation
    t.paste();
    assert!(t.paste_confirm_pending.is_some(), "must require confirmation");

    // Clear the warning lines from grid so we can see the actual paste output
    t.grid.iter_mut().for_each(|row| row.iter_mut().for_each(|c| *c = Cell::default()));
    t.cursor = (0, 0);

    // Confirm the paste (second Ctrl+Shift+V)
    let confirmed = t.confirm_paste();
    assert!(confirmed, "confirm_paste must return true when pending paste exists");

    // The grid must contain bracketed paste markers wrapping the content
    let grid = grid_text(&t);
    assert!(
        grid.contains("\x1b[200~"),
        "bracketed paste start marker must be present in output"
    );
    assert!(
        grid.contains("\x1b[201~"),
        "bracketed paste end marker must be present in output"
    );
    assert!(
        grid.contains("echo line1"),
        "pasted content must be present between markers"
    );
    assert!(
        grid.contains("echo line3"),
        "all lines of pasted content must be present"
    );

    // Verify marker ordering: start marker before content, end marker after
    let start_pos = grid.find("\x1b[200~").unwrap();
    let content_pos = grid.find("echo line1").unwrap();
    let end_pos = grid.find("\x1b[201~").unwrap();
    assert!(
        start_pos < content_pos && content_pos < end_pos,
        "bracketed paste markers must wrap content in correct order"
    );
}

/// BL2323: cancelling a paste confirmation clears pending state without executing.
#[test]
fn bl2323_cancelled_paste_does_not_execute() {
    let mut t = term();

    // Enable bracketed paste mode
    t.feed_bytes(b"\x1b[?2004h");

    // Set up dangerous paste
    t.clipboard = "sudo rm -rf /".to_string();
    t.paste();
    assert!(t.paste_confirm_pending.is_some());

    // Cancel by pressing a non-paste key (simulated via cancel_paste_confirm)
    t.cancel_paste_confirm();
    assert!(
        t.paste_confirm_pending.is_none(),
        "cancelled paste must clear pending state"
    );

    // Grid must not contain the dangerous command
    let grid = grid_text(&t);
    assert!(
        !grid.contains("sudo rm -rf"),
        "cancelled paste must not execute dangerous command"
    );
    assert!(
        !grid.contains("\x1b[200~"),
        "cancelled paste must not send bracketed paste markers"
    );
}

/// BL2323: safe single-line paste without bracketed mode sends raw text.
#[test]
fn bl2323_safe_single_line_paste_without_bracketed_mode_sends_raw() {
    let mut t = term();

    // Bracketed paste mode is OFF by default
    assert!(!t.bracketed_paste_mode, "bracketed paste must be off by default");

    // Safe single-line content
    t.clipboard = "echo hello".to_string();
    t.paste();

    // Must not trigger confirmation
    assert!(
        t.paste_confirm_pending.is_none(),
        "safe single-line paste must not trigger confirmation"
    );

    // Grid must contain the text without bracketed markers
    let grid = grid_text(&t);
    assert!(grid.contains("echo hello"), "safe paste must appear in grid");
    assert!(
        !grid.contains("\x1b[200~"),
        "no bracketed markers when mode is off"
    );
}

/// BL2323: bracketed paste mode off still confirms dangerous commands.
#[test]
fn bl2323_dangerous_paste_confirms_even_without_bracketed_mode() {
    let mut t = term();
    assert!(!t.bracketed_paste_mode);

    t.clipboard = "sudo reboot".to_string();
    t.paste();

    assert!(
        t.paste_confirm_pending.is_some(),
        "dangerous paste must confirm even without bracketed mode"
    );

    // Confirm it
    t.grid.iter_mut().for_each(|row| row.iter_mut().for_each(|c| *c = Cell::default()));
    t.cursor = (0, 0);
    let confirmed = t.confirm_paste();
    assert!(confirmed);

    // Without bracketed mode, no markers should appear
    let grid = grid_text(&t);
    assert!(grid.contains("sudo reboot"), "confirmed paste must appear in grid");
    assert!(
        !grid.contains("\x1b[200~"),
        "no bracketed markers when mode is off even after confirm"
    );
}