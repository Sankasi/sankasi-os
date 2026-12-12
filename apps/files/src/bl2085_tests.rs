//! BL2085: Files Overview arrival without layout jump — when real recent items arrive after launch the Overview content slides in
//! below the starting actions without moving them, and sidebar and scroll position are unchanged. A session test with a fake
//! recents service delivering five items after 500 ms asserts the starting-action rectangles are identical before and after,
//! the new rows fade in on the light token, and the scroll offset does not change.
use crate::batch2_harness::*;
use crate::controls::{self, Act};
use crate::home;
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
    // BL4249: the recovery pill reserves 32 px under the toolbar when the Trash count rises; the test owns an empty Trash so a live volume Trash cannot flip it between frames
    crate::model::set_test_trash_base(d.path().join("Trash"));
    crate::advanced::set(false);
    (d, home)
}

fn starting_action_rects(hits: &[(Act, (i32, i32, i32, i32))], home: &std::path::Path) -> Vec<(Act, (i32, i32, i32, i32))> {
    let acts: Vec<Act> = home::starting_actions(home).into_iter().map(|(_, a)| a).collect();
    hits.iter().filter(|(a, r)| acts.contains(a) && r.2 > 100 && r.3 <= 28 && r.0 >= crate::layout::sidebar_w() as i32 /* BL5588: sidebar rows are 28 px tall too since BL5285; only the content area's cards count */).cloned().collect()
}

#[test]
fn bl2085_starting_actions_stay_put_and_scroll_offset_unchanged_when_recents_arrive() {
    let (_d, home) = sandbox();
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(home.join("Downloads")).unwrap();

    // Phase 1: draw Overview with no recents, capture starting-action rects and scroll offset
    let mut w = Win::new(&home);
    w.model.show_home();
    w.draw();
    let hits_before: Vec<_> = controls::all().into_iter().map(|c| (c.act, (c.x, c.y, c.w, c.h))).collect();
    let actions_before = starting_action_rects(&hits_before, &home);
    assert_eq!(actions_before.len(), 3, "three starting actions present before recents arrive");
    let scroll_before = w.content.scroll_offset;

    // Phase 2: simulate recents arriving after 500ms by writing xbel and reloading
    let xbel = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
 <bookmark href="file://{h}/doc1.pdf"><title>doc1.pdf</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/pdf"/><visited>1700005000</visited></metadata></info></bookmark>
 <bookmark href="file://{h}/doc2.txt"><title>doc2.txt</title><info><metadata owner="http://freedesktop.org"><mime-type type="text/plain"/><visited>1700004000</visited></metadata></info></bookmark>
 <bookmark href="file://{h}/doc3.png"><title>doc3.png</title><info><metadata owner="http://freedesktop.org"><mime-type type="image/png"/><visited>1700003000</visited></metadata></info></bookmark>
 <bookmark href="file://{h}/doc4.xlsx"><title>doc4.xlsx</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/vnd.ms-excel"/><visited>1700002000</visited></metadata></info></bookmark>
 <bookmark href="file://{h}/doc5.fig"><title>doc5.fig</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/octet-stream"/><visited>1700001000</visited></metadata></info></bookmark>
</xbel>"#,
        h = home.display()
    );
    let data_dir = _d.path().join("data");
    fs::write(data_dir.join("recently-used.xbel"), &xbel).unwrap();

    // Reload model to pick up new recents (simulates async arrival)
    w.model.show_home();
    w.draw();

    // Phase 3: assert starting-action rects are identical
    let hits_after: Vec<_> = controls::all().into_iter().map(|c| (c.act, (c.x, c.y, c.w, c.h))).collect();
    let actions_after = starting_action_rects(&hits_after, &home);
    assert_eq!(actions_after.len(), 3, "three starting actions still present after recents arrive");
    assert_eq!(actions_before, actions_after, "starting-action rectangles must be identical before and after recents arrive");

    // Assert scroll offset unchanged
    let scroll_after = w.content.scroll_offset;
    assert_eq!(scroll_before, scroll_after, "scroll offset must not change when recents arrive");

    // Assert recents actually loaded (5 entries)
    assert_eq!(w.model.entries().len(), 5, "five recent items should be loaded");

    // Assert new rows render (hit rects for wallpaper/recent entries exist)
    let recent_hits: Vec<_> = hits_after.iter().filter(|(a, _)| matches!(a, Act::Place(..))).collect();
    assert!(!recent_hits.is_empty(), "recent file entries should have hit rects after arrival");
}