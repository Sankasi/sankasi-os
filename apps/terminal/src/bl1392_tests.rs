//! BL1392: real PTY-negotiated bracketed paste shares the normal safety gate.
use super::*;

impl Rig {
    fn current_mode(&self) -> bool {
        let pane = self.tabs.active_pane_index();
        if pane == 0 {
            self.tabs.active().unwrap().state.bracketed_paste_mode
        } else {
            self.tabs
                .active_pane(pane)
                .unwrap()
                .state
                .bracketed_paste_mode
        }
    }
    fn negotiate(&mut self, enabled: bool) {
        assert_ne!(
            self.current_mode(),
            enabled,
            "test must observe an actual mode transition"
        );
        // The raw cat recipient echoes the control request as child PTY output.
        // Consume it through the same poll_output/VT parser used by the app;
        // never set the TerminalState mode flag directly.
        let request = if enabled {
            b"\x1b[?2004h"
        } else {
            b"\x1b[?2004l"
        };
        assert_eq!(self.pty().write_input(request), request.len());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.tabs.poll_output();
            if self.current_mode() == enabled {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "child output did not negotiate bracketed mode"
            );
            let mut fd = libc::pollfd {
                fd: self.pty().fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one initialized pollfd borrowed for the bounded wait.
            let result = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().min(5000) as i32) };
            if result < 0
                && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
            {
                continue;
            }
            assert!(result > 0, "PTY mode negotiation timed out");
        }
        assert!(
            barrier(self.pty()).is_empty(),
            "mode negotiation must leave no unread echo"
        );
    }
    fn negotiated(config: TermConfig, text: &str, bracketed: bool) -> Self {
        let mut rig = Rig::new(config, text.into(), false);
        rig.negotiate(true);
        if !bracketed {
            rig.negotiate(false);
        }
        rig
    }
    fn screen(&self) -> String {
        self.tabs
            .active()
            .unwrap()
            .state
            .grid
            .iter()
            .map(|row| row.iter().map(|c| c.ch).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
fn delivered(text: &str, bracketed: bool) -> Vec<u8> {
    let body = text.replace("\r\n", "\n").replace('\n', "\r");
    if bracketed {
        format!("\x1b[200~{body}\x1b[201~").into_bytes()
    } else {
        body.into_bytes()
    }
}

#[test]
fn bl1392_negotiated_modes_have_identical_safety_decisions_and_warning_screens() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/ca4-paste.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let text = case["clipboard"].as_str().unwrap();
        let config = TermConfig::from_json(&case["config"].to_string()).unwrap();
        let confirm = case["confirm"].as_bool().unwrap();
        let mut normal_warning = None;
        for bracketed in [false, true] {
            let mut rig = Rig::negotiated(config.clone(), text, bracketed);
            rig.paste();
            assert_eq!(rig.current_mode(), bracketed);
            if confirm {
                let early = barrier(rig.pty());
                assert!(early.is_empty(),
                    "{name}: neither content nor a bracket marker may escape before consent: {early:?}");
                assert_eq!(
                    rig.pending(),
                    Some(text),
                    "{name}: mode={bracketed} must guard the exact offer"
                );
                let warning = rig.screen();
                assert!(warning.contains("Paste contains multiple lines or a dangerous command"));
                if bracketed {
                    assert_eq!(
                        Some(&warning),
                        normal_warning.as_ref(),
                        "{name}: same visible safety warning"
                    );
                } else {
                    normal_warning = Some(warning);
                }
                // Ordinary shortcut modifiers cannot accidentally accept/cancel a paste.
                rig.tabs.key_to_focused_pane(29, false, true, &rig.config);
                rig.tabs.key_to_focused_pane(42, true, true, &rig.config);
                assert_eq!(rig.pending(), Some(text));
                assert!(barrier(rig.pty()).is_empty());
                rig.clipboard.0 = "replacement clipboard".into();
                rig.paste();
            }
            assert_eq!(rig.pending(), None);
            assert_eq!(
                barrier(rig.pty()),
                delivered(text, bracketed),
                "{name}: only the accepted offer reaches the child, mode={bracketed}"
            );
            assert!(
                barrier(rig.pty()).is_empty(),
                "{name}: exactly one delivery"
            );
        }
    }
}

#[test]
fn bl1392_mode_changes_while_waiting_preserve_the_offer_and_never_emit_early_markers() {
    for initial in [false, true] {
        for (text, threshold) in [("first\r\nsecond", 2), ("SuDo --version", 0)] {
            let mut config = TermConfig::default();
            config.paste_confirm_lines = threshold;
            let mut rig = Rig::negotiated(config, text, initial);
            rig.paste();
            assert_eq!(rig.pending(), Some(text));
            assert!(barrier(rig.pty()).is_empty());
            rig.negotiate(!initial);
            assert_eq!(
                rig.pending(),
                Some(text),
                "shell output must not accept or cancel the pending offer"
            );
            assert!(barrier(rig.pty()).is_empty());
            rig.clipboard.0 = "changed after mode negotiation".into();
            rig.paste();
            assert_eq!(rig.pending(), None);
            assert_eq!(
                barrier(rig.pty()),
                delivered(text, !initial),
                "wrap only at acceptance, using the current negotiated mode"
            );
            assert!(barrier(rig.pty()).is_empty());
        }
    }
}

#[test]
fn bl1392_negotiated_modes_cancel_pending_pastes_on_other_input_identically() {
    for bracketed in [false, true] {
        for input in ["text", "escape", "shortcut"] {
            let text = "first\nsecond";
            let mut rig = Rig::negotiated(TermConfig::default(), text, bracketed);
            rig.paste();
            assert_eq!(rig.pending(), Some(text));
            assert!(barrier(rig.pty()).is_empty());
            let expected = match input {
                "text" => {
                    assert!(rig.tabs.type_text_to_focused_pane("typed"));
                    b"typed".as_slice()
                }
                "escape" => {
                    rig.tabs.key_to_focused_pane(1, false, false, &rig.config);
                    b"\x1b".as_slice()
                }
                _ => {
                    handle(
                        KEY_A,
                        true,
                        true,
                        &mut rig.config,
                        &mut rig.font,
                        &mut rig.tabs,
                        &mut rig.clipboard,
                        (1280, 800),
                    );
                    b"".as_slice()
                }
            };
            assert_eq!(rig.pending(), None);
            assert_eq!(
                barrier(rig.pty()),
                expected,
                "cancelled offer and brackets must not reach the child"
            );
            rig.paste();
            assert_eq!(
                rig.pending(),
                Some(text),
                "paste after cancellation must ask again"
            );
            assert!(barrier(rig.pty()).is_empty());
        }
    }
}

#[test]
fn bl1392_split_pane_negotiates_and_guards_its_own_paste_independently() {
    for bracketed in [false, true] {
        let config = TermConfig::default();
        let text = "first\r\nsecond";
        let mut rig = Rig::negotiated(config, text, !bracketed);
        rig.tabs.split_vertical(&rig.config);
        // BL3041: the split moved the focus to the new pane
        assert_eq!(rig.tabs.active_pane_index(), 1);
        let pty = recipient();
        let pane = rig.tabs.active_pane_mut().unwrap();
        pane.pty = Some(pty);
        rig.negotiate(true);
        if !bracketed {
            rig.negotiate(false);
        }
        assert_eq!(rig.current_mode(), bracketed);
        assert_eq!(
            rig.tabs.active().unwrap().state.bracketed_paste_mode,
            !bracketed,
            "negotiation must change only the child that emitted it"
        );
        rig.paste();
        assert_eq!(rig.pending(), Some(text));
        assert!(barrier(rig.pty()).is_empty());
        assert!(rig
            .tabs
            .active()
            .unwrap()
            .state
            .paste_confirm_pending
            .is_none());
        assert!(barrier(rig.tabs.active().unwrap().pty.as_ref().unwrap()).is_empty());
        rig.paste();
        assert_eq!(rig.pending(), None);
        assert_eq!(barrier(rig.pty()), delivered(text, bracketed));
        assert!(barrier(rig.tabs.active().unwrap().pty.as_ref().unwrap()).is_empty());
        assert!(barrier(rig.pty()).is_empty());
    }
}
