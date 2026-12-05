//! BL600: fixture clipboard offers pass through the real shortcut and PTY path.
use super::*;
use crate::pty::PtySession;
use std::time::{Duration, Instant};

const READY: &[u8] = b"\x1eCA4-READY\x1f";
const BARRIER: &[u8] = b"\x1eCA4-BARRIER\x1f";

struct Clipboard(String);
impl ClipboardIo for Clipboard {
    fn set_text(&mut self, _: &str) { panic!("paste must not replace the clipboard"); }
    fn read_text(&mut self) -> Option<String> { Some(self.0.clone()) }
}

fn read_through(pty: &PtySession, marker: &[u8]) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut out = Vec::new();
    while !out.ends_with(marker) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "PTY output timed out: {out:?}");
        let mut fd = libc::pollfd { fd: pty.fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: poll borrows one initialized pollfd for this call only.
        let result = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().min(5000) as i32) };
        if result < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { continue; }
        assert!(result > 0, "PTY did not reach its barrier: {out:?}");
        let mut bytes = [0u8; 4096];
        let count = pty.read_output(&mut bytes).expect("read the real PTY");
        out.extend_from_slice(&bytes[..count]);
    }
    out.truncate(out.len() - marker.len());
    out
}

/// A FIFO barrier proves that no pasted byte reached the child before it.
/// This avoids using a sleep or an empty nonblocking read as negative evidence.
fn barrier(pty: &PtySession) -> Vec<u8> {
    assert_eq!(pty.write_input(BARRIER), BARRIER.len());
    read_through(pty, BARRIER)
}

fn recipient() -> PtySession {
    // The fixture is data for cat, never a command executed by the shell.
    let pty = PtySession::spawn("/bin/sh", &["-c", r"stty raw -echo; printf '\036CA4-READY\037'; exec cat"],
                                    None, 120, 24, &[]).expect("spawn real clipboard recipient");
    assert!(read_through(&pty, READY).is_empty());
    pty
}

struct Rig {
    config: TermConfig,
    font: FontCache,
    tabs: TabManager,
    clipboard: Clipboard,
}
impl Rig {
    fn new(config: TermConfig, clipboard: String, bracketed: bool) -> Self {
        let pty = recipient();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let tab = tabs.active_tab_mut();
        tab.pty_fd = Some(pty.fd());
        tab.pty = Some(pty);
        tab.state.bracketed_paste_mode = bracketed;
        Self { font: FontCache::new(config.font_size), config, tabs, clipboard: Clipboard(clipboard) }
    }
    fn paste(&mut self) {
        assert_eq!(handle(KEY_V, true, true, &mut self.config, &mut self.font,
                          &mut self.tabs, &mut self.clipboard, (1280, 800)), Handled::Redraw);
    }
    fn pty(&self) -> &PtySession {
        let index = self.tabs.active_pane_index();
        if index == 0 { self.tabs.active().unwrap().pty.as_ref().unwrap() }
        else { self.tabs.active_pane(index).unwrap().pty.as_ref().unwrap() }
    }
    fn pending(&self) -> Option<&str> {
        let index = self.tabs.active_pane_index();
        if index == 0 { self.tabs.active().unwrap().state.paste_confirm_pending.as_deref() }
        else { self.tabs.active_pane(index).unwrap().state.paste_confirm_pending.as_deref() }
    }
}

#[test]
fn bl600_fixture_clipboards_are_held_until_confirmation_on_a_real_pty() {
    let cases: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/ca4-paste.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let text = case["clipboard"].as_str().unwrap();
        let config = TermConfig::from_json(&case["config"].to_string()).unwrap();
        // Use the persisted terminal.json representation, not only an in-memory field.
        let config = TermConfig::from_json(&config.to_json()).unwrap();
        assert_eq!(config.paste_confirm_lines as u64, case["config"]["paste_confirm_lines"].as_u64().unwrap());
        let confirm = case["confirm"].as_bool().unwrap();
        for bracketed in [false, true] {
            let mut rig = Rig::new(config.clone(), text.into(), bracketed);
            rig.paste();
            if confirm {
                assert_eq!(rig.pending(), Some(text), "{name}: keep the exact original offer");
                assert!(barrier(rig.pty()).is_empty(), "{name}: no byte may reach the process before confirmation");
                let state = &rig.tabs.active().unwrap().state;
                let screen = state.grid.iter().map(|r| r.iter().map(|c| c.ch).collect::<String>()).collect::<Vec<_>>().join("\n");
                assert!(screen.contains("Paste contains multiple lines or a dangerous command"));
                // A changed clipboard cannot replace the offer being confirmed.
                rig.clipboard.0 = "replacement must not be inserted".into();
                rig.paste();
            }
            assert_eq!(rig.pending(), None, "{name}: confirmed/safe paste has no pending offer");
            let body = text.replace("\r\n", "\n").replace('\n', "\r");
            let expected = if bracketed { format!("\x1b[200~{body}\x1b[201~") } else { body };
            assert_eq!(barrier(rig.pty()), expected.as_bytes(), "{name}: exact process input, bracketed={bracketed}");
            assert!(barrier(rig.pty()).is_empty(), "{name}: the offer is inserted exactly once");
        }
    }
}

#[test]
fn bl600_non_paste_input_cancels_the_live_pending_offer() {
    for kind in ["escape", "text", "shortcut"] {
        let mut rig = Rig::new(TermConfig::default(), "first\nsecond".into(), false);
        rig.paste();
        assert_eq!(rig.pending(), Some("first\nsecond"));
        assert!(barrier(rig.pty()).is_empty());
        let expected = match kind {
            "escape" => {
                rig.tabs.key_to_focused_pane(1, false, false, &rig.config);
                b"\x1b".as_slice()
            }
            "text" => {
                assert!(rig.tabs.type_text_to_focused_pane("typed"));
                b"typed".as_slice()
            }
            _ => {
                handle(KEY_A, true, true, &mut rig.config, &mut rig.font, &mut rig.tabs,
                       &mut rig.clipboard, (1280, 800));
                b"".as_slice()
            }
        };
        assert_eq!(rig.pending(), None, "{kind}: cancel the original pending offer");
        assert_eq!(barrier(rig.pty()), expected, "{kind}: only ordinary input reaches the recipient");
        rig.paste();
        assert_eq!(rig.pending(), Some("first\nsecond"), "{kind}: next paste asks again instead of confirming stale text");
        assert!(barrier(rig.pty()).is_empty());
        // Re-pressing shortcut modifiers must not cancel its confirmation.
        rig.tabs.key_to_focused_pane(29, false, true, &rig.config);
        rig.tabs.key_to_focused_pane(42, true, true, &rig.config);
        assert_eq!(rig.pending(), Some("first\nsecond"));
        rig.paste();
        assert_eq!(barrier(rig.pty()), b"first\rsecond");
    }
}

#[test]
fn bl600_split_paste_and_cancellation_stay_with_the_focused_pty() {
    let mut rig = Rig::new(TermConfig::default(), "first\nsecond".into(), true);
    rig.paste();
    assert!(barrier(rig.pty()).is_empty());
    rig.tabs.split_vertical(&rig.config);
    // BL3041: the split moved the focus to the new pane
    assert_eq!(rig.tabs.active_pane_index(), 1);
    rig.tabs.active_pane_mut().unwrap().pty = Some(recipient());
    rig.tabs.active_pane_mut().unwrap().state.bracketed_paste_mode = true;
    rig.paste();
    assert_eq!(rig.pending(), Some("first\nsecond"));
    assert!(barrier(rig.pty()).is_empty());
    rig.tabs.key_to_focused_pane(1, false, false, &rig.config);
    assert_eq!(rig.pending(), None);
    assert_eq!(barrier(rig.pty()), b"\x1b");
    let background = rig.tabs.active().unwrap();
    assert_eq!(background.state.paste_confirm_pending.as_deref(), Some("first\nsecond"),
               "a different pane's offer must not be accepted or cancelled");
    assert!(barrier(background.pty.as_ref().unwrap()).is_empty());
    rig.paste();
    assert!(barrier(rig.pty()).is_empty());
    rig.paste();
    assert_eq!(barrier(rig.pty()), b"\x1b[200~first\rsecond\x1b[201~");
    assert!(barrier(rig.tabs.active().unwrap().pty.as_ref().unwrap()).is_empty());
}

#[path = "bl1392_tests.rs"]
mod bl1392_tests;
