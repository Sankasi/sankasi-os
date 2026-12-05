//! BL1610: the operation state machine on real temp directories.
use crate::ops::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

fn setup(n: usize) -> (tempfile::TempDir, Vec<PathBuf>, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    let dst = d.path().join("dst");
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let mut v = Vec::new();
    for i in 0..n {
        let p = src.join(format!("f{i}.txt"));
        fs::write(&p, format!("content {i}")).unwrap();
        v.push(p);
    }
    (d, v, dst)
}

#[test]
fn a_copy_goes_through_every_state_in_order_and_toasts_only_after_commit() {
    let (_d, srcs, dst) = setup(2);
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::Ask);
    assert_eq!(op.state, OpState::Plan);
    let toast_seen_early = Rc::new(Cell::new(false));
    let t = toast_seen_early.clone();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    op.on_enter = Some(Box::new(move |st| s.borrow_mut().push(st)));
    let indexed = Rc::new(RefCell::new(Vec::<PathBuf>::new()));
    let ix = indexed.clone();
    assert!(op.toast().is_none());
    let status = op.run(&mut |d| ix.borrow_mut().extend_from_slice(d));
    t.set(op.toast().is_none());
    assert_eq!(status, RunStatus::Finished);
    assert_eq!(op.history, vec![OpState::Plan, OpState::Validate, OpState::Execute, OpState::Verify, OpState::Commit]);
    assert_eq!(*seen.borrow(), vec![OpState::Validate, OpState::Execute, OpState::Verify, OpState::Commit]);
    assert!(dst.join("f0.txt").exists() && dst.join("f1.txt").exists());
    assert!(srcs[0].exists(), "a copy keeps its sources");
    assert_eq!(indexed.borrow().len(), 2);
    assert_eq!(op.toast().unwrap(), "Copied 2 items (18 B).".replace("18 B", &crate::view::format_size(18)));
    assert!(op.audit_id != 0 && op.bytes == 18);
}

#[test]
fn the_sixth_state_recover_is_reached_by_a_failure() {
    let (_d, srcs, dst) = setup(1);
    fs::remove_file(&srcs[0]).unwrap(); // gone before VALIDATE
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst.clone(), ConflictPolicy::Ask);
    // planning a missing source is itself a failure
    assert_eq!(op.run(&mut |_| panic!("the index must not hear about a failure")), RunStatus::Finished);
    assert_eq!(op.history, vec![OpState::Plan, OpState::Recover]);
    assert!(op.toast().is_none());
    assert!(op.recovery_message().unwrap().contains("no longer there"));
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
}

#[test]
fn illegal_transitions_are_rejected_and_leave_the_state_alone() {
    let (_d, srcs, dst) = setup(1);
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst, ConflictPolicy::Ask);
    assert_eq!(op.transition(OpState::Commit), Err(IllegalTransition { from: OpState::Plan, to: OpState::Commit }));
    assert_eq!(op.transition(OpState::Verify).unwrap_err().to, OpState::Verify);
    assert_eq!(op.transition(OpState::Plan).unwrap_err().to, OpState::Plan);
    assert_eq!(op.state, OpState::Plan);
    op.transition(OpState::Validate).unwrap();
    assert!(op.transition(OpState::Verify).is_err(), "VALIDATE cannot skip EXECUTE");
    op.transition(OpState::Execute).unwrap();
    op.transition(OpState::Verify).unwrap();
    op.transition(OpState::Commit).unwrap();
    assert!(op.transition(OpState::Execute).is_err(), "nothing goes back from COMMIT");
    assert!(op.transition(OpState::Validate).is_err());
    op.transition(OpState::Recover).unwrap();
    assert!(op.transition(OpState::Commit).is_err(), "RECOVER is final");
}

#[test]
fn a_failed_verify_never_reaches_commit_and_rolls_everything_back() {
    let (_d, srcs, dst) = setup(2);
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst.clone(), ConflictPolicy::Ask);
    let victim = dst.join("f1.txt");
    op.on_enter = Some(Box::new(move |st| {
        if st == OpState::Verify {
            fs::write(&victim, "truncated by something else!").unwrap();
        }
    }));
    op.run(&mut |_| panic!("index updated after a failed verify"));
    assert!(!op.history.contains(&OpState::Commit));
    assert_eq!(*op.history.last().unwrap(), OpState::Recover);
    assert!(op.toast().is_none(), "no success toast without verified results");
    assert!(op.recovery_message().is_some());
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0, "partial results are removed");
}

#[test]
fn the_success_toast_waits_for_the_destination_to_be_confirmed() {
    let (_d, srcs, dst) = setup(1);
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst.clone(), ConflictPolicy::Ask);
    let d2 = dst.clone();
    let exists_at_commit = Rc::new(Cell::new(false));
    let e = exists_at_commit.clone();
    op.on_enter = Some(Box::new(move |st| {
        if st == OpState::Commit {
            e.set(d2.join("f0.txt").exists());
        }
    }));
    op.run(&mut |_| {});
    assert!(exists_at_commit.get());
    assert!(op.toast().unwrap().starts_with("Copied 1 item"));
}

#[test]
fn pause_stops_between_items_and_resume_finishes_the_rest() {
    let (_d, srcs, dst) = setup(3);
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst.clone(), ConflictPolicy::Ask);
    let c = op.control.clone();
    op.on_item = Some(Box::new(move |i| {
        if i == 0 {
            c.pause();
        }
    }));
    assert_eq!(op.run(&mut |_| {}), RunStatus::Paused);
    assert_eq!(op.state, OpState::Execute);
    assert!(dst.join("f0.txt").exists() && !dst.join("f1.txt").exists());
    assert!(op.toast().is_none());
    // still paused: still nothing more
    assert_eq!(op.run(&mut |_| {}), RunStatus::Paused);
    assert!(!dst.join("f1.txt").exists());
    op.control.resume();
    assert_eq!(op.run(&mut |_| {}), RunStatus::Finished);
    assert!(dst.join("f1.txt").exists() && dst.join("f2.txt").exists());
    assert_eq!(op.state, OpState::Commit);
}

#[test]
fn cancel_recovers_and_removes_what_was_already_copied() {
    let (_d, srcs, dst) = setup(3);
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::Ask);
    let c = op.control.clone();
    op.on_item = Some(Box::new(move |i| {
        if i == 1 {
            c.cancel();
        }
    }));
    op.run(&mut |_| panic!("cancelled operations never touch the index"));
    assert_eq!(*op.history.last().unwrap(), OpState::Recover);
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
    assert!(srcs.iter().all(|s| s.exists()));
    assert_eq!(op.recovery_message().unwrap(), "Cancelled. Nothing was changed.");
}

#[test]
fn cancelling_a_move_puts_the_sources_back() {
    let (_d, srcs, dst) = setup(3);
    let mut op = FileOperation::new(OpKind::Move, srcs.clone(), dst.clone(), ConflictPolicy::Ask);
    let c = op.control.clone();
    op.on_item = Some(Box::new(move |i| {
        if i == 1 {
            c.cancel();
        }
    }));
    op.run(&mut |_| {});
    assert!(srcs.iter().all(|s| s.exists()), "every source is back");
    assert_eq!(fs::read_to_string(&srcs[0]).unwrap(), "content 0");
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
}

#[test]
fn a_completed_move_takes_the_source_and_rename_and_delete_are_tracked_too() {
    let (_d, srcs, dst) = setup(2);
    let mut mv = FileOperation::new(OpKind::Move, vec![srcs[0].clone()], dst.clone(), ConflictPolicy::Ask);
    mv.run(&mut |_| {});
    assert!(!srcs[0].exists() && dst.join("f0.txt").exists());
    assert_eq!(mv.toast().unwrap().split(' ').next(), Some("Moved"));

    let new_name = dst.join("renamed.txt");
    let mut rn = FileOperation::new(OpKind::Rename, vec![dst.join("f0.txt")], new_name.clone(), ConflictPolicy::Ask);
    rn.run(&mut |_| {});
    assert!(new_name.exists() && !dst.join("f0.txt").exists());
    assert!(rn.toast().unwrap().starts_with("Renamed"));

    let trash = _d.path().join("trash");
    fs::create_dir(&trash).unwrap();
    let mut del = FileOperation::new(OpKind::Delete, vec![srcs[1].clone()], trash.clone(), ConflictPolicy::Ask);
    del.run(&mut |_| {});
    assert!(!srcs[1].exists() && trash.join("f1.txt").exists());
    assert!(del.toast().unwrap().starts_with("Deleted"));
}

#[test]
fn folders_are_copied_whole_and_verified() {
    let (d, _s, dst) = setup(0);
    let dir = d.path().join("src").join("tree");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a"), "aa").unwrap();
    fs::write(dir.join("sub/b"), "bbb").unwrap();
    let mut op = FileOperation::new(OpKind::Import, vec![dir], dst.clone(), ConflictPolicy::Ask);
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("tree/sub/b")).unwrap(), "bbb");
    assert_eq!(op.bytes, 5);
    assert_eq!(op.state, OpState::Commit);
}

#[test]
fn ask_never_overwrites_skip_skips_keep_both_renames_and_replace_swaps_with_rollback() {
    // Ask: collision is reported, original untouched
    let (_d, srcs, dst) = setup(1);
    fs::write(dst.join("f0.txt"), "ORIGINAL").unwrap();
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::Ask);
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("f0.txt")).unwrap(), "ORIGINAL");
    assert_eq!(op.report.failed.len(), 1);
    // Skip
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::Skip);
    op.run(&mut |_| {});
    assert_eq!(op.report.skipped, 1);
    assert_eq!(fs::read_to_string(dst.join("f0.txt")).unwrap(), "ORIGINAL");
    // Keep both
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::KeepBoth);
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("f0 (2).txt")).unwrap(), "content 0");
    assert_eq!(fs::read_to_string(dst.join("f0.txt")).unwrap(), "ORIGINAL");
    // Replace, rolled back by a failed verify: the original survives
    let victim = dst.join("f0.txt");
    let mut op = FileOperation::new(OpKind::Copy, srcs.clone(), dst.clone(), ConflictPolicy::Replace);
    op.on_enter = Some(Box::new(move |st| {
        if st == OpState::Verify {
            fs::write(&victim, "corrupt corrupt corrupt").unwrap();
        }
    }));
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("f0.txt")).unwrap(), "ORIGINAL");
    assert!(fs::read_dir(&dst).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("sankasi-bak")));
    // Replace, succeeding: new content, no backup litter
    let mut op = FileOperation::new(OpKind::Copy, srcs, dst.clone(), ConflictPolicy::Replace);
    op.run(&mut |_| {});
    assert_eq!(fs::read_to_string(dst.join("f0.txt")).unwrap(), "content 0");
    assert!(fs::read_dir(&dst).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("sankasi-bak")));
}
