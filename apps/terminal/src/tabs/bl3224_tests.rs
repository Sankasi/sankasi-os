//! BL3224: Terminal tab drag-out detaches tab to new window when dragged below tab bar threshold.

use super::{TabManager, TAB_DETACH_THRESHOLD};
use crate::TermConfig;

fn config() -> TermConfig {
    TermConfig::default()
}

#[test]
fn bl3224_detach_tab_removes_correct_tab_and_returns_cwd() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    assert_eq!(tm.len(), 3, "BL3224: must start with 3 tabs");

    // Set distinct cwd on the middle tab (index 1).
    tm.set_active(1);
    tm.active_tab_mut().cwd = "/home/user/projects".to_string();

    let result = tm.detach_tab(1);
    assert!(result.is_some(), "BL3224: detach must succeed with 3 tabs");
    let (cwd, _title) = result.unwrap();
    assert_eq!(cwd, "/home/user/projects", "BL3224: detached tab must preserve cwd");
    assert_eq!(tm.len(), 2, "BL3224: source must have 2 tabs after detach");
}

#[test]
fn bl3224_detach_single_tab_returns_none() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    assert_eq!(tm.len(), 1, "BL3224: must start with 1 tab");

    let result = tm.detach_tab(0);
    assert!(result.is_none(), "BL3224: detach must fail with only 1 tab");
    assert_eq!(tm.len(), 1, "BL3224: tab count unchanged after failed detach");
}

#[test]
fn bl3224_detach_out_of_bounds_returns_none() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());

    let result = tm.detach_tab(5);
    assert!(result.is_none(), "BL3224: out-of-bounds index must return None");
    assert_eq!(tm.len(), 2, "BL3224: tab count unchanged after OOB detach");
}

#[test]
fn bl3224_detach_threshold_is_32_px() {
    assert_eq!(TAB_DETACH_THRESHOLD, 32.0, "BL3224: detach threshold must be 32 px below tab bar");
}

#[test]
fn bl3224_detach_middle_tab_adjusts_active_index() {
    let mut tm = TabManager::new(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    tm.new_tab(&config());
    // Active is index 2 (last tab). Detach index 1 (middle).
    tm.set_active(2);
    assert_eq!(tm.active_index(), 2);

    tm.detach_tab(1);
    // Active should shift from 2 to 1 since a tab before it was removed.
    assert_eq!(tm.active_index(), 1, "BL3224: active index must adjust after detach");
    assert_eq!(tm.len(), 2);
}