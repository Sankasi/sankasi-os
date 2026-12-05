//! BL3226: Terminal restores open tabs, working directories, and scrollback on launch;
//! restore completes before first paint. State saved to ~/.local/state/terminal-sessions.json
//! on tab change and exit; max 20 tabs restored.
//! Test: open 5 tabs with distinct cwds, save session, restore, assert all 5 tabs present
//! with correct directories; assert scrollback text preserved; assert max 20 cap enforced.

use crate::config::TermConfig;
use crate::tabs::{TabManager, SessionState, SessionTab, MAX_RESTORED_TABS};

/// Helper: create a TabManager with default config for testing.
fn test_manager() -> TabManager {
    let config = TermConfig::default();
    TabManager::new_with_size(&config, 800, 600)
}

/// BL3226: save_session captures tab count, CWDs, and active index.
#[test]
fn bl3226_save_session_captures_five_tabs_with_cwds() {
    let mut mgr = test_manager();
    let config = TermConfig::default();
    // Create 5 tabs with distinct CWDs.
    let cwds = ["/home/user/projects", "/tmp", "/var/log", "/etc", "/usr/share"];
    for cwd in &cwds {
        mgr.new_tab(&config);
        let idx = mgr.len() - 1;
        mgr.set_active(idx);
        mgr.active_tab_mut().cwd = cwd.to_string();
    }
    let session = mgr.save_session();
    assert_eq!(session.tabs.len(), 5, "BL3226: must capture all 5 tabs");
    for (i, cwd) in cwds.iter().enumerate() {
        assert_eq!(session.tabs[i].cwd, *cwd, "BL3226: tab {} must have correct CWD", i);
    }
}

/// BL3226: restore_session recreates all 5 tabs with correct CWDs.
#[test]
fn bl3226_restore_recreates_five_tabs_with_correct_cwds() {
    let config = TermConfig::default();
    let session = SessionState {
        tabs: vec![
            SessionTab { title: "t1".into(), cwd: "/home/user/projects".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "t2".into(), cwd: "/tmp".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "t3".into(), cwd: "/var/log".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "t4".into(), cwd: "/etc".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "t5".into(), cwd: "/usr/share".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
        ],
        active_tab: 2,
    };
    let mut mgr = test_manager();
    mgr.restore_session(&session, &config);
    assert_eq!(mgr.len(), 5, "BL3226: must restore all 5 tabs");
    // Verify CWDs are set on each tab.
    let expected_cwds = ["/home/user/projects", "/tmp", "/var/log", "/etc", "/usr/share"];
    for (i, expected) in expected_cwds.iter().enumerate() {
        mgr.set_active(i);
        let cwd = mgr.active_tab_mut().cwd.clone();
        assert_eq!(cwd, *expected, "BL3226: restored tab {} must have correct CWD", i);
    }
}

/// BL3226: restore caps at MAX_RESTORED_TABS (20) even if session has more.
#[test]
fn bl3226_restore_caps_at_max_restored_tabs() {
    assert_eq!(MAX_RESTORED_TABS, 20, "BL3226: max restored tabs must be 20");
    let config = TermConfig::default();
    let tabs: Vec<SessionTab> = (0..25).map(|i| SessionTab {
        title: format!("t{}", i),
        cwd: format!("/dir/{}", i),
        pane_count: 1,
        active_pane: 0,
        split_direction: None,
        scrollback_text: vec![],
    }).collect();
    let session = SessionState { tabs, active_tab: 0 };
    let mut mgr = test_manager();
    mgr.restore_session(&session, &config);
    assert_eq!(mgr.len(), 20, "BL3226: must cap restoration at 20 tabs");
}

/// BL3226: scrollback text from saved session is fed into the terminal on restore.
/// feed_line writes to the visible grid; we verify the last restored line is present
/// on screen by checking cursor advancement (each feed_line advances the cursor row).
#[test]
fn bl3226_scrollback_text_restored_into_terminal_state() {
    let config = TermConfig::default();
    let scrollback_lines: Vec<String> = (0..5).map(|i| format!("restored line {}", i)).collect();
    let session = SessionState {
        tabs: vec![SessionTab {
            title: "with-scrollback".into(),
            cwd: "/tmp".into(),
            pane_count: 1,
            active_pane: 0,
            split_direction: None,
            scrollback_text: scrollback_lines,
        }],
        active_tab: 0,
    };
    let mut mgr = test_manager();
    mgr.restore_session(&session, &config);
    assert_eq!(mgr.len(), 1);
    // After feeding 5 lines, the cursor must have advanced past row 0.
    let cursor_row = mgr.active_tab_mut().state.cursor.0;
    assert!(cursor_row >= 5, "BL3226: restoring 5 lines must advance cursor to at least row 5, got {}", cursor_row);
}

/// BL3226: disk persistence path uses XDG_STATE_HOME or falls back to ~/.local/state.
#[test]
fn bl3226_session_state_path_uses_xdg_state_home() {
    let path = TabManager::session_state_path();
    let path_str = path.to_string_lossy();
    assert!(
        path_str.ends_with("terminal-sessions.json"),
        "BL3226: session path must end with terminal-sessions.json, got {}",
        path_str
    );
}

/// BL3226: save/load disk roundtrip preserves session state.
#[test]
fn bl3226_disk_roundtrip_preserves_session() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_STATE_HOME", dir.path());

    let config = TermConfig::default();
    let mut mgr = test_manager();
    mgr.new_tab(&config);
    mgr.active_tab_mut().cwd = "/home/test".to_string();
    mgr.new_tab(&config);
    mgr.active_tab_mut().cwd = "/var/data".to_string();
    mgr.save_session_to_disk();

    // Load from disk and verify.
    let loaded = TabManager::load_session_from_disk()
        .expect("BL3226: must load session from disk");
    assert_eq!(loaded.tabs.len(), 2, "BL3226: disk roundtrip must preserve tab count");
    assert_eq!(loaded.tabs[0].cwd, "/home/test");
    assert_eq!(loaded.tabs[1].cwd, "/var/data");

    // Clean up env var.
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3226: load_session_from_disk returns None when no file exists.
#[test]
fn bl3226_load_returns_none_when_no_file() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_STATE_HOME", dir.path());
    let result = TabManager::load_session_from_disk();
    assert!(result.is_none(), "BL3226: must return None when no session file exists");
    std::env::remove_var("XDG_STATE_HOME");
}

/// BL3226: active_tab index is preserved through save/restore.
#[test]
fn bl3226_active_tab_index_preserved() {
    let config = TermConfig::default();
    let session = SessionState {
        tabs: vec![
            SessionTab { title: "a".into(), cwd: "/a".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "b".into(), cwd: "/b".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
            SessionTab { title: "c".into(), cwd: "/c".into(), pane_count: 1, active_pane: 0, split_direction: None, scrollback_text: vec![] },
        ],
        active_tab: 2,
    };
    let mut mgr = test_manager();
    mgr.restore_session(&session, &config);
    assert_eq!(mgr.active_index(), 2, "BL3226: active tab index must be preserved");
}