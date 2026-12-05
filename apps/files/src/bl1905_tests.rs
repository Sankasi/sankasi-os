//! BL1905: the duplicate finder: groups by size then SHA-256, shows each group with paths and sizes, preselects nothing,
//! and removal is the Trash with undo.
use crate::batch2_harness::*;
use std::fs;
use std::path::PathBuf;

fn tree() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(t.path().join("Trash"));
    let root = t.path().join("files");
    for d in ["a", "b", "c/sub", "d"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let same = vec![7u8; 4096];
    for p in ["a/one.bin", "b/two.bin", "c/sub/three.bin"] {
        fs::write(root.join(p), &same).unwrap();
    }
    // the same size, different bytes: never a group
    fs::write(root.join("d/x.bin"), vec![1u8; 4096]).unwrap();
    fs::write(root.join("d/y.bin"), vec![2u8; 4096]).unwrap();
    fs::write(root.join("d/unique.txt"), "only me").unwrap();
    (t, root)
}

const CTRL_ALT_D: u32 = 32;

#[test]
fn three_identical_files_make_one_group_and_the_same_size_ones_do_not() {
    let (_t, root) = tree();
    let mut cache = Default::default();
    let groups = crate::duplicates::find(&root, &mut cache);
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].files.len(), 3);
    assert_eq!(groups[0].size, 4096);
    assert_eq!(groups[0].reclaimable(), 8192);
    assert!(groups[0].files.iter().all(|f| f.file_name().unwrap().to_string_lossy().ends_with("e.bin") || f.ends_with("three.bin") || f.ends_with("two.bin") || f.ends_with("one.bin")));
    assert!(!groups[0].files.iter().any(|f| f.starts_with(root.join("d"))), "x.bin and y.bin only share a size");
    // a second look reads nothing again
    let again = crate::duplicates::find(&root, &mut cache);
    assert_eq!(again, groups);
    assert_eq!(cache.len(), 5, "only the five same-size files were ever hashed, the unique one never");
}

#[test]
fn find_duplicates_through_its_shortcut_lists_the_group_with_paths_and_sizes_and_selects_nothing() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.key(CTRL_ALT_D, true, true, false);
    assert_eq!(w.model.current_path_str(), "sankasi://duplicates");
    assert_eq!(w.model.entries().len(), 3);
    for e in w.model.entries() {
        assert!(e.name.contains("group 1 of 1") && e.name.contains("3 copies"), "{}", e.name);
        assert!(e.name.contains(root.to_str().unwrap()), "the folder is shown: {}", e.name);
        assert_eq!(e.size, 4096);
    }
    assert!(w.model.selected_entry().is_none() && w.model.selected_entries().is_empty(), "nothing is preselected");
    let note = w.model.op_notice.clone().unwrap();
    assert!(note.contains("1 group") && note.contains("8 KB") && note.contains("Nothing is selected"), "{note}");
}

#[test]
fn removing_one_copy_moves_it_to_the_trash_and_ctrl_z_brings_it_back() {
    let (t, root) = tree();
    let mut w = Win::new(&root);
    w.key(CTRL_ALT_D, true, true, false);
    let victim = w.model.entries()[1].path.clone();
    w.model.select_index(1);
    w.key(111, false, false, false); // Delete: to the Trash
    assert!(!victim.exists(), "the copy is gone from its folder");
    let in_trash = fs::read_dir(t.path().join("Trash/files")).unwrap().count();
    assert_eq!(in_trash, 1, "and is in the Trash");
    assert_eq!(w.model.entries().len(), 2, "the group is now two copies");
    w.key(44, false, true, false); // Ctrl+Z
    assert!(victim.exists(), "undo put it back");
    assert_eq!(fs::read(&victim).unwrap(), vec![7u8; 4096]);
    assert_eq!(fs::read_dir(t.path().join("Trash/files")).unwrap().count(), 0);
}

#[test]
fn no_duplicates_says_so() {
    let t = tempfile::tempdir().unwrap();
    fs::write(t.path().join("a.txt"), "a").unwrap();
    fs::write(t.path().join("b.txt"), "b").unwrap();
    let mut w = Win::new(t.path());
    w.key(CTRL_ALT_D, true, true, false);
    assert!(w.model.entries().is_empty());
    assert!(w.model.op_notice.as_deref().unwrap().starts_with("No duplicate files found"));
}

#[test]
fn it_is_a_registered_command_with_its_own_chord() {
    use crate::commands::Id;
    assert!(Id::ALL.contains(&Id::FindDuplicates));
    assert_eq!(Id::FindDuplicates.title(), "Find Duplicates");
    assert_eq!(Id::FindDuplicates.id(), "find-duplicates");
}
