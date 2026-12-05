//! BL3428: the update transaction: snapshot and journal before dpkg runs, journal cleared after a clean run, an interrupted one left for the
//! boot to roll back. The restore itself (the initramfs script on a btrfs top level) is tested in tests/bl3428_rollback.rs.
use crate::transaction::*;
use std::cell::RefCell;

#[derive(Default)]
struct FakeHost {
    btrfs: bool,
    snapshot_fails: bool,
    audit: RefCell<String>,
    configure_clears_audit: bool,
    full: bool,
    log: RefCell<Vec<String>>,
}

impl Host for FakeHost {
    fn can_snapshot(&self) -> bool {
        self.btrfs
    }
    fn snapshot(&self, id: &str) -> Result<(), String> {
        self.log.borrow_mut().push(format!("snapshot {id}"));
        if self.snapshot_fails { Err("no space".into()) } else { Ok(()) }
    }
    fn prune(&self, keep: usize) {
        self.log.borrow_mut().push(format!("prune {keep}"));
    }
    fn dpkg_audit(&self) -> Result<String, String> {
        Ok(self.audit.borrow().clone())
    }
    fn disk_nearly_full(&self) -> bool {
        self.full
    }
    fn dpkg_configure_all(&self) -> Result<(), String> {
        self.log.borrow_mut().push("configure".into());
        if self.configure_clears_audit {
            self.audit.borrow_mut().clear();
        }
        Ok(())
    }
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn begin_takes_the_snapshot_and_writes_the_journal() {
    let d = dir();
    let h = FakeHost { btrfs: true, ..Default::default() };
    let j = begin(d.path(), &h, 1000).unwrap();
    assert_eq!(j.snapshot, "pre-update-1000");
    assert!(j.audit_clean_before && !j.failed);
    assert_eq!(read_journal(d.path()), Some(j));
    // apt calls dpkg more than once in a run: the second begin keeps the first snapshot, the one from before anything changed
    let again = begin(d.path(), &h, 2000).unwrap();
    assert_eq!(again.id, "pre-update-1000");
    assert_eq!(h.log.borrow().iter().filter(|l| l.starts_with("snapshot")).count(), 1);
}

#[test]
fn without_btrfs_or_when_the_snapshot_fails_the_update_goes_on_with_a_journal_and_no_snapshot() {
    let d = dir();
    let j = begin(d.path(), &FakeHost::default(), 5).unwrap();
    assert_eq!(j.snapshot, "", "ext4: no snapshot");
    let d2 = dir();
    let j2 = begin(d2.path(), &FakeHost { btrfs: true, snapshot_fails: true, ..Default::default() }, 5).unwrap();
    assert_eq!(j2.snapshot, "", "a failed snapshot does not stop the update");
    assert!(read_journal(d2.path()).is_some());
}

#[test]
fn a_clean_run_clears_the_journal_and_prunes_old_snapshots() {
    let d = dir();
    let h = FakeHost { btrfs: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    assert_eq!(finish(d.path(), &h).unwrap(), Finished::Completed);
    assert!(read_journal(d.path()).is_none());
    assert!(h.log.borrow().contains(&format!("prune {KEEP_SNAPSHOTS}")));
    assert_eq!(finish(d.path(), &h).unwrap(), Finished::NoJournal);
}

#[test]
fn a_run_that_leaves_packages_half_configured_keeps_the_journal_marked_failed() {
    let d = dir();
    let h = FakeHost { btrfs: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    *h.audit.borrow_mut() = "The following packages are only half configured: foo\n".into();
    assert_eq!(finish(d.path(), &h).unwrap(), Finished::Kept);
    let j = read_journal(d.path()).unwrap();
    assert!(j.failed, "the next boot rolls it back");
    assert_eq!(j.snapshot, "pre-update-1", "and the snapshot is kept");
}

#[test]
fn damage_that_was_there_before_the_update_does_not_fail_it() {
    let d = dir();
    let h = FakeHost { btrfs: true, ..Default::default() };
    *h.audit.borrow_mut() = "old problem\n".into();
    begin(d.path(), &h, 1).unwrap();
    assert!(!read_journal(d.path()).unwrap().audit_clean_before);
    assert_eq!(finish(d.path(), &h).unwrap(), Finished::Completed, "not rolled back for what the update did not do");
}

#[test]
fn an_interrupted_update_without_a_snapshot_is_put_right_with_dpkg_and_noted() {
    let d = dir();
    let h = FakeHost { configure_clears_audit: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    // killed here: no finish. Half the unpack left dpkg unhappy
    *h.audit.borrow_mut() = "half installed: foo\n".into();
    let n = recover(d.path(), &h, 90).unwrap().expect("a notice");
    assert_eq!((n.reason, n.restored), (Reason::Interrupted, Restored::Dpkg));
    assert!(h.log.borrow().contains(&"configure".to_string()));
    assert!(read_journal(d.path()).is_none(), "the journal is done with");
    assert_eq!(read_notice(d.path()), Some(n));
}

#[test]
fn when_dpkg_cannot_be_put_right_the_note_says_so() {
    let d = dir();
    let h = FakeHost::default();
    begin(d.path(), &h, 1).unwrap();
    *h.audit.borrow_mut() = "still broken\n".into();
    let n = recover(d.path(), &h, 2).unwrap().unwrap();
    assert_eq!(n.restored, Restored::NeedsAttention);
    assert_eq!(n.text().0, "Update needs attention");
}

#[test]
fn recover_with_nothing_in_progress_changes_nothing_and_returns_the_notice_the_initramfs_left() {
    let d = dir();
    let h = FakeHost::default();
    assert_eq!(recover(d.path(), &h, 1).unwrap(), None);
    let left = Notice { id: "pre-update-9".into(), at: 3, reason: Reason::Failed, restored: Restored::Snapshot };
    std::fs::write(notice_path(d.path()), left.to_text()).unwrap();
    assert_eq!(recover(d.path(), &h, 4).unwrap(), Some(left));
    assert!(h.log.borrow().is_empty(), "no dpkg run");
}

#[test]
fn the_notice_explains_what_happened_and_is_shown_once() {
    let d = dir();
    let n = Notice { id: "pre-update-9".into(), at: 3, reason: Reason::Interrupted, restored: Restored::Snapshot };
    let (summary, body) = n.text();
    assert_eq!(summary, "Update rolled back");
    assert!(body.contains("interrupted") && body.contains("went back to how it was before the update"), "{body}");
    assert_eq!(Notice::from_text(&n.to_text()), Some(n.clone()));
    std::fs::write(notice_path(d.path()), n.to_text()).unwrap();
    let marker = d.path().join("shown");
    assert_eq!(unseen_notice(d.path(), &marker), Some(n.clone()));
    mark_seen(&marker, &n).unwrap();
    assert_eq!(unseen_notice(d.path(), &marker), None);
    let newer = Notice { at: 4, ..n };
    std::fs::write(notice_path(d.path()), newer.to_text()).unwrap();
    assert!(unseen_notice(d.path(), &marker).is_some(), "a later rollback is new");
}

#[test]
fn journal_round_trips_and_reads_as_key_value_lines() {
    let j = Journal { id: "pre-update-1".into(), started_at: 1, snapshot: "pre-update-1".into(), audit_clean_before: true, failed: true, reason: Some(Reason::DiskFull) };
    assert_eq!(Journal::from_text(&j.to_text()), Some(j.clone()));
    assert!(j.to_text().lines().any(|l| l == "snapshot=pre-update-1"), "the initramfs script greps this line");
}

#[test]
fn the_login_shows_the_note_once_and_again_only_if_it_could_not_be_posted() {
    let d = dir();
    let marker = d.path().join("shown");
    assert!(!show_unseen(d.path(), &marker, |_, _| panic!("nothing to say")), "no notice, no post");
    let n = Notice { id: "pre-update-9".into(), at: 3, reason: Reason::Interrupted, restored: Restored::Snapshot };
    std::fs::write(notice_path(d.path()), n.to_text()).unwrap();
    assert!(!show_unseen(d.path(), &marker, |_, _| Err("no notification service".into())));
    let mut posted = Vec::new();
    assert!(show_unseen(d.path(), &marker, |s, b| { posted.push((s.to_string(), b.to_string())); Ok(()) }), "shown at the next login");
    assert_eq!(posted, [n.text()]);
    assert!(!show_unseen(d.path(), &marker, |_, _| panic!("once")), "and not again");
}

// ---- BL3429: the disk fills during an update ----

#[test]
fn a_run_that_stops_on_a_full_disk_keeps_its_journal_with_the_disk_full_reason() {
    let d = dir();
    let h = FakeHost { btrfs: true, full: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    *h.audit.borrow_mut() = "half installed: bigpkg\n".into();
    assert_eq!(finish(d.path(), &h).unwrap(), Finished::Kept);
    let j = read_journal(d.path()).unwrap();
    assert!(j.failed);
    assert_eq!(j.reason, Some(Reason::DiskFull));
    assert_eq!(j.snapshot, "pre-update-1");
    assert!(j.to_text().lines().any(|l| l == "reason=disk_full"), "the initramfs script reads this line");
}

#[test]
fn a_run_that_fails_with_room_on_the_disk_has_no_disk_reason() {
    let d = dir();
    let h = FakeHost { btrfs: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    *h.audit.borrow_mut() = "half installed: pkg\n".into();
    finish(d.path(), &h).unwrap();
    assert_eq!(read_journal(d.path()).unwrap().reason, None);
}

#[test]
fn roll_back_marks_the_update_failed_and_without_an_update_it_says_so() {
    let d = dir();
    assert_eq!(request_rollback(d.path()), Err("There is no update to roll back.".to_string()));
    let h = FakeHost { btrfs: true, ..Default::default() };
    begin(d.path(), &h, 1).unwrap();
    assert_eq!(request_rollback(d.path()), Ok(true));
    assert!(read_journal(d.path()).unwrap().failed, "the next boot rolls back");
    let d2 = dir();
    begin(d2.path(), &FakeHost::default(), 1).unwrap();
    assert_eq!(request_rollback(d2.path()), Ok(false), "no snapshot: dpkg is what boot uses");
}

#[test]
fn df_output_is_read_for_the_percent_used_and_the_bytes_free() {
    let out = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n/dev/vda2         10000000   9900000    100000      99% /\n";
    assert_eq!(parse_df(out), Some((99, 100_000 * 1024)));
    assert_eq!(parse_df("garbage"), None);
}

#[test]
fn the_boot_notice_for_a_disk_full_rollback_says_the_disk_ran_out() {
    let n = Notice { id: "x".into(), at: 1, reason: Reason::DiskFull, restored: Restored::Snapshot };
    assert!(n.text().1.contains("ran out of disk space"), "{}", n.text().1);
}
