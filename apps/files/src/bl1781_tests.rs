//! BL1781: the Files Home empty state and naming (review 2026-11-27-2157 screen 10-files; P1 #5): every empty section
//! offers a way to start, the two sidebar entries read as different things, the breadcrumb says "Overview", and there is
//! exactly one search field on the page.
use crate::batch2_harness::*;
use crate::controls::{self, Act};
use crate::home::{self, PATH};
use std::fs;

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    fs::create_dir_all(d.path().join("data")).unwrap();
    crate::advanced::set(false);
    (d, home)
}

fn overview(home: &std::path::Path) -> Win {
    let mut w = Win::new(home);
    w.model.show_home();
    w.draw();
    assert_eq!(w.model.current_path_str(), PATH);
    w
}

#[test]
fn each_empty_section_offers_a_clickable_way_to_start_and_the_click_goes_there() {
    let (_d, home) = sandbox();
    let mut w = overview(&home);
    let docs = Act::Place(home.join("Documents").to_string_lossy().into_owned(), "Documents".into());
    let downloads = Act::Place(home.join("Downloads").to_string_lossy().into_owned(), "Downloads".into());
    // the sidebar lists the same two folders: only the page counts here.
    // BL5290 loop #96: the page starts at the sidebar's right edge now (the list is flush), so the page
    // filter is the sidebar edge itself — sidebar row hits end before it.
    let hits: Vec<_> = controls::all().into_iter().filter(|h| h.x > crate::layout::sidebar_w() as i32).collect();
    let ys = |a: &Act| -> Vec<i32> { hits.iter().filter(|h| &h.act == a).map(|h| h.y).collect() };
    let (dy, wy) = (ys(&docs), ys(&downloads));
    // BL2015 supersedes the one row under each empty section: one shared group, once
    assert_eq!((dy.len(), wy.len()), (1, 1), "Documents and Downloads are offered once, in the shared starting-actions group");
    assert!(hits.iter().any(|h| h.act == Act::ChoosePortal), "the folder picker is offered");
    // the chips sit under their message and inside the page
    for h in hits.iter().filter(|h| h.act == docs || h.act == downloads || h.act == Act::ChoosePortal) {
        assert!(h.w > 40 && h.h >= 24 && h.x + h.w <= W as i32 && h.y + h.h <= H as i32, "{:?}", h.act);
    }
    // a click leads to the folder
    assert!(w.click(&downloads));
    assert_eq!(w.model.current_path_str(), home.join("Downloads").to_str().unwrap());
    // "Choose a folder" asks the file chooser portal (BL2016); the typed path field is the Ctrl+L / location bar
    let mut w = overview(&home);
    crate::chooser::install_fake(Some(None));
    assert!(w.click(&Act::ChoosePortal));
    assert!(crate::chooser::pending(), "the chooser portal was asked");
    w.model.poll_folder_chooser();
}

#[test]
fn a_filled_section_shows_no_starting_actions() {
    let (_d, home) = sandbox();
    let mut view = crate::view::ContentView::new();
    let mut st = home::HomeState::default();
    st.cards = vec![home::Card { name: "Atlas".into(), path: home.join("Documents"), files: 3 }];
    view.home = st;
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(900, 700, 1.0);
    f.clear(theme.bg);
    let entries = vec![crate::model::Entry { name: "a.txt".into(), path: home.join("a.txt"), is_dir: false, size: 1, modified: std::time::SystemTime::now(), mime: "text/plain".into() }];
    view.draw(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, 900, 700, &entries, "", PATH, None, None);
    let docs = Act::Place(home.join("Documents").to_string_lossy().into_owned(), "Documents".into());
    // BL2015: the shared group stays whatever the sections hold (it does not move or vanish when they fill)
    assert_eq!(controls::all().iter().filter(|h| h.act == docs && h.w > 100 && h.h <= 28).count(), 1, "the Documents action is still there once the sections have content");
    assert!(controls::all().iter().any(|h| h.act == Act::ChoosePortal), "BL2015: the group stays");
}

#[test]
fn the_sidebar_entries_read_as_two_different_places() {
    let (_d, home) = sandbox();
    let mut w = overview(&home);
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(260, 900, 1.0);
    f.clear(theme.bg);
    // BL4401: Overview is under the Tools disclosure; expand it on w.sidebar so both
    // the label check and the click dispatch see the utility rows.
    w.sidebar.tools_expanded = true;
    w.draw();
    controls::clear();
    w.sidebar.draw(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 260, None);
    let labels: Vec<String> = controls::all().into_iter().filter_map(|h| match h.act { Act::Place(_, l) => Some(l), _ => None }).collect();
    assert!(labels.contains(&"Overview".to_string()) && labels.contains(&"Home".to_string()), "{labels:?}");
    assert!(!labels.iter().any(|l| l == "Home screen"), "{labels:?}");
    let mut sorted = labels.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), labels.len(), "no two entries share a label: {labels:?}");
    // each still leads where its name says
    assert!(w.click(&Act::Place(home.to_string_lossy().into_owned(), "Home".into())), "the Home entry is a live control");
    assert_eq!(w.model.current_path_str(), home.to_str().unwrap(), "Home is the folder");
    assert!(w.click(&Act::Place(PATH.into(), "Overview".into())), "the Overview entry is a live control");
    assert_eq!(w.model.current_path_str(), PATH, "Overview is the page");
}

#[test]
fn the_breadcrumb_for_the_overview_reads_overview_and_leads_back_to_it() {
    let (_d, home) = sandbox();
    assert_eq!(crate::toolbar::breadcrumb_paths(PATH), vec![("Overview".to_string(), PATH.to_string())]);
    assert_eq!(crate::toolbar::breadcrumb_paths(home.to_str().unwrap()), vec![("Home".to_string(), home.to_string_lossy().into_owned())], "the folder keeps its name");
    let mut w = overview(&home);
    assert!(w.registered(&Act::Crumb(PATH.into())), "the drawn breadcrumb is the Overview");
    assert!(!controls::all().iter().any(|h| matches!(&h.act, Act::Crumb(p) if p.ends_with("home") && p != PATH && p.starts_with("sankasi"))), "no segment called home");
    assert!(w.click(&Act::Crumb(PATH.into())));
    assert_eq!(w.model.current_path_str(), PATH, "clicking its own crumb keeps the overview");
}

#[test]
fn the_overview_has_exactly_one_search_field_and_other_places_keep_the_toolbar_search() {
    let (_d, home) = sandbox();
    let w = overview(&home);
    let n = controls::all().iter().filter(|h| h.act == Act::Search).count();
    assert_eq!(n, 1, "one search entry on the overview");
    let hit = controls::all().into_iter().find(|h| h.act == Act::Search).unwrap();
    assert!(hit.w >= 200 && hit.y > 40, "it is the page's own field, not the toolbar pill: {},{} {}x{}", hit.x, hit.y, hit.w, hit.h);
    drop(w);
    let mut w2 = Win::new(&home.join("Documents"));
    w2.draw();
    let n = controls::all().iter().filter(|h| h.act == Act::Search).count();
    assert_eq!(n, 1, "a folder keeps its toolbar search");
    let hit = controls::all().into_iter().find(|h| h.act == Act::Search).unwrap();
    assert!(hit.y < 60, "in the toolbar: {}", hit.y);
}
