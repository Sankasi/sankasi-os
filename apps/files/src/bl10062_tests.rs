//! BL10062 (Files Trash Put Back, P1): "Put Back" heads the Trash's context menu and returns every selected item to the path it was
//! deleted from, together; the Original location column is 160 px in 28 px rows; items whose folder is gone wait in a solid neutral
//! sheet (20 px padding) that recreates the folder, puts them in Home, or lets the person choose.

use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::view::ContextAction;
use std::fs;
use std::path::{Path, PathBuf};

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", t.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", t.path().join("data"));
    crate::model::set_test_trash_base(t.path().join("Trash"));
    (t, home)
}

/// Move `names` of `dir` to the Trash the way the window does (Delete), returning where they went.
fn trash_from(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    let mut w = Win::new(dir);
    names
        .iter()
        .map(|n| {
            w.select(n);
            w.key(111, false, false, false);
            let p = crate::model::trash_files_dir().join(n);
            assert!(p.exists(), "{n} is in the Trash");
            p
        })
        .collect()
}

fn info(name: &str) -> PathBuf {
    crate::model::trash_files_dir().parent().unwrap().join("info").join(format!("{name}.trashinfo"))
}

fn trash_window_with(selected: &[&str]) -> Win {
    let mut w = Win::new(&crate::model::trash_files_dir());
    assert!(w.model.in_trash());
    let list: Vec<String> = w.model.entries().iter().map(|e| e.name.clone()).collect();
    let mut first = true;
    for (i, n) in list.iter().enumerate() {
        if selected.contains(&n.as_str()) {
            w.model.click_select(i, !first, false);
            first = false;
        }
    }
    assert_eq!(w.model.selected_count(), selected.len());
    w
}

#[test]
fn items_trashed_from_two_folders_are_put_back_together_with_their_contents() {
    let (_t, home) = sandbox();
    let (work, pics) = (home.join("Documents/Work"), home.join("Pictures/Trip"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&pics).unwrap();
    fs::write(work.join("plan.txt"), "the plan").unwrap();
    fs::write(work.join("budget.csv"), "1,2,3").unwrap();
    fs::create_dir_all(pics.join("day one")).unwrap();
    fs::write(pics.join("day one/beach.jpg"), [0xff, 0xd8, 0xff, 1, 2, 3]).unwrap();
    trash_from(&work, &["plan.txt", "budget.csv"]);
    trash_from(&pics, &["day one"]);
    assert!(!work.join("plan.txt").exists() && !pics.join("day one").exists());

    let mut w = trash_window_with(&["plan.txt", "budget.csv", "day one"]);
    assert!(w.model.open_context_menu(300, 200));
    let menu = w.model.context_menu.as_mut().unwrap();
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels.first(), Some(&"Put Back"), "Put Back comes first: {labels:?}");
    assert!(labels.contains(&"Delete Immediately\u{2026}"), "{labels:?}");
    assert!(!menu.items.iter().any(|i| matches!(i.action, ContextAction::Rename | ContextAction::Cut | ContextAction::MoveToTrash | ContextAction::RenameItems)), "no Rename, Cut or Move to Trash in the Trash: {labels:?}");
    menu.selected = 0;
    w.model.context_menu_activate();
    w.draw();

    assert_eq!(fs::read_to_string(work.join("plan.txt")).unwrap(), "the plan");
    assert_eq!(fs::read_to_string(work.join("budget.csv")).unwrap(), "1,2,3");
    assert_eq!(fs::read(pics.join("day one/beach.jpg")).unwrap(), [0xff, 0xd8, 0xff, 1, 2, 3], "a folder comes back with what is in it");
    for n in ["plan.txt", "budget.csv", "day one"] {
        assert!(!crate::model::trash_files_dir().join(n).exists() && !info(n).exists(), "{n} and its info left the Trash");
    }
    assert!(w.model.active_dialog.is_none(), "nothing to ask");
    assert!(w.model.op_notice.as_deref().unwrap_or("").contains("Restored 3 items"), "{:?}", w.model.op_notice);
}

#[test]
fn a_gone_folder_waits_in_the_sheet_while_the_rest_goes_back_and_recreate_puts_it_where_it_was() {
    let (t, home) = sandbox();
    let old = t.path().join("Old Project");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("notes.md"), "# notes").unwrap();
    fs::write(home.join("Documents/keep.txt"), "keep").unwrap();
    trash_from(&old, &["notes.md"]);
    trash_from(&home.join("Documents"), &["keep.txt"]);
    fs::remove_dir_all(&old).unwrap();

    let mut w = trash_window_with(&["notes.md", "keep.txt"]);
    w.model.restore_selected_trash();
    assert_eq!(fs::read_to_string(home.join("Documents/keep.txt")).unwrap(), "keep", "the item whose folder is there went back at once");
    let Some(ActiveDialog::PutBack(sheet)) = w.model.active_dialog.clone() else { panic!("the sheet is shown") };
    assert_eq!(sheet.missing, vec![(crate::model::trash_files_dir().join("notes.md"), old.join("notes.md"))]);
    assert_eq!(sheet.done, 1);
    assert_eq!(sheet.folders(), vec![old.clone()]);

    // drawn: 520 px wide, solid (no frosted glass), with the default and the other ways
    w.draw();
    for act in [Act::PutBackRecreate, Act::PutBackHome, Act::PanelClose] {
        assert!(w.registered(&act), "{act:?}");
    }
    let (sx, sy, sw, sh) = crate::view::put_back_sheet_rect(&sheet, W, H);
    assert_eq!(sw, 520);
    let px = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(w.pixels()[(y as u32 * W + x as u32) as usize]);
    let body = px(sx + 8, sy + sh / 2);
    assert_eq!(body, [40, 40, 42], "a solid neutral sheet in dark: {body:?}");
    assert_eq!(px(sx + sw - 10, sy + 60), body, "the same solid fill at the other side");
    let (rx, _) = crate::controls::centre_of(&Act::PutBackRecreate).unwrap();
    let (hx, _) = crate::controls::centre_of(&Act::PutBackHome).unwrap();
    assert!(rx > hx, "the default is the rightmost button");

    assert!(w.click(&Act::PutBackRecreate));
    assert_eq!(fs::read_to_string(old.join("notes.md")).unwrap(), "# notes", "the folder was made again and the item is back in it");
    assert!(!info("notes.md").exists());
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn cancel_leaves_the_item_in_the_trash_and_home_is_the_other_way() {
    let (t, home) = sandbox();
    let gone = t.path().join("gone");
    fs::create_dir_all(&gone).unwrap();
    fs::write(gone.join("x.txt"), "X").unwrap();
    let item = trash_from(&gone, &["x.txt"]).remove(0);
    fs::remove_dir_all(&gone).unwrap();
    let mut w = trash_window_with(&["x.txt"]);
    w.model.restore_selected_trash();
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::PutBack(_))));
    assert!(w.click(&Act::PanelClose));
    assert!(w.model.active_dialog.is_none() && item.exists() && !gone.exists(), "Cancel does nothing");
    let mut w = trash_window_with(&["x.txt"]);
    w.model.restore_selected_trash();
    assert!(w.click(&Act::PutBackHome));
    assert_eq!(fs::read_to_string(home.join("x.txt")).unwrap(), "X");
    assert!(!item.exists() && !gone.exists(), "Home, and the gone folder is not made");
}

#[test]
fn the_original_location_column_is_160_in_28_px_rows() {
    for width in [700, 1000, 1400] {
        let c = crate::trash_view::columns(width);
        assert_eq!(c[1].2, 160, "Original location 160 px at {width}");
        assert_eq!(c[0].2, width - 32 - 140 - 80 - 160, "Name takes the rest at {width}");
    }
    assert_eq!(crate::trash_view::ROW_H, 28);
    assert_eq!(crate::trash_view::heading(crate::details::Column::Original), "Original location");
}
