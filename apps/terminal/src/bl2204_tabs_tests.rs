//! BL2205 (tab titles and Rename), BL2207 (Reopen closed tab), BL2208 (shell exit handling) and BL2209 (login shell, command, environment):
//! tabs and shells as the app drives them. The shells are real processes on a PTY, small scripts that exit, die or print their environment.
use super::*;
use crate::pty::ExitStatus;
use std::os::unix::fs::PermissionsExt;

fn script(dir: &std::path::Path, name: &str, body: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().into_owned()
}

fn grid_text(t: &Tab) -> String {
    t.state.grid.iter().map(|r| r.iter().map(|c| c.text()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

fn poll_until(mgr: &mut TabManager, secs: u64, mut done: impl FnMut(&mut TabManager) -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        mgr.poll_output();
        if done(mgr) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

#[test]
fn bl2205_the_tab_follows_the_program_title_and_a_rename_wins_over_later_titles() {
    let config = TermConfig::default();
    let mut tm = TabManager::new(&config);
    tm.new_tab(&config);
    let default = tm.active().unwrap().title().to_string();
    tm.active_tab_mut().state.feed_bytes(b"\x1b]0;vim notes.txt\x07");
    assert_eq!(tm.active().unwrap().title(), "vim notes.txt", "OSC 0");
    tm.active_tab_mut().state.feed_bytes(b"\x1b]2;htop\x1b\\");
    assert_eq!(tm.active().unwrap().title(), "htop", "OSC 2");
    tm.active_tab_mut().state.feed_bytes("\x1b]2;a\u{85}b\x07".as_bytes());
    assert_eq!(tm.active().unwrap().title(), "ab", "control characters are stripped");
    let long = format!("\x1b]0;{}\x07", "y".repeat(1000));
    tm.active_tab_mut().state.feed_bytes(long.as_bytes());
    assert_eq!(tm.active().unwrap().title().chars().count(), crate::term::ext::TITLE_MAX, "truncated");
    // a manual rename wins over the titles that follow
    tm.rename_tab(0, Some("build"));
    assert_eq!(tm.active().unwrap().title(), "build");
    tm.active_tab_mut().state.feed_bytes(b"\x1b]0;later program title\x07");
    assert_eq!(tm.active().unwrap().title(), "build", "a later program title does not replace the person's name");
    // clearing the name gives the program's title back, and a reset the default
    tm.rename_tab(0, None);
    assert_eq!(tm.active().unwrap().title(), "later program title");
    tm.active_tab_mut().state.feed_bytes(b"\x1bc");
    assert_eq!(tm.active().unwrap().title(), default, "reset restores the default title");
    // the rename box: typing, backspace, Enter commits, Escape cancels
    tm.begin_rename(0);
    for _ in 0..default.len() {
        tm.rename_backspace();
    }
    tm.rename_input("log");
    tm.rename_cancel();
    assert_eq!(tm.active().unwrap().title(), default, "Escape leaves the name");
    tm.begin_rename(0);
    tm.rename_backspace();
    tm.rename_input("x");
    tm.rename_commit();
    assert!(tm.active().unwrap().title().ends_with('x'));
}

#[test]
fn bl2207_closed_tabs_reopen_in_reverse_order_in_their_directories_and_the_eleventh_is_forgotten() {
    let config = TermConfig::default();
    let mut tm = TabManager::new(&config);
    for dir in ["/tmp", "/usr", "/var"] {
        tm.new_tab(&config);
        tm.active_tab_mut().cwd = dir.into();
    }
    tm.new_tab(&config); // a tab that stays open
    tm.switch_to(1);
    tm.active_tab_mut().state.feed_bytes(b"\x1b]0;usr work\x07");
    for i in [3usize, 2, 1] {
        // close /var, /usr, /tmp (the last one opened first)
        tm.switch_to(i - 1 + if i == 3 { 0 } else { 0 });
    }
    // close them in the order /tmp, /usr, /var
    tm.switch_to(0);
    assert!(tm.close_active());
    tm.switch_to(0);
    assert!(tm.close_active());
    tm.switch_to(0);
    assert!(tm.close_active());
    assert_eq!(tm.len(), 1);
    assert_eq!(tm.closed.iter().map(|c| c.cwd.as_str()).collect::<Vec<_>>(), ["/tmp", "/usr", "/var"]);
    // reopened newest first: /var, /usr, /tmp
    for (dir, title) in [("/var", None), ("/usr", Some("usr work")), ("/tmp", None)] {
        assert!(tm.reopen_closed(&config));
        let t = tm.active().unwrap();
        assert_eq!(t.cwd, dir);
        if let Some(title) = title {
            assert_eq!(t.title(), title, "the title comes back");
        }
        assert!(t.state.grid.iter().all(|r| r.iter().all(|c| c.ch == ' ')), "a new shell, not the old output");
    }
    assert!(!tm.reopen_closed(&config), "nothing left to reopen");
    // ten are remembered; the eleventh oldest is forgotten
    let mut tm = TabManager::new(&config);
    tm.new_tab(&config);
    for i in 0..11 {
        tm.new_tab(&config);
        tm.active_tab_mut().cwd = format!("/dir{i}");
        tm.close_active();
    }
    assert_eq!(tm.closed.len(), CLOSED_TABS_MAX);
    assert_eq!(tm.closed.first().unwrap().cwd, "/dir1", "/dir0, the eleventh oldest, is forgotten");
    // a renamed tab keeps its name after a program sets a title, also when reopened
    tm.new_tab(&config);
    tm.rename_tab(tm.len() - 1, Some("deploy"));
    tm.active_tab_mut().state.feed_bytes(b"\x1b]0;noise\x07");
    assert_eq!(tm.active().unwrap().title(), "deploy");
    tm.close_active();
    tm.reopen_closed(&config);
    assert_eq!(tm.active().unwrap().title(), "deploy");
}

#[test]
fn bl2208_a_clean_exit_closes_the_tab_and_a_failed_one_stays_with_its_status_and_a_restart_in_the_same_directory() {
    let dir = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let out = dir.path().join("pwd.log");
    let exit0 = script(dir.path(), "exit0.sh", "exit 0");
    let exit3 = script(dir.path(), "exit3.sh", &format!("echo \"$PWD\" >> {}\nexit 3", out.display()));
    let killed = script(dir.path(), "killed.sh", "kill -9 $$");
    for (cmd, expect_closed, expect_text, status) in [
        (exit0, true, "", ExitStatus::Code(0)),
        (exit3.clone(), false, "Shell exited with status 3", ExitStatus::Code(3)),
        (killed, false, "Shell was killed by signal 9", ExitStatus::Signal(9)),
    ] {
        let mut config = TermConfig::default();
        config.command = cmd;
        let mut tm = TabManager::new(&config);
        tm.spawn_shells = true;
        tm.new_tab(&config);
        tm.active_tab_mut().cwd = work.path().to_string_lossy().into_owned();
        assert!(poll_until(&mut tm, 10, |m| m.len() == 0 || m.active().is_some_and(|t| t.shell_ended)), "the shell ended");
        if expect_closed {
            assert_eq!(tm.len(), 0, "status 0: the tab closed");
            assert!(tm.all_shells_exited(), "and with no tab left the window closes");
        } else {
            let t = tm.active().expect("the tab stays");
            assert_eq!(t.exit, Some(status));
            let text = grid_text(t);
            assert!(text.contains(expect_text), "the status line is shown: {text}");
            assert!(text.contains("Press Enter to restart"), "with the way to restart: {text}");
            assert!(!tm.all_shells_exited(), "a held tab keeps the window");
        }
    }
    // the profile can hold even a clean exit open
    let mut config = TermConfig::default();
    config.command = script(dir.path(), "again0.sh", "exit 0");
    config.hold_open = true;
    let mut tm = TabManager::new(&config);
    tm.spawn_shells = true;
    tm.apply_config(&config, (800, 600));
    tm.new_tab(&config);
    assert!(poll_until(&mut tm, 10, |m| m.active().is_some_and(|t| t.shell_ended)));
    assert_eq!(tm.len(), 1, "hold open: the tab stays after status 0");
    // Restart starts a new shell in the same directory
    let mut config = TermConfig::default();
    config.command = exit3;
    let mut tm = TabManager::new(&config);
    tm.spawn_shells = true;
    tm.new_tab(&config);
    tm.active_tab_mut().cwd = work.path().to_string_lossy().into_owned();
    // (the shell was already started without the directory: restart the failed one from the set directory)
    assert!(poll_until(&mut tm, 10, |m| m.active().is_some_and(|t| t.shell_ended)));
    let _ = std::fs::remove_file(&out);
    assert!(tm.restart_active_shell(&config), "Restart shell");
    assert!(poll_until(&mut tm, 10, |m| m.active().is_some_and(|t| t.shell_ended)));
    let ran = std::fs::read_to_string(&out).unwrap();
    assert_eq!(std::path::Path::new(ran.trim()).canonicalize().unwrap(), work.path().canonicalize().unwrap(), "the new shell started in the same directory");
    // Enter on a failed tab restarts it too
    let _ = std::fs::remove_file(&out);
    tm.key_to_focused_pane(28, false, false, &config);
    assert!(poll_until(&mut tm, 10, |m| out.exists() && m.active().is_some_and(|t| t.shell_ended)));
}

#[test]
fn bl2209_the_profile_sets_login_shell_command_environment_and_term_values() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("env.log");
    // argv[0]: a login shell is started with a leading dash
    for (login, want) in [(false, "A:/bin/sh"), (true, "A:-sh")] {
        let mut pty = crate::pty::PtySession::spawn_opts("/bin/sh", &["-c", "echo A:$0"], None, 80, 24, &[], login).unwrap();
        let mut got = String::new();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < end && !got.contains(want) {
            let mut buf = [0u8; 256];
            if let Ok(n) = pty.read_output(&mut buf) {
                got.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(got.contains(want), "login={login}: {got:?}");
        let _ = pty.wait_exit();
    }
    // the profile: a custom command, an added variable, and TERM and COLORTERM by default
    let printer = script(dir.path(), "env.sh", &format!("echo \"TERM=$TERM COLORTERM=$COLORTERM FOO=$FOO ARG0=$0\" > {}", out.display()));
    let mut config = TermConfig::default();
    config.command = printer.clone();
    config.env = "FOO=bar baz;EMPTY=".into();
    assert_eq!(config.command_line().unwrap().0, printer);
    assert_eq!(config.env_pairs(), vec![("FOO".to_string(), "bar baz".to_string()), ("EMPTY".to_string(), String::new())]);
    let (mut pty, name) = start_shell(&config, None, 80, 24).unwrap();
    assert_eq!(name, "env.sh");
    let _ = pty.wait_exit();
    let seen = std::fs::read_to_string(&out).unwrap();
    assert!(seen.contains("TERM=xterm-256color") && seen.contains("COLORTERM=truecolor"), "{seen}");
    assert!(seen.contains("FOO=bar baz"), "an added variable: {seen}");
    // the profile can override them, and a login shell sees a dashed argv[0]
    config.env = "COLORTERM=24bit;TERM=xterm".into();
    config.login_shell = true;
    let (mut pty, _) = start_shell(&config, None, 80, 24).unwrap();
    let _ = pty.wait_exit();
    let seen = std::fs::read_to_string(&out).unwrap();
    assert!(seen.contains("TERM=xterm ") && seen.contains("COLORTERM=24bit"), "{seen}");
    // the options persist through the profile file
    let back = TermConfig::from_json(&config.to_json()).unwrap();
    assert_eq!((back.login_shell, back.command.as_str(), back.env.as_str()), (true, printer.as_str(), "COLORTERM=24bit;TERM=xterm"));
}

#[test]
fn bl2210_and_bl2213_the_scroll_and_clipboard_options_persist_and_reach_new_tabs() {
    let mut config = TermConfig::default();
    // BL10067: scroll_on_output now defaults to off, so the lines being read are preserved until the
    // "New output ↓" button is activated; BL2210's row text pinned only the keystroke default.
    assert!(config.scroll_on_keystroke, "the defaults");
    assert!(!config.scroll_on_output, "BL10067: the shipped profile holds the view while it is read");
    assert_eq!(config.osc52, "ask");
    config.scroll_on_output = false;
    config.scroll_on_keystroke = false;
    config.osc52 = "deny".into();
    config.hold_open = true;
    let back = TermConfig::from_json(&config.to_json()).unwrap();
    assert_eq!((back.scroll_on_output, back.scroll_on_keystroke, back.osc52.as_str(), back.hold_open), (false, false, "deny", true));
    // a new tab takes them from the profile
    let mut tm = TabManager::new(&back);
    tm.new_tab(&back);
    let st = &tm.active().unwrap().state;
    assert_eq!((st.scroll_on_output, st.scroll_on_keystroke), (false, false));
    assert_eq!(st.osc52.policy, crate::term::ext::Osc52Policy::Deny);
    // the profile's cursor reaches the grid, and a changed profile is applied to the open tabs
    let mut changed = back.clone();
    changed.cursor_blink = false;
    changed.scroll_on_output = true;
    tm.apply_config(&changed, (800, 600));
    let st = &tm.active().unwrap().state;
    assert!(!st.effective_cursor_blink() && st.scroll_on_output);
}
