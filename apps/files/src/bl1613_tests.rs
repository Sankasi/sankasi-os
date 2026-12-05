//! BL1613: conflict policy on real temp directories.
use crate::ops::*;
use std::fs;
use std::path::Path;

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

#[test]
fn keep_both_gives_stable_suffixes_two_then_three_for_five_collisions() {
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("report.txt");
    fs::write(&dest, "x").unwrap();
    let mut b = ConflictBatch::new();
    b.apply_to_all(ConflictChoice::KeepBoth);
    let mut names = Vec::new();
    for _ in 0..5 {
        match b.decide(&dest, false, false, &exists).unwrap() {
            Resolution::KeepBoth(p) => names.push(p.file_name().unwrap().to_string_lossy().to_string()),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(names, ["report (2).txt", "report (3).txt", "report (4).txt", "report (5).txt", "report (6).txt"]);
    // deterministic: a fresh batch over the same directory gives the same first answer
    let mut again = ConflictBatch::new();
    assert_eq!(again.resolve(&dest, ConflictChoice::KeepBoth, false, false, &exists), Resolution::KeepBoth(d.path().join("report (2).txt")));
    // names already on disk are skipped over
    fs::write(d.path().join("report (2).txt"), "y").unwrap();
    let mut third = ConflictBatch::new();
    assert_eq!(third.resolve(&dest, ConflictChoice::KeepBoth, false, false, &exists), Resolution::KeepBoth(d.path().join("report (3).txt")));
    // no extension
    let bare = d.path().join("notes");
    fs::write(&bare, "x").unwrap();
    assert_eq!(keep_both_path(&bare, &exists), d.path().join("notes (2)"));
}

#[test]
fn a_batch_policy_covers_the_rest_of_that_batch_and_the_next_batch_asks_again() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a.txt");
    let b = d.path().join("b.txt");
    let mut batch = ConflictBatch::new();
    assert_eq!(batch.choice_for(&a), None, "first collision asks");
    batch.apply_to_all(ConflictChoice::Skip);
    assert_eq!(batch.decide(&a, false, false, &exists), Some(Resolution::Skip));
    assert_eq!(batch.decide(&b, false, false, &exists), Some(Resolution::Skip));
    let next = ConflictBatch::new();
    assert_eq!(next.choice_for(&a), None, "the next batch must ask again, never forever");
}

#[test]
fn a_per_file_override_wins_over_the_batch_policy() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
    fs::write(&a, "1").unwrap();
    let mut batch = ConflictBatch::new();
    batch.apply_to_all(ConflictChoice::Skip);
    batch.override_for(&a, ConflictChoice::Replace);
    assert_eq!(batch.decide(&a, false, false, &exists), Some(Resolution::Replace));
    assert_eq!(batch.decide(&b, false, false, &exists), Some(Resolution::Skip));
    assert_eq!(batch.review_summary(), "1 skipped, 1 replaced.");
}

#[test]
fn compare_is_never_remembered_and_merge_is_only_for_folders() {
    assert!(!ConflictChoice::Compare.is_final());
    let mut b = ConflictBatch::new();
    b.apply_to_all(ConflictChoice::Compare);
    assert_eq!(b.choice_for(Path::new("/x")), None);
    assert!(!ConflictChoice::offered(false, false).contains(&ConflictChoice::Merge));
    assert!(!ConflictChoice::offered(true, false).contains(&ConflictChoice::Merge));
    assert!(ConflictChoice::offered(true, true).contains(&ConflictChoice::Merge));
    // Merge asked for on files degrades to Skip, never an overwrite
    assert_eq!(b.resolve(Path::new("/x"), ConflictChoice::Merge, false, false, &exists), Resolution::Skip);
    assert_eq!(b.resolve(Path::new("/x"), ConflictChoice::Merge, true, true, &exists), Resolution::Merge);
}

#[test]
fn replace_is_never_called_recoverable_without_a_snapshot_or_version() {
    let none = replace_note(false);
    assert!(none.contains("cannot be undone") && !none.contains("restored"));
    assert!(replace_note(true).contains("restored"));
}

#[test]
fn a_file_operation_uses_the_batch_and_never_overwrites_silently() {
    let d = tempfile::tempdir().unwrap();
    let (src, dst) = (d.path().join("src"), d.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let names = ["a.txt", "b.txt", "c.txt"];
    for n in names {
        fs::write(src.join(n), format!("new {n}")).unwrap();
        fs::write(dst.join(n), format!("old {n}")).unwrap();
    }
    let mut op = FileOperation::new(OpKind::Copy, names.iter().map(|n| src.join(n)).collect(), dst.clone(), ConflictPolicy::Ask);
    op.batch.apply_to_all(ConflictChoice::KeepBoth);
    op.batch.override_for(&dst.join("b.txt"), ConflictChoice::Skip);
    op.batch.override_for(&dst.join("c.txt"), ConflictChoice::Replace);
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "old a.txt");
    assert_eq!(fs::read_to_string(dst.join("a (2).txt")).unwrap(), "new a.txt");
    assert_eq!(fs::read_to_string(dst.join("b.txt")).unwrap(), "old b.txt");
    assert_eq!(fs::read_to_string(dst.join("c.txt")).unwrap(), "new c.txt");
    assert_eq!(op.batch.review_summary(), "1 kept both, 1 skipped, 1 replaced.");
    // with no remembered answer nothing is overwritten
    let mut ask = FileOperation::new(OpKind::Copy, vec![src.join("a.txt")], dst.clone(), ConflictPolicy::Ask);
    ask.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "old a.txt");
    assert_eq!(ask.report.failed.len(), 1);
}
