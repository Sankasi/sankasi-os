//! BL3499: the search bar for assistive technology: the entry is an editable search field named "Search terminal buffer" that has the
//! keyboard, the match count is a live region that says "N of M matches" and changes as the matches do, Previous match and Next match
//! are buttons, and Escape closes the bar and puts the keyboard back in the terminal buffer. The bar opens and closes over 140 ms.
use crate::a11y::{activate_search, tree};
use crate::config::TermConfig;
use crate::tabs::TabManager;
use sankasi_a11y::{Node, Tree};
use sankasi_toolkit::focus::Role;

const WIN: (u32, u32) = (900, 500);

fn tabs_with_text() -> TabManager {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.active_tab_mut().state.feed_bytes(b"alpha beta alpha\r\ngamma alpha\r\n");
    tabs
}

fn node<'a>(t: &'a Tree, key: &str) -> Option<&'a Node> {
    t.nodes.iter().find(|n| n.key == key)
}

fn type_query(tabs: &mut TabManager, q: &str) {
    for c in q.chars() {
        tabs.active_tab_mut().state.search_push(c);
    }
}

#[test]
fn bl3499_a_closed_bar_has_no_search_nodes_and_the_buffer_has_the_keyboard() {
    let tabs = tabs_with_text();
    let t = tree(&tabs, WIN);
    assert!(t.nodes.iter().all(|n| !n.key.starts_with("search")), "no search nodes while the bar is closed");
    assert!(node(&t, "screen").unwrap().focused);
}

#[test]
fn bl3499_the_open_bar_exposes_the_named_entry_with_the_keyboard_the_count_and_both_buttons() {
    let mut tabs = tabs_with_text();
    tabs.active_tab_mut().state.start_search();
    let t = tree(&tabs, WIN);
    let entry = node(&t, "search-entry").expect("the search entry");
    assert_eq!(entry.role, Role::TextField);
    assert_eq!(sankasi_a11y::role_name(entry.role), "entry");
    assert_eq!(entry.name, "Search terminal buffer");
    assert!(entry.focused, "the entry has the keyboard");
    assert!(!node(&t, "screen").unwrap().focused, "the buffer does not");
    assert!(!node(&t, "prompt_input").unwrap().focused);
    assert_eq!(entry.parent.as_deref(), Some("search"));
    let count = node(&t, "search-count").unwrap();
    assert_eq!(count.role, Role::Status, "the count is a polite live region");
    let (prev, next) = (node(&t, "search-prev").unwrap(), node(&t, "search-next").unwrap());
    assert_eq!((prev.role, prev.name.as_str()), (Role::Button, "Previous match"));
    assert_eq!((next.role, next.name.as_str()), (Role::Button, "Next match"));
    // every node sits inside the window at the bar's place, below the tab strip
    for n in [entry, count, prev, next] {
        assert!(n.bounds.y >= crate::tabs::tab_bar_h() as f32 && n.bounds.w > 0.0 && n.bounds.x + n.bounds.w <= WIN.0 as f32, "{} is on screen", n.key);
    }
}

#[test]
fn bl3499_typing_a_query_updates_the_entry_text_and_the_count_says_n_of_m_matches() {
    let mut tabs = tabs_with_text();
    tabs.active_tab_mut().state.start_search();
    let before = tree(&tabs, WIN);
    assert_eq!(node(&before, "search-count").unwrap().name, "Search matches", "nothing to count before a query");
    type_query(&mut tabs, "alpha");
    let t = tree(&tabs, WIN);
    let entry = node(&t, "search-entry").unwrap();
    assert_eq!(entry.text.as_ref().unwrap().text, "alpha");
    assert_eq!(entry.text.as_ref().unwrap().caret, 5);
    let count = node(&t, "search-count").unwrap();
    assert_eq!(count.name, "0 of 3 matches");
    assert_eq!(count.text.as_ref().unwrap().text, "0 of 3 matches", "the text carries it too, so the change is a text event");
    assert_ne!(node(&before, "search-count").unwrap().name, count.name, "the name changed: an announcement");
    type_query(&mut tabs, "x");
    assert_eq!(node(&tree(&tabs, WIN), "search-count").unwrap().name, "No matches");
}

#[test]
fn bl3499_next_and_previous_move_the_match_and_each_press_changes_the_announcement() {
    let mut tabs = tabs_with_text();
    tabs.active_tab_mut().state.start_search();
    type_query(&mut tabs, "alpha");
    let mut names = vec![node(&tree(&tabs, WIN), "search-count").unwrap().name.clone()];
    for key in ["search-next", "search-next", "search-next", "search-prev"] {
        assert!(activate_search(&mut tabs, key), "{key}");
        names.push(node(&tree(&tabs, WIN), "search-count").unwrap().name.clone());
    }
    assert_eq!(names, ["0 of 3 matches", "1 of 3 matches", "2 of 3 matches", "3 of 3 matches", "2 of 3 matches"]);
    assert!(names.windows(2).all(|w| w[0] != w[1]), "every press changes what is announced");
    assert!(!activate_search(&mut tabs, "search-close"), "other keys are not the search bar's");
}

#[test]
fn bl3499_escape_closes_the_bar_and_the_keyboard_returns_to_the_buffer() {
    let mut tabs = tabs_with_text();
    tabs.active_tab_mut().state.start_search();
    type_query(&mut tabs, "beta");
    assert!(node(&tree(&tabs, WIN), "search-entry").unwrap().focused);
    tabs.active_tab_mut().state.cancel_search(); // what Escape does
    let t = tree(&tabs, WIN);
    assert!(t.nodes.iter().all(|n| !n.key.starts_with("search")), "the search nodes are gone");
    assert!(node(&t, "screen").unwrap().focused, "the buffer has the keyboard again");
    assert!(node(&t, "prompt_input").unwrap().focused);
    assert!(!activate_search(&mut tabs, "search-next"), "a closed bar takes no requests");
}

#[test]
fn bl3499_the_focus_tree_of_the_window_carries_the_same_nodes_and_focus() {
    let config = TermConfig::default();
    let mut tabs = tabs_with_text();
    let rail = crate::rail::Rail::new(crate::rail::RailMode::Hidden);
    let mut nav = crate::focusnav::TerminalFocus::default();
    nav.sync(&tabs, &rail, &config, WIN);
    let closed = nav.tree(&tabs, WIN);
    assert!(node(&closed, "screen").unwrap().focused && node(&closed, "search-entry").is_none());
    tabs.active_tab_mut().state.start_search();
    nav.sync(&tabs, &rail, &config, WIN);
    let open = nav.tree(&tabs, WIN);
    assert!(node(&open, "search-entry").unwrap().focused && !node(&open, "screen").unwrap().focused);
    for key in ["search", "search-entry", "search-count", "search-prev", "search-next"] {
        assert!(node(&open, key).is_some(), "{key} is in the window's tree");
    }
    tabs.active_tab_mut().state.cancel_search();
    nav.sync(&tabs, &rail, &config, WIN);
    let after = nav.tree(&tabs, WIN);
    assert!(node(&after, "screen").unwrap().focused && node(&after, "search-entry").is_none());
}

#[test]
fn bl3499_the_bar_opens_and_closes_at_the_fast_duration() {
    assert_eq!(crate::search_bar::BAR_MS, 140, "look-and-feel §9 fast");
}
