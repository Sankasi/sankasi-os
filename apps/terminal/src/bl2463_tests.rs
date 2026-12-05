//! BL2463: Terminal command producing EPERM must render the shell's native permission error
//! without interception. Test: run `cat /etc/shadow` in Terminal, assert raw stderr appears
//! on screen (the shell's own "Permission denied" message, not a Sankasi wrapper).
use super::*;
use crate::pty::PtySession;
use std::time::{Duration, Instant};

fn screen(tabs: &TabManager) -> String {
    tabs.active()
        .unwrap()
        .state
        .grid
        .iter()
        .map(|r| r.iter().map(|c| c.ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// BL2463 part 1: `cat /etc/shadow` produces the shell's native "Permission denied" on stderr;
/// the Terminal does not intercept, wrap or replace it with a Sankasi-owned message.
#[test]
fn bl2463_cat_etc_shadow_renders_raw_permission_denied_stderr() {
    // Skip if /etc/shadow is readable by this user (e.g. running as root in CI).
    if std::fs::read_to_string("/etc/shadow").is_ok() {
        eprintln!("BL2463: skipping — /etc/shadow is readable by current user");
        return;
    }

    let config = TermConfig::default();
    let pty = PtySession::spawn(
        "/bin/sh",
        &["-c", "stty raw -echo; printf READY\\n; cat /etc/shadow 2>&1; printf DONE\\n; exec cat"],
        None,
        80,
        24,
        &[],
    )
    .expect("a real PTY for BL2463");

    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let tab = tabs.active_tab_mut();
    tab.pty_fd = Some(pty.fd());
    tab.pty = Some(pty);

    // Wait for the shell to finish executing the command sequence.
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        tabs.active_tab_mut().poll_output();
        let s = screen(&tabs);
        if s.contains("DONE") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "BL2463: shell did not complete within timeout; screen: {:?}",
            screen(&tabs)
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let output = screen(&tabs);

    // The shell's native permission error must appear — not intercepted or replaced.
    assert!(
        output.contains("Permission denied") || output.contains("permission denied"),
        "BL2463: raw stderr must contain 'Permission denied', got: {:?}",
        output
    );

    // Must NOT contain any Sankasi-owned wrapper text.
    assert!(
        !output.contains("try running as administrator"),
        "BL2463: Terminal must not show Sankasi toast text for shell commands, got: {:?}",
        output
    );
    assert!(
        !output.contains("polkit"),
        "BL2463: Terminal must not mention polkit for shell commands, got: {:?}",
        output
    );
}