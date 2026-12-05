//! BL1612: the review dialog before commit.
use crate::dialogs::ReviewDialog;
use crate::ops::*;
use std::fs;

const GB17: u64 = 1_825_361_101; // 1.7 GB as the app prints it

#[test]
fn the_review_for_three_files_to_a_usb_drive_shows_the_summary_and_a_width_in_range() {
    let d = ReviewDialog::with_numbers(OpKind::Copy, 3, GB17, "Documents", "USB Drive", Some(10 * 1024 * 1024 * 1024));
    assert_eq!(d.title(), "Review copy operation");
    assert_eq!(d.summary(), "3 files / 1.7 GB from Documents to USB Drive");
    assert!((460..=560).contains(&d.width()));
    assert!(d.start_enabled());
    assert!(d.verify_after, "checksum verify is on by default");
    let lines = d.lines();
    assert_eq!(lines[1], "3 files / 1.7 GB from Documents to USB Drive");
    assert!(lines.iter().any(|l| l.contains("Verify checksum after transfer") && l.starts_with("[x]")));
    assert!(lines.last().unwrap().contains("Cancel") && lines.last().unwrap().contains("Start copying"));
    let first_check = lines.iter().position(|l| l.contains("Free space")).unwrap();
    let verify = lines.iter().position(|l| l.contains("Verify checksum")).unwrap();
    assert!(first_check < verify, "validation comes first");
}

#[test]
fn not_enough_free_space_shows_the_error_and_disables_start() {
    let d = ReviewDialog::with_numbers(OpKind::Copy, 3, GB17, "Documents", "USB Drive", Some(1024 * 1024 * 1024));
    assert!(!d.start_enabled());
    let errs = d.errors();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0], "Not enough space on USB Drive: this needs 1.7 GB and only 1.0 GB is free.");
    assert!(d.lines().iter().any(|l| l.contains("Problem") && l.contains("Not enough space")));
    assert!(d.lines().last().unwrap().contains("(unavailable)"));
    assert!(d.start().is_none(), "no operation can be created while validation fails");
}

#[test]
fn quota_and_filesystem_limits_are_checked_too() {
    let mut d = ReviewDialog::with_numbers(OpKind::Copy, 1, 5 << 30, "Docs", "FAT Stick", Some(100 << 30));
    d.max_file_size = Some(4 << 30);
    d.largest_file = 5 << 30;
    d.quota_left = Some(1 << 30);
    let e = d.errors();
    assert_eq!(e.len(), 2);
    assert!(e.iter().any(|x| x.contains("cannot hold a file larger than 4.0 GB")));
    assert!(e.iter().any(|x| x.contains("quota")));
}

#[test]
fn the_dialog_widens_to_640_when_conflicts_are_shown() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("a.txt"), "new").unwrap();
    fs::write(dst.join("a.txt"), "old").unwrap();
    let d = ReviewDialog::plan(OpKind::Copy, vec![src.join("a.txt")], dst);
    assert_eq!(d.conflicts, 1);
    assert_eq!(d.width(), 640);
    assert!(d.lines().iter().any(|l| l.contains("already exist")));
}

#[test]
fn cancel_leaves_the_filesystem_untouched_and_nothing_happens_before_start() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    for i in 0..3 {
        fs::write(src.join(format!("f{i}")), vec![7u8; 1000 * (i + 1)]).unwrap();
    }
    let snapshot = |p: &std::path::Path| {
        let mut v: Vec<_> = fs::read_dir(p).unwrap().map(|e| { let e = e.unwrap(); (e.file_name(), e.metadata().unwrap().len()) }).collect();
        v.sort();
        v
    };
    let (s0, d0) = (snapshot(&src), snapshot(&dst));
    let d = ReviewDialog::plan(OpKind::Copy, (0..3).map(|i| src.join(format!("f{i}"))).collect(), dst.clone());
    assert_eq!(d.count, 3);
    assert_eq!(d.bytes, 6000);
    assert_eq!(d.from, "src");
    assert_eq!(d.to, "dst");
    assert!(d.summary().starts_with("3 files / ") && d.summary().ends_with("from src to dst"));
    let _built = d.start().expect("a valid review builds an operation but does not run it");
    assert_eq!(snapshot(&dst), d0, "building the operation did nothing to the disk");
    d.clone().cancel();
    assert_eq!(snapshot(&dst), d0);
    assert_eq!(snapshot(&src), s0);
}

#[test]
fn start_runs_with_checksum_verify_and_catches_silent_corruption() {
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("a.bin"), vec![1u8; 4096]).unwrap();
    let d = ReviewDialog::plan(OpKind::Copy, vec![src.join("a.bin")], dst.clone());
    // same size, different bytes: only a content check can notice
    let mut op = d.start().unwrap();
    assert!(op.verify_content);
    let victim = dst.join("a.bin");
    op.on_enter = Some(Box::new(move |s| {
        if s == OpState::Verify {
            fs::write(&victim, vec![2u8; 4096]).unwrap();
        }
    }));
    op.run(&mut |_| panic!("must not commit"));
    assert_eq!(*op.history.last().unwrap(), OpState::Recover);
    assert!(!dst.join("a.bin").exists());
    // with verify off the same corruption is not noticed
    let mut off = ReviewDialog::plan(OpKind::Copy, vec![src.join("a.bin")], dst.clone());
    off.verify_after = false;
    let mut op = off.start().unwrap();
    let victim = dst.join("a.bin");
    op.on_enter = Some(Box::new(move |s| {
        if s == OpState::Verify {
            fs::write(&victim, vec![2u8; 4096]).unwrap();
        }
    }));
    op.run(&mut |_| {});
    assert_eq!(op.state, OpState::Commit);
    // an honest copy passes with verify on
    fs::remove_file(dst.join("a.bin")).unwrap();
    let mut op = d.start().unwrap();
    op.run(&mut |_| {});
    assert_eq!(op.state, OpState::Commit);
    assert!(same_content(&src.join("a.bin"), &dst.join("a.bin")).unwrap());
}
