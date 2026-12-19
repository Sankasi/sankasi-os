//! BL2223: the Terminal's tab strip, New tab and Split controls by keyboard and screen reader: each has an accessible name, Tab reaches them
//! from the strip, Space operates them, and the active tab and the focused split pane are exposed as selected.
use super::*;

fn selected(tree: &sankasi_a11y::Tree) -> Vec<String> {
    tree.nodes.iter().filter(|n| n.selected).map(|n| n.key.clone()).collect()
}

#[test]
fn bl2223_controls_have_names_are_reached_by_tab_and_operated_by_space_and_the_selection_follows() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let rail = rail::Rail::new(rail::RailMode::Hidden);
    let size = (900, 600);
    let mut focus = TerminalFocus::default();
    focus.sync(&tabs, &rail, &config, size);
    let m = Modifiers::default();
    // names: every control says what it does
    let tree = focus.tree(&tabs, size);
    let name = |key: &str| tree.nodes.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("no {key}")).name.clone();
    assert!(name("tab-0").starts_with("Switch to "), "{}", name("tab-0"));
    assert!(name("close-0").starts_with("Close "));
    assert_eq!(name("new-tab"), "New tab");
    assert_eq!(name("split"), "Split the terminal side by side", "Split vertical");
    assert_eq!(name("split-stacked"), "Split the terminal into stacked panes", "Split horizontal");
    for key in ["new-tab", "split", "split-stacked"] {
        assert!(!name(key).is_empty());
    }
    // Tab from the strip reaches every control, in reading order, and wraps
    // BL10039: Ctrl+F6 is the way in; a plain F6 belongs to the shell
    assert!(matches!(focus.key(64, &Modifiers { ctrl: true, ..m }), Outcome::Redraw), "Ctrl+F6 puts the focus on the strip");
    let mut walked = vec![focus.fm.focused_key().unwrap().to_string()];
    for _ in 0..5 {
        focus.key(KEY_TAB, &m);
        walked.push(focus.fm.focused_key().unwrap().to_string());
    }
    assert_eq!(walked, ["tab-0", "close-0", "split-stacked", "split", "new-tab", "pane-0"], "reachable by Tab from the tab strip");
    // Space operates New tab and Split
    focus.fm.focus_key("new-tab");
    let Outcome::Activate(a) = focus.key(KEY_SPACE, &m) else { panic!("Space on New tab") };
    assert_eq!(a, Action::NewTab);
    focus.activate(a, &mut tabs, &rail, &config);
    assert_eq!(tabs.len(), 2, "Space on New tab creates a tab");
    focus.sync(&tabs, &rail, &config, size);
    focus.fm.focus_key("split");
    let Outcome::Activate(a) = focus.key(KEY_SPACE, &m) else { panic!("Space on Split") };
    assert_eq!(a, Action::Split);
    focus.activate(a, &mut tabs, &rail, &config);
    assert_eq!(tabs.active_pane_count(), 2, "Space on Split makes a second pane");
    focus.sync(&tabs, &rail, &config, size);
    focus.fm.focus_key("split-stacked");
    let Outcome::Activate(a) = focus.key(KEY_SPACE, &m) else { panic!("Space on the stacked split") };
    assert_eq!(a, Action::SplitStacked);
    // selected: the active tab, and the pane that has the focus, follow
    let sel = selected(&focus.tree(&tabs, size));
    assert!(sel.contains(&"tab-1".to_string()) && !sel.contains(&"tab-0".to_string()), "the active tab is selected: {sel:?}");
    let pane = tabs.active_pane_index();
    assert!(sel.contains(&format!("pane-{pane}")), "the focused pane is selected: {sel:?}");
    let other = if pane == 0 { 1 } else { 0 };
    tabs.focus_pane(other);
    focus.sync(&tabs, &rail, &config, size);
    let sel = selected(&focus.tree(&tabs, size));
    assert!(sel.contains(&format!("pane-{other}")) && !sel.contains(&format!("pane-{pane}")), "selection follows focus between panes: {sel:?}");
    tabs.set_active(0);
    focus.sync(&tabs, &rail, &config, size);
    let sel = selected(&focus.tree(&tabs, size));
    assert!(sel.contains(&"tab-0".to_string()) && !sel.contains(&"tab-1".to_string()), "and between tabs: {sel:?}");
    // the page-tab tree a screen reader reads gets the same state
    let plain = crate::a11y::tree(&tabs, size);
    assert!(plain.nodes.iter().find(|n| n.key == "tab-0").unwrap().selected && !plain.nodes.iter().find(|n| n.key == "tab-1").unwrap().selected);
}
