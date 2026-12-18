//! BL1845: the Trash UI over a real XDG trash fixture.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::model::{set_test_trash_base, trash_files_dir, trash_total_bytes, FileModel};
use std::fs;
use std::path::Path;

fn count(p: &Path) -> usize {
    fs::read_dir(p).map(|d| d.count()).unwrap_or(0)
}

fn trash_dir_of(t: &Path) -> std::path::PathBuf {
    t.join("Trash")
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf, Win) {
    let t = tempfile::tempdir().unwrap();
    set_test_trash_base(trash_dir_of(t.path()));
    let docs = t.path().join("docs");
    fs::create_dir(&docs).unwrap();
    for n in ["a.txt", "b.txt", "c.txt"] {
        fs::write(docs.join(n), n.trim_end_matches(".txt")).unwrap();
    }
    let w = Win::new(&docs);
    (t, docs, w)
}

fn trash_all_three(w: &mut Win) {
    for n in ["a.txt", "b.txt", "c.txt"] {
        w.select(n);
        w.key(111, false, false, false); // Delete: to the Trash
    }
}

fn open_trash(w: &mut Win) {
    let path = trash_files_dir().to_string_lossy().to_string();
    assert!(w.click(&Act::Place(path, "Trash".into())), "the sidebar has a Trash row");
}

#[test]
fn deleting_three_files_fills_the_trash_and_the_sidebar_row_counts_them() {
    let (t, _docs, mut w) = setup();
    assert_eq!(FileModel::trash_item_count(), 0);
    trash_all_three(&mut w);
    let base = trash_dir_of(t.path());
    assert_eq!((count(&base.join("files")), count(&base.join("info"))), (3, 3));
    assert_eq!(FileModel::trash_item_count(), 3);
    w.draw(); // the row paints its count
    open_trash(&mut w);
    assert!(w.model.in_trash());
    assert_eq!(w.model.entries().len(), 3);
    assert_eq!(crate::banner::title(w.model.trash_count()), "Trash \u{b7} 3 items");
}

#[test]
fn restoring_into_a_name_that_now_exists_comes_back_renamed_and_never_overwrites() {
    let (_t, docs, mut w) = setup();
    trash_all_three(&mut w);
    fs::write(docs.join("a.txt"), "the newcomer").unwrap(); // the name is taken again
    open_trash(&mut w);
    assert!(!w.registered(&Act::TrashRestore), "Restore needs a selection");
    w.select("a.txt");
    assert!(w.registered(&Act::TrashRestore) && w.registered(&Act::TrashRestoreAll));
    assert!(w.click(&Act::TrashRestore));
    assert_eq!(fs::read_to_string(docs.join("a.txt")).unwrap(), "the newcomer", "the name that was taken is untouched");
    assert_eq!(fs::read_to_string(docs.join("a (2).txt")).unwrap(), "a", "it came back renamed");
    assert_eq!(FileModel::trash_item_count(), 2);
    let note = w.model.op_notice.clone().unwrap();
    assert!(note.contains("Restored 1 item") && note.contains("1 was renamed"), "{note}");
    // a restore whose folder is gone is explained (BL2076) and goes to Home or a chosen folder: it is no longer recreated
    fs::remove_dir_all(docs.join("a (2).txt")).ok();
    let gone = docs.parent().unwrap().join("vanished");
    fs::create_dir(&gone).unwrap();
    fs::write(gone.join("z.txt"), "z").unwrap();
    let mut m = FileModel::new();
    m.navigate_to(gone.to_str().unwrap());
    m.select_index(0);
    m.trash_selected();
    fs::remove_dir_all(&gone).unwrap();
    w.model.navigate_to(trash_files_dir().to_str().unwrap());
    let z = w.model.entries().iter().position(|e| e.name == "z.txt").unwrap();
    w.model.select_index(z);
    w.model.restore_selected_trash();
    // BL10062: the Put Back sheet says the folder is gone; recreating it is an explicit choice there, never quiet
    let Some(crate::dialogs::ActiveDialog::PutBack(p)) = &w.model.active_dialog else { panic!("the Put Back sheet explains why it cannot go back") };
    assert_eq!(p.folders(), vec![gone.clone()]);
    assert!(!gone.exists(), "the folder is not quietly recreated");
    let item = trash_files_dir().join("z.txt");
    w.model.restore_guide_home(&item);
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    assert_eq!(fs::read_to_string(home.join("z.txt")).unwrap(), "z", "Restore to Home puts it back");
}

#[test]
fn restore_all_empties_the_trash_and_the_empty_trash_has_its_own_state() {
    let (_t, docs, mut w) = setup();
    trash_all_three(&mut w);
    for n in ["a.txt", "b.txt", "c.txt"] {
        assert!(!docs.join(n).exists());
    }
    open_trash(&mut w);
    assert!(w.click(&Act::TrashRestoreAll));
    for n in ["a.txt", "b.txt", "c.txt"] {
        assert!(docs.join(n).exists(), "{n} is back");
    }
    assert_eq!(FileModel::trash_item_count(), 0);
    assert!(w.model.op_notice.as_deref().unwrap().starts_with("Restored 3 items"));
    assert!(!w.registered(&Act::TrashRestoreAll) && !w.registered(&Act::TrashEmpty), "nothing left to restore or erase");
    assert_eq!(crate::banner::title(0), "Trash is empty");
    let p = trash_files_dir().to_string_lossy().to_string();
    assert_eq!(crate::view::empty_state_title("", &p, None), "Trash is empty");
    assert_eq!(crate::view::empty_state_title("", "/home/me/Documents", None), "No items", "other folders keep their own (BL4252)");
}

#[test]
fn empty_trash_asks_with_the_count_and_the_total_size_then_leaves_both_folders_empty() {
    let (t, _docs, mut w) = setup();
    trash_all_three(&mut w);
    open_trash(&mut w);
    assert!(w.click(&Act::TrashEmpty));
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::EmptyTrash { count: 3 })));
    assert_eq!(crate::view::empty_trash_question(3), "Permanently erase 3 items?");
    assert_eq!(trash_total_bytes(), 3);
    assert_eq!(crate::view::trash_size_line(trash_total_bytes()), "Total size: 3 B");
    // Cancel erases nothing
    assert!(w.click(&Act::TrashEmptyCancel));
    assert_eq!(FileModel::trash_item_count(), 3);
    assert!(w.click(&Act::TrashEmpty));
    assert!(w.click(&Act::TrashEmptyConfirm));
    let base = trash_dir_of(t.path());
    assert_eq!(count(&base.join("files")), 0, "files/ is empty");
    assert_eq!(count(&base.join("info")), 0, "info/ is empty");
    assert!(w.model.in_trash() && w.model.entries().is_empty());
}
