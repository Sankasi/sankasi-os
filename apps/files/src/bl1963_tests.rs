//! BL1963: each pane of a split view has its own tabs, history and location; Ctrl+T opens a tab in the focused pane, F3
//! toggles the second pane, and closing the split keeps the right pane's tabs.
use crate::batch2_harness::*;
use std::fs;
use std::path::PathBuf;

const CTRL_T: u32 = 20;
const F3: u32 = 61;
const F6: u32 = 64;

fn tree() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("root");
    for d in ["a", "b", "c", "a/deep"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    (t, root)
}

#[test]
fn panes_have_independent_tabs_and_histories_and_ctrl_t_follows_the_focus() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.key(F3, false, false, false);
    assert!(w.model.is_split());
    assert_eq!((w.model.split_tab_count(), w.model.tab_count()), (1, 1));
    // focus the right pane and open two tabs there
    w.key(F6, false, false, false);
    assert_eq!(w.model.focused_pane(), 1);
    w.key(CTRL_T, false, true, false);
    w.key(CTRL_T, false, true, false);
    assert_eq!(w.model.split_tab_count(), 3, "two new tabs in the right pane");
    assert_eq!(w.model.tab_count(), 1, "the left pane's tabs are untouched");
    // the right pane navigates inside its active tab; its history is its own
    w.model.navigate_split(root.join("a").to_str().unwrap());
    w.model.navigate_split(root.join("a/deep").to_str().unwrap());
    assert_eq!(w.model.split_back_stack(), [root.clone(), root.join("a")]);
    // the other right tabs still show where they were
    w.model.select_split_tab(0);
    assert_eq!(w.model.split_path().unwrap(), root.as_path());
    assert!(w.model.split_back_stack().is_empty(), "tab 1 has no history of tab 3");
    w.model.select_split_tab(2);
    assert_eq!(w.model.split_path().unwrap(), root.join("a/deep"));
    // the left pane navigates on its own
    w.key(F6, false, false, false);
    assert_eq!(w.model.focused_pane(), 0);
    w.model.navigate_to(root.join("c").to_str().unwrap());
    assert_eq!(w.model.current_path_str(), root.join("c").to_str().unwrap());
    assert_eq!(w.model.split_path().unwrap(), root.join("a/deep"), "the right pane did not move");
    assert_eq!(w.model.split_back_stack(), [root.clone(), root.join("a")], "and kept its history");
    // Ctrl+T with the left pane focused opens a tab in the left pane only
    w.key(CTRL_T, false, true, false);
    assert_eq!(w.model.tab_count(), 2);
    assert_eq!(w.model.split_tab_count(), 3);
    // right pane Back and Forward
    w.model.toggle_split_focus();
    w.model.split_back();
    assert_eq!(w.model.split_path().unwrap(), root.join("a"));
    w.model.split_forward();
    assert_eq!(w.model.split_path().unwrap(), root.join("a/deep"));
}

#[test]
fn closing_the_split_keeps_the_right_panes_tabs_as_window_tabs() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.key(F3, false, false, false);
    w.key(F6, false, false, false);
    w.key(CTRL_T, false, true, false);
    w.model.navigate_split(root.join("b").to_str().unwrap());
    assert_eq!(w.model.split_tab_titles(), ["root", "b"]);
    w.key(F6, false, false, false);
    w.key(CTRL_T, false, true, false); // a second tab on the left
    assert_eq!(w.model.tab_count(), 2);
    w.key(F3, false, false, false); // close the split
    assert!(!w.model.is_split());
    assert_eq!(w.model.split_tab_count(), 0);
    assert_eq!(w.model.tab_count(), 4, "the left pane's two tabs and the right pane's two");
    assert_eq!(w.model.tab_titles()[2..], ["root", "b"], "the right pane's tabs are window tabs now");
    assert_eq!(w.model.current_path_str(), root.join("b").to_str().unwrap(), "the tab that was showing on the right is the active one");
    // and it kept its history: Back goes to root
    w.model.go_back();
    assert_eq!(w.model.current_path_str(), root.to_str().unwrap());
}

#[test]
fn the_right_panes_strip_registers_its_own_controls() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.key(F3, false, false, false);
    w.key(F6, false, false, false);
    w.key(CTRL_T, false, true, false);
    w.draw();
    use crate::controls::Act;
    assert!(w.registered(&Act::SplitTab(0)) && w.registered(&Act::SplitTab(1)) && w.registered(&Act::SplitTabNew));
    assert!(w.click(&Act::SplitTabNew));
    assert_eq!(w.model.split_tab_count(), 3);
    assert!(w.click(&Act::SplitTab(0)));
    assert_eq!(w.model.split_active_tab(), 0);
    assert!(w.click(&Act::SplitTabClose(2)));
    assert_eq!(w.model.split_tab_count(), 2);
    assert_eq!(w.model.tab_count(), 1, "the window's own strip was not involved");
}
