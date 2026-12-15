//! BL9777: one app with several mapped windows (PC5: Claude Desktop's "Claude" and "Approve Claude", both
//! WM_CLASS com.anthropic.Claude) is one Alt+Tab entry; Alt+` still walks its windows; the overview keeps every window.
use super::*;
use crate::state::{OutputConfig, WindowId};

fn state_with(windows: &[(u64, &str, &str)]) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL9777".into(), physical_size: (1280, 800), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.windows.clear();
    for (id, title, app) in windows {
        crate::windows::add_window(&mut s, WindowId(*id), title.to_string(), Rect { x: 40, y: 60, width: 600, height: 400 }, app.to_string());
    }
    s
}

#[test]
fn bl9777_claude_desktop_two_windows_are_one_alt_tab_entry() {
    // focus order after adding: the last added is most recent
    let mut s = state_with(&[(1, "Slack", "slack"), (2, "Claude", "com.anthropic.Claude"), (3, "Approve Claude", "com.anthropic.Claude"), (4, "Teams", "teams")]);
    let apps = crate::windows::switcher_app_order(&s);
    let claude: Vec<_> = apps.iter().filter(|w| s.windows[w].app_id == "com.anthropic.Claude").collect();
    assert_eq!(claude.len(), 1, "one Claude entry: {apps:?}");
    assert_eq!(apps.len(), 3, "Slack, Claude, Teams: {apps:?}");
    // the entry is Claude's most recently used window
    let mru_claude = crate::windows::switcher_order(&s).into_iter().find(|w| s.windows[w].app_id == "com.anthropic.Claude").unwrap();
    assert_eq!(*claude[0], mru_claude);
    // the overview / snap assist list keeps both Claude windows
    assert_eq!(crate::windows::switcher_order(&s).len(), 4);

    // Alt+Tab opens on the grouped list
    crate::windows::switcher_step(&mut s, false, false);
    let sw = s.switcher.as_ref().unwrap();
    assert_eq!(sw.order.iter().filter(|w| s.windows[w].app_id == "com.anthropic.Claude").count(), 1);
    assert_eq!(sw.order.len(), 3);
    crate::windows::switcher_cancel(&mut s);
}

#[test]
fn bl9777_alt_backtick_still_walks_one_apps_windows_and_app_ids_match_case_insensitively() {
    let mut s = state_with(&[(1, "Claude", "com.anthropic.Claude"), (2, "Approve Claude", "com.anthropic.claude"), (3, "Files", "sankasi-files")]);
    assert_eq!(crate::windows::switcher_app_order(&s).len(), 2, "WM_CLASS instance/class case differences are the same app");
    // focus a Claude window, then Alt+` lists both of Claude's windows
    crate::windows::activate(&mut s, WindowId(1));
    crate::windows::switcher_step(&mut s, false, true);
    let sw = s.switcher.as_ref().unwrap();
    assert!(sw.order.contains(&WindowId(1)));
    crate::windows::switcher_cancel(&mut s);
}

#[test]
fn bl9777_windows_without_an_app_id_are_not_merged() {
    let s = state_with(&[(1, "a", ""), (2, "b", ""), (3, "c", "x")]);
    assert_eq!(crate::windows::switcher_app_order(&s).len(), 3);
}
