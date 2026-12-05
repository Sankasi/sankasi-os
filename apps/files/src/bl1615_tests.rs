//! BL1615: versions and snapshots against a fake snapshot directory.
use crate::ops::ConflictChoice;
use crate::versions::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

fn set_mtime(p: &Path, secs: u64) {
    fs::File::options().write(true).open(p).unwrap().set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(secs))).unwrap();
}

/// A volume with data/doc.txt and three snapshots (btrfs snapper layout) holding earlier contents.
fn volume() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().to_path_buf();
    fs::create_dir_all(root.join("data")).unwrap();
    let file = root.join("data/doc.txt");
    fs::write(&file, "current version, the longest of all of them\nline two\n").unwrap();
    set_mtime(&file, 1_800_000_000);
    for (n, (text, mt)) in [("first draft", 1_700_000_000u64), ("second draft, a bit more", 1_750_000_000), ("third draft with some more words", 1_790_000_000)].into_iter().enumerate() {
        let d = root.join(format!(".snapshots/{}/snapshot/data", n + 1));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("doc.txt"), text).unwrap();
        set_mtime(&d.join("doc.txt"), mt);
    }
    (t, root, file)
}

#[test]
fn a_fake_snapshot_directory_lists_three_versions_newest_first() {
    let (_t, root, file) = volume();
    let list = list_versions(&file, &root, None);
    assert_eq!(list.versions.len(), 3);
    assert_eq!(list.versions.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), ["Snapshot 3", "Snapshot 2", "Snapshot 1"]);
    assert!(list.versions.iter().all(|v| v.source == Source::LocalSnapshot));
    assert_eq!(list.versions[2].size, "first draft".len() as u64);
    assert_eq!(list.message(), "3 versions available");
    assert!(list.can_restore());
    assert_eq!(snapshots(&root).len(), 3);
    // a ZFS-style layout is read too
    let z = root.join(".zfs/snapshot/daily-1/data");
    fs::create_dir_all(&z).unwrap();
    fs::write(z.join("doc.txt"), "zfs copy").unwrap();
    assert_eq!(list_versions(&file, &root, None).versions.len(), 4);
}

#[test]
fn versions_compare_by_name_size_time_checksum_and_preview() {
    let (_t, root, file) = volume();
    let list = list_versions(&file, &root, None);
    let c = compare(&file, &list.versions[2]).unwrap(); // Snapshot 1
    assert!(c.same_name);
    assert_eq!(c.size_delta, "first draft".len() as i64 - fs::metadata(&file).unwrap().len() as i64);
    assert_eq!(c.modified_delta_secs, 1_700_000_000 - 1_800_000_000);
    assert!(!c.same_checksum);
    assert_eq!(c.preview.as_deref(), Some("first draft"));
    // an identical copy has the same checksum
    fs::write(root.join(".snapshots/3/snapshot/data/doc.txt"), fs::read(&file).unwrap()).unwrap();
    let same = compare(&file, &list_versions(&file, &root, None).versions.iter().find(|v| v.label == "Snapshot 3").unwrap().clone()).unwrap();
    assert!(same.same_checksum);
}

#[test]
fn restoring_to_an_existing_name_opens_the_collision_preview_before_writing_anything() {
    let (_t, root, file) = volume();
    let list = list_versions(&file, &root, None);
    let dest_dir = file.parent().unwrap();
    let plan = plan_restore(&list, 2, dest_dir).unwrap(); // Snapshot 1
    let col = plan.collision.clone().expect("doc.txt already exists");
    assert_eq!(col.existing, file);
    assert_eq!(col.incoming_size, "first draft".len() as u64);
    assert!(col.existing_size > col.incoming_size);
    assert!(col.choices.contains(&ConflictChoice::KeepBoth) && col.choices.contains(&ConflictChoice::Replace));
    assert!(plan.destination_text().contains("into") && plan.destination_text().contains("already there"));
    let before = fs::read(&file).unwrap();
    assert_eq!(restore(&plan, None), Err(RestoreError::NeedsDecision(col)));
    assert_eq!(fs::read(&file).unwrap(), before, "nothing was written");
    // Skip leaves it alone
    restore(&plan, Some(ConflictChoice::Skip)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), before);
    // Keep both restores next to it with a stable suffix
    let kept = restore(&plan, Some(ConflictChoice::KeepBoth)).unwrap();
    assert_eq!(kept.file_name().unwrap(), "doc (2).txt");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "first draft");
    assert_eq!(fs::read(&file).unwrap(), before);
    // Replace overwrites, and the snapshot itself is untouched
    restore(&plan, Some(ConflictChoice::Replace)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "first draft");
    assert!(root.join(".snapshots/1/snapshot/data/doc.txt").exists());
}

#[test]
fn restoring_into_another_folder_has_no_collision() {
    let (t, root, file) = volume();
    let list = list_versions(&file, &root, None);
    let out = t.path().join("restored");
    fs::create_dir(&out).unwrap();
    let plan = plan_restore(&list, 0, &out).unwrap();
    assert!(plan.collision.is_none());
    let p = restore(&plan, None).unwrap();
    assert_eq!(p, out.join("doc.txt"));
    assert_eq!(fs::read_to_string(p).unwrap(), "third draft with some more words");
}

#[test]
fn a_volume_without_snapshots_says_no_versions_available_and_never_offers_restore() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("plain.txt");
    fs::write(&f, "x").unwrap();
    let list = list_versions(&f, t.path(), None);
    assert!(list.versions.is_empty());
    assert_eq!(list.message(), "no versions available");
    assert!(!list.can_restore());
    assert_eq!(plan_restore(&list, 0, t.path()).unwrap_err(), RestoreError::NoVersions);
    let notes = volume_notes(t.path(), 1000);
    assert!(notes[0].contains("cannot be undone"), "{notes:?}");
    assert!(notes[1].contains("not supported"), "{notes:?}");
}

struct Cloud {
    supported: bool,
    file: PathBuf,
}
impl VersionProvider for Cloud {
    fn supports_versions(&self) -> bool {
        self.supported
    }
    fn versions(&self, _p: &Path) -> Vec<Version> {
        vec![Version { source: Source::Provider, label: "Cloud revision 7".into(), path: self.file.clone(), size: 3, modified: UNIX_EPOCH + Duration::from_secs(1_760_000_000) }]
    }
}

#[test]
fn provider_versions_are_offered_only_when_the_provider_supports_them() {
    let (_t, root, file) = volume();
    let no = Cloud { supported: false, file: file.clone() };
    assert_eq!(list_versions(&file, &root, Some(&no)).versions.len(), 3, "an unsupported provider is not even asked");
    let yes = Cloud { supported: true, file: file.clone() };
    let l = list_versions(&file, &root, Some(&yes));
    assert_eq!(l.versions.len(), 4);
    assert!(l.versions.iter().any(|v| v.source == Source::Provider && v.label == "Cloud revision 7"));
}

#[test]
fn retention_and_volume_trash_support_are_shown() {
    let (_t, root, _f) = volume();
    let notes = volume_notes(&root, 1000);
    assert_eq!(notes[0], "Retention: 3 snapshots kept on this volume (oldest: 1).");
    assert!(notes[1].contains("not supported"));
    fs::create_dir(root.join(".Trash-1000")).unwrap();
    assert!(matches!(trash_support(&root, 1000), TrashSupport::Volume(_)));
    assert!(volume_notes(&root, 1000)[1].contains("its own Trash"));
}
