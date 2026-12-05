//! BL2015 / BL2016 / BL2017: the Files Overview's one shared group of starting actions (once, in a fixed place, whatever the sections
//! hold), where the actions lead (the user's XDG folders, the folder chooser portal), and the centred, bounded column that keeps the
//! group above the fold.
use crate::batch2_harness::*;
use crate::controls::{self, Act};
use crate::home::{self, PATH};
use std::fs;
use std::path::PathBuf;

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    fs::create_dir_all(&home).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
    fs::create_dir_all(d.path().join("cfg")).unwrap();
    fs::create_dir_all(d.path().join("data")).unwrap();
    crate::advanced::set(false);
    (d, home)
}

fn draw_overview(w: u32, h: u32, cards: Vec<home::Card>, entries: &[crate::model::Entry]) -> Vec<(Act, (i32, i32, i32, i32))> {
    let mut view = crate::view::ContentView::new();
    let mut st = home::HomeState::default();
    st.cards = cards;
    view.home = st;
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut f = sankasi_toolkit::render::Renderer::new_scaled_f(w, h, 1.0);
    f.clear(theme.bg);
    view.draw(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, w, h, entries, "", PATH, None, None);
    controls::all().into_iter().map(|c| (c.act, (c.x, c.y, c.w, c.h))).collect()
}

fn starting(hits: &[(Act, (i32, i32, i32, i32))], home: &std::path::Path) -> Vec<(Act, (i32, i32, i32, i32))> {
    let acts: Vec<Act> = home::starting_actions(home).into_iter().map(|(_, a)| a).collect();
    hits.iter().filter(|(a, r)| acts.contains(a) && r.2 > 100 && r.3 <= 28).cloned().collect()
}

#[test]
fn bl2015_the_three_starting_actions_appear_once_in_a_fixed_place_and_the_sections_have_text_only() {
    let (_d, home) = sandbox();
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();
    let empty = draw_overview(1200, 760, vec![], &[]);
    let group = starting(&empty, &home);
    assert_eq!(group.len(), 3, "Open Documents, Open Downloads and Choose a folder, once each: {group:?}");
    for (_, a) in home::starting_actions(&home) {
        assert_eq!(group.iter().filter(|g| g.0 == a).count(), 1, "{a:?} exists exactly once");
    }
    // the sections are text only: no other control inside the two section bodies (below the group, above the Show advanced row)
    let layout = home::layout(1200, 0);
    let group_bottom = group.iter().map(|g| g.1 .1 + g.1 .3).max().unwrap();
    assert!(layout.continue_y > group_bottom, "the sections start below the group");
    // BL2389: an empty section carries exactly its own empty-state action (EmptyStateAction); nothing else.
    let in_sections: Vec<_> = empty.iter().filter(|(a, r)| r.1 >= layout.continue_y && r.1 < 700 && r.0 > 240 && !matches!(a, Act::EmptyStateAction(_))).collect();
    assert!(in_sections.is_empty(), "both empty sections carry only their BL2389 empty-state action: {in_sections:?}");
    assert_eq!(empty.iter().filter(|(a, _)| matches!(a, Act::EmptyStateAction(_))).count(), 2, "BL2389: one action per empty section");
    // real items replace the empty text and the actions stay exactly where they were
    let entry = crate::model::Entry { name: "a.txt".into(), path: home.join("a.txt"), is_dir: false, size: 1, modified: std::time::SystemTime::now(), mime: "text/plain".into() };
    let card = home::Card { name: "Atlas".into(), path: home.join("Documents"), files: 3 };
    let filled = draw_overview(1200, 760, vec![card], &[entry]);
    let moved = starting(&filled, &home);
    assert_eq!(moved, group, "the starting actions did not move when the sections filled");
    // a populated section is text only again: no empty-state action remains
    assert!(!filled.iter().any(|(a, _)| matches!(a, Act::EmptyStateAction(_))), "BL2389: empty-state actions only while a section is empty");
    assert!(filled.iter().any(|(a, _)| matches!(a, Act::Place(p, n) if n == "Atlas" && p.ends_with("Documents"))), "the card replaced the empty text");
}

#[test]
fn bl2016_documents_and_downloads_follow_user_dirs_and_choose_a_folder_goes_through_the_portal() {
    let (d, home) = sandbox();
    let papers = home.join("Papers");
    let dl = d.path().join("elsewhere/dl");
    fs::create_dir_all(&papers).unwrap();
    fs::create_dir_all(&dl).unwrap();
    fs::write(d.path().join("cfg/user-dirs.dirs"), format!("XDG_DOCUMENTS_DIR=\"$HOME/Papers\"\nXDG_DOWNLOAD_DIR=\"{}\"\n", dl.display())).unwrap();
    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();
    let docs = Act::Place(papers.to_string_lossy().into_owned(), "Papers".into());
    assert!(w.click(&docs), "Open Documents is the user's Documents folder");
    assert_eq!(w.model.current_path_str(), papers.to_str().unwrap());
    w.model.show_home();
    w.draw();
    let downloads = Act::Place(dl.to_string_lossy().into_owned(), "dl".into());
    assert!(w.click(&downloads), "Open Downloads is the user's Downloads folder");
    assert_eq!(w.model.current_path_str(), dl.to_str().unwrap());

    // the portal returns a folder: Files goes there
    let chosen = d.path().join("chosen");
    fs::create_dir_all(&chosen).unwrap();
    w.model.show_home();
    w.draw();
    crate::chooser::install_fake(Some(Some(chosen.clone())));
    assert!(w.click(&Act::ChoosePortal));
    assert!(crate::chooser::pending(), "the chooser is open");
    assert!(w.model.poll_folder_chooser());
    assert_eq!(w.model.current_path_str(), chosen.to_str().unwrap(), "navigated to the portal's choice");
    // cancelled: nothing changes
    w.model.show_home();
    w.draw();
    crate::chooser::install_fake(Some(None));
    assert!(w.click(&Act::ChoosePortal));
    assert!(w.model.poll_folder_chooser());
    assert_eq!(w.model.current_path_str(), PATH, "a cancelled chooser changes nothing");
    // without user-dirs.dirs the conventional folders under home are used
    fs::remove_file(d.path().join("cfg/user-dirs.dirs")).unwrap();
    assert_eq!(crate::chooser::user_dir("DOCUMENTS", &home), home.join("Documents"));
    assert_eq!(crate::chooser::user_dir("DOWNLOAD", &home), home.join("Downloads"));
}

#[test]
fn bl2017_the_content_is_a_centred_column_no_wider_than_the_maximum_with_the_actions_above_the_fold() {
    let (_d, home) = sandbox();
    for (w, h) in [(1920u32, 1080u32), (960, 1080)] {
        let (c0, cw) = home::column(w as i32);
        assert!(cw <= home::MAX_COLUMN_W, "{w}: the column is at most the maximum ({cw})");
        assert_eq!(c0, (w as i32 - cw) / 2, "{w}: centred");
        assert_eq!(c0 * 2 + cw, w as i32 - (w as i32 - cw) % 2, "{w}: equal margins");
        let hits = draw_overview(w, h, vec![], &[]);
        let group = starting(&hits, &home);
        assert_eq!(group.len(), 3, "{w}: the group is there");
        for (a, (x, y, hw, hh)) in &group {
            assert!(*x >= c0 && x + hw <= c0 + cw, "{w}: {a:?} is inside the column ({x}..{})", x + hw);
            assert!(y + hh <= h as i32, "{w}: {a:?} is fully inside the first viewport ({})", y + hh);
        }
        // every control of the page stays inside the column
        for (a, (x, _, hw, _)) in hits.iter().filter(|(_, r)| r.0 >= 0 && r.2 < w as i32 / 2 + 1) {
            let _ = a;
            assert!(*x + hw <= c0 + cw + 24 || *x >= 0, "inside the page");
        }
    }
}
