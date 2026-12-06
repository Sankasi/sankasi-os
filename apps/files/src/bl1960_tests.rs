//! BL1960 (one search field on Files Home, one scope control) and BL1961 (one Automation entry: the sidebar's).
use crate::batch2_harness::*;
use crate::controls::{self, Act};
use crate::home::{self, PATH};
use std::fs;

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    fs::create_dir_all(d.path().join("data")).unwrap();
    (d, home)
}

fn overview(home: &std::path::Path) -> Win {
    let mut w = Win::new(home);
    w.model.show_home();
    w.draw();
    assert_eq!(w.model.current_path_str(), PATH);
    w
}

fn tree_of(w: &Win) -> sankasi_a11y::Tree {
    let content = crate::view::ContentView::new();
    let mut focus = crate::focusnav::FilesFocus::new();
    focus.sync();
    crate::a11y_tree::tree(&w.model, &content, &focus, (crate::batch2_harness::W, crate::batch2_harness::H), &crate::sidebar::Sidebar::new())
}

#[test]
fn home_has_exactly_one_search_input_in_the_widget_tree_and_one_scope_control_with_two_choices() {
    let (_d, home) = sandbox();
    let w = overview(&home);
    let tree = tree_of(&w);
    let searches = tree.nodes.iter().filter(|n| n.key == "Search" || (n.role == sankasi_toolkit::focus::Role::TextField && n.name.to_lowercase().contains("search"))).count();
    assert_eq!(searches, 1, "one search input: {:?}", tree.nodes.iter().map(|n| (&n.key, &n.name)).collect::<Vec<_>>());
    assert_eq!(controls::all().iter().filter(|h| h.act == Act::Search).count(), 1, "one clickable search field");
    // one scope control, offering the current folder and everywhere
    // BL2391: scope labels clarified for discoverability.
 assert_eq!(home::SCOPE_LABELS, ["All files", "This folder"]);
    let scopes: Vec<Act> = controls::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::HomeScope(_))).collect();
    assert_eq!(scopes, [Act::HomeScope(false), Act::HomeScope(true)]);
}

#[test]
fn typing_from_the_slash_key_or_a_click_edits_that_one_field_and_the_scope_applies() {
    let (_d, home) = sandbox();
    let mut w = overview(&home);
    // a click on the field focuses it
    assert!(w.click(&Act::Search));
    assert!(w.toolbar.search_active);
    w.toolbar.search_active = false;
    // so does "/" from anywhere on the page
    assert!(crate::slash_focuses_search(&mut w.model, &mut w.toolbar, "/"));
    assert!(w.toolbar.search_active);
    // the scope control restricts the query that field takes
    assert_eq!(w.content.home.scoped("budget"), "budget");
    assert!(w.click(&Act::HomeScope(true)));
    assert_eq!(w.content.home.scoped("budget"), "budget in:home");
    assert!(w.click(&Act::HomeScope(false)));
    assert_eq!(w.content.home.scoped("budget"), "budget");
    w.model.search_live("budget");
    assert_eq!(w.model.search_query_text(), "budget", "the typed text is the one query");
}

#[test]
fn a_folder_keeps_its_toolbar_search_and_the_home_page_adds_no_second_one() {
    let (_d, home) = sandbox();
    let mut w = Win::new(&home.join("Documents"));
    w.draw();
    assert_eq!(controls::all().iter().filter(|h| h.act == Act::Search).count(), 1);
    assert!(!controls::all().iter().any(|h| matches!(h.act, Act::HomeScope(_))), "no Home scope control in a folder");
}

#[test]
fn automation_is_reached_from_the_sidebar_entry_only() {
    let (_d, home) = sandbox();
    let mut w = overview(&home);
    let link = Act::Place("sankasi://rules".into(), "Automation".into());
    let in_page: Vec<_> = controls::all().into_iter().filter(|h| h.act == link && h.x > 260).collect();
    assert!(in_page.is_empty(), "Home has no Automation action of its own: {} found", in_page.len());
    let all = controls::all().into_iter().filter(|h| h.act == link).count();
    assert_eq!(all, 1, "one Automation action in Home navigation: the sidebar entry");
    // the bottom area of the page holds nothing that leads to the rules
    let bottom: Vec<_> = controls::all().into_iter().filter(|h| h.x > 260 && h.y > crate::batch2_harness::H as i32 - 80).collect();
    assert!(!bottom.iter().any(|h| matches!(&h.act, Act::Place(p, _) if p == "sankasi://rules")));
    // and the one entry opens the rules view
    assert!(w.click(&link));
    assert_eq!(w.model.current_path_str(), "sankasi://rules");
}
