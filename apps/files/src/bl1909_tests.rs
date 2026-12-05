//! BL1909: Reopen sessions: the offer at launch, restore only after accepting, Always reopen, declining opens the start only.
use crate::controls::{self, Act};
use crate::model::{FileModel, SortKey};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn dirs() -> (tempfile::TempDir, [std::path::PathBuf; 3]) {
    let base = tempfile::tempdir().unwrap();
    let mut out = Vec::new();
    for n in ["alpha", "beta", "gamma"] {
        let d = base.path().join(n);
        std::fs::create_dir(&d).unwrap();
        for f in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(d.join(f), n.repeat(3 + f.len())).unwrap();
        }
        out.push(d);
    }
    let [a, b, c]: [std::path::PathBuf; 3] = out.try_into().unwrap();
    (base, [a, b, c])
}

fn sorts(m: &mut FileModel) -> Vec<(String, SortKey, bool)> {
    (0..m.tab_count()).map(|i| {
        m.select_tab(i);
        (m.current_path_str().rsplit('/').next().unwrap().to_string(), m.sort_key(), m.sort_reversed())
    }).collect()
}

fn paint_strip(m: &FileModel) {
    controls::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1200, 800);
    crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), m, &crate::sidebar::Sidebar::new(), &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
}

fn click(m: &mut FileModel, act: Act) {
    let mut tb = crate::toolbar::Toolbar::new();
    let mut view = crate::view::ContentView::new();
    controls::perform(&act, m, &mut tb, &mut view);
}

#[test]
fn bl1909_three_tabs_with_distinct_sorts_are_offered_restored_on_accept_and_declining_opens_the_start_only() {
    let cfg = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
    let (_base, [a, b, c]) = dirs();

    // session one: three tabs, three sorts, the middle tab active with a file selected
    let mut m = FileModel::new();
    m.navigate_to(a.to_str().unwrap());
    m.set_sort(SortKey::Size, false);
    m.new_tab();
    m.navigate_to(b.to_str().unwrap());
    m.set_sort(SortKey::Date, true);
    m.new_tab();
    m.navigate_to(c.to_str().unwrap());
    m.set_sort(SortKey::Name, true);
    m.select_tab(1);
    let i = m.entries().iter().position(|e| e.name == "b.txt").unwrap();
    m.select_index(i);
    let mut tracker = crate::session::Tracker::default();
    assert!(tracker.sync(&m), "the session is saved as the tabs change");
    assert!(!tracker.sync(&m), "and only when they change");
    drop(m); // Files closes

    // relaunch: the offer, nothing restored yet
    let mut m2 = FileModel::new();
    m2.session_start();
    assert!(m2.session_offer.is_some(), "the offer is made");
    assert_eq!(m2.tab_count(), 1, "nothing is restored before the person accepts");
    paint_strip(&m2);
    let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::SessionReopen) && acts.contains(&Act::SessionDismiss) && acts.contains(&Act::SessionAlways), "the strip's three controls are registered");
    // while the offer waits, the saved session is not overwritten by this window's start
    let mut t2 = crate::session::Tracker::default();
    assert!(!t2.sync(&m2));
    assert_eq!(crate::session::load().0.unwrap().tabs.len(), 3);

    // accept: tabs, folders and sorts, the active tab and its selection
    click(&mut m2, Act::SessionReopen);
    assert!(m2.session_offer.is_none());
    assert_eq!(m2.tab_count(), 3);
    assert_eq!(m2.active_tab_index(), 1);
    assert_eq!(m2.selected_name().as_deref(), Some("b.txt"));
    assert_eq!(
        sorts(&mut m2),
        vec![("alpha".to_string(), SortKey::Size, false), ("beta".to_string(), SortKey::Date, true), ("gamma".to_string(), SortKey::Name, true)]
    );

    // decline: Home (the start) only, and the offer is gone
    let mut m3 = FileModel::new();
    let start = m3.current_path_str().to_string();
    m3.session_start();
    assert!(m3.session_offer.is_some());
    click(&mut m3, Act::SessionDismiss);
    assert!(m3.session_offer.is_none());
    assert_eq!((m3.tab_count(), m3.current_path_str().to_string()), (1, start), "declining opens the start only");
    paint_strip(&m3);
    assert!(!controls::all().iter().any(|h| h.act == Act::SessionReopen), "the strip is gone");
    // after declining, the window's own state replaces the saved session
    let mut t3 = crate::session::Tracker::default();
    assert!(t3.sync(&m3));
    assert_eq!(crate::session::load().0.unwrap().tabs.len(), 1);
}

#[test]
fn bl1909_always_reopen_restores_without_asking_next_time() {
    let cfg = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
    let (_base, [a, b, _c]) = dirs();
    let mut m = FileModel::new();
    m.navigate_to(a.to_str().unwrap());
    m.new_tab();
    m.navigate_to(b.to_str().unwrap());
    crate::session::Tracker::default().sync(&m);

    let mut m2 = FileModel::new();
    m2.session_start();
    click(&mut m2, Act::SessionAlways);
    assert_eq!(m2.tab_count(), 2, "Always reopen also reopens now");
    assert!(crate::session::load().1, "and is remembered");

    let mut m3 = FileModel::new();
    m3.session_start();
    assert!(m3.session_offer.is_none(), "no question the next time");
    assert_eq!(m3.tab_count(), 2, "the session is back");
    // a single-tab session at the start folder is not worth offering
    let cfg2 = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg2.path());
    let lone = FileModel::new();
    crate::session::Tracker::default().sync(&lone);
    let mut m4 = FileModel::new();
    m4.session_start();
    assert!(m4.session_offer.is_none());
}
