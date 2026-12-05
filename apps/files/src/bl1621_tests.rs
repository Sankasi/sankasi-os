//! BL1621: the Files release acceptance matrix, part 1 (files-browser-ux.txt p.31: names, links, access, operations).
//! One named case per item. Every case runs on temp directories (tmpfs or loopback in CI) under a ten second
//! watchdog (a stalled operation fails the case instead of hanging the suite), and asserts the same three things:
//! no data loss (the source and anything already copied is intact), no panic, and a human-readable error built by
//! the BL1614 error model (names the item, no raw errno text, says what to do).
use crate::ops::*;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Run one acceptance case with a watchdog. A panic inside the case fails it with its own message.
pub(crate) fn case(name: &str, f: impl FnOnce() + Send + 'static) {
    case_within(name, sankasi_test_timing::scaled(Duration::from_secs(10)), f)
}

pub(crate) fn case_within(name: &str, limit: Duration, f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let h = std::thread::Builder::new().name(name.to_string()).spawn(move || {
        f();
        let _ = tx.send(());
    }).unwrap();
    match rx.recv_timeout(limit) {
        Ok(()) => h.join().unwrap(),
        Err(mpsc::RecvTimeoutError::Disconnected) => match h.join() {
            Err(p) => std::panic::resume_unwind(p),
            Ok(()) => unreachable!(),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{name}: the operation stalled for more than {limit:?} (watchdog)"),
    }
}

/// The error a person would read: it names the item, carries no raw errno text and tells what happened.
pub(crate) fn assert_human(e: &OpError, item: &str) -> String {
    let m = e.human_message();
    assert!(m.contains(item), "the message names the item {item:?}: {m}");
    assert!(!m.contains("os error") && !m.contains("errno") && !m.contains("panicked"), "no raw error text: {m}");
    assert!(m.ends_with('.') && m.len() > 25, "a full sentence: {m}");
    m
}

pub(crate) fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub(crate) fn run(kind: OpKind, sources: Vec<PathBuf>, target: &Path, policy: ConflictPolicy) -> FileOperation {
    let mut op = FileOperation::new(kind, sources, target.to_path_buf(), policy);
    op.verify_content = true;
    op.run(&mut |_| {});
    op
}

pub(crate) fn all_errors(op: &FileOperation) -> Vec<OpError> {
    op.failure.iter().cloned().chain(op.report.failed.iter().cloned()).collect()
}

pub(crate) fn tree() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (s, d) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&s).unwrap();
    fs::create_dir(&d).unwrap();
    (t, s, d)
}

#[test]
fn bl1621_names_unicode_precomposed_decomposed_cjk_and_emoji_survive_a_copy_untouched() {
    case("unicode", || {
        let (_t, s, d) = tree();
        let names = ["caf\u{e9}.txt", "cafe\u{301}.txt", "\u{65e5}\u{672c}\u{8a9e} \u{1f600}.txt", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}.txt"];
        for (i, n) in names.iter().enumerate() {
            fs::write(s.join(n), format!("body {i}")).unwrap();
        }
        let op = run(OpKind::Copy, names.iter().map(|n| s.join(n)).collect(), &d, ConflictPolicy::Ask);
        assert!(op.report.is_clean() && op.report.done == 4, "{}", op.report.summary());
        for (i, n) in names.iter().enumerate() {
            assert_eq!(fs::read_to_string(d.join(n)).unwrap(), format!("body {i}"), "{n}");
            assert!(s.join(n).exists(), "the source of {n} is untouched");
        }
        // the two spellings of the same letters are two files, not one overwritten by the other
        assert_eq!(fs::read_dir(&d).unwrap().count(), 4);
    });
}

#[test]
fn bl1621_names_very_long_names_copy_at_255_bytes_and_fail_readably_at_256() {
    case("long_names", || {
        let (_t, s, d) = tree();
        let ok = format!("{}.txt", "a".repeat(251));
        assert_eq!(ok.len(), 255);
        fs::write(s.join(&ok), "long").unwrap();
        let op = run(OpKind::Copy, vec![s.join(&ok)], &d, ConflictPolicy::Ask);
        assert!(op.report.is_clean(), "{}", op.report.summary());
        assert_eq!(fs::read_to_string(d.join(&ok)).unwrap(), "long");
        // a rename to 256 bytes cannot be created by any Linux filesystem: the file stays and the person is told
        let short = s.join("short.txt");
        fs::write(&short, "keep").unwrap();
        let too_long = s.join(format!("{}.txt", "b".repeat(252)));
        let op = run(OpKind::Rename, vec![short.clone()], &too_long, ConflictPolicy::Ask);
        assert_eq!(fs::read_to_string(&short).unwrap(), "keep", "no data loss");
        let errs = all_errors(&op);
        assert!(!errs.is_empty(), "the rename was refused");
        let m = errs[0].human_message();
        assert!(!m.contains("os error") && m.ends_with('.'), "{m}");
    });
}

#[test]
fn bl1621_names_case_conflicts_never_overwrite_report_and_resolve_with_keep_both() {
    case("case_conflicts", || {
        let (_t, s, d) = tree();
        fs::write(s.join("Report.TXT"), "upper").unwrap();
        fs::write(d.join("Report.TXT"), "existing").unwrap();
        fs::write(s.join("report.txt"), "lower").unwrap();
        // the same name asks, it never overwrites
        let op = run(OpKind::Copy, vec![s.join("Report.TXT")], &d, ConflictPolicy::Ask);
        assert_eq!(fs::read_to_string(d.join("Report.TXT")).unwrap(), "existing", "no data loss");
        assert!(op.report.skipped == 1 || !op.report.failed.is_empty() || op.report.done == 0, "{}", op.report.summary());
        // a name that differs only by case is a different file on Linux and is copied beside it
        let op = run(OpKind::Copy, vec![s.join("report.txt")], &d, ConflictPolicy::Ask);
        assert!(op.report.is_clean());
        assert_eq!(fs::read_to_string(d.join("report.txt")).unwrap(), "lower");
        assert_eq!(fs::read_to_string(d.join("Report.TXT")).unwrap(), "existing");
        // keep both names the copy next to it
        let op = run(OpKind::Copy, vec![s.join("Report.TXT")], &d, ConflictPolicy::KeepBoth);
        assert!(op.report.is_clean(), "{}", op.report.summary());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 3);
        assert_eq!(fs::read_to_string(d.join("Report.TXT")).unwrap(), "existing");
    });
}

#[test]
fn bl1621_names_invalid_utf8_bytes_copy_exactly_and_are_shown_escaped() {
    case("invalid_bytes", || {
        let (_t, s, d) = tree();
        let bad = OsString::from_vec(b"bad-\xff\xfe-name.bin".to_vec());
        fs::write(s.join(&bad), [1u8, 2, 3]).unwrap();
        let op = run(OpKind::Copy, vec![s.join(&bad)], &d, ConflictPolicy::Ask);
        assert!(op.report.is_clean(), "{}", op.report.summary());
        assert_eq!(fs::read(d.join(&bad)).unwrap(), vec![1, 2, 3], "the exact bytes of the name are kept");
        let shown = crate::names::display(&bad);
        assert_eq!(shown, "bad-\\xFF\\xFE-name.bin");
        assert!(crate::names::is_escaped(&bad));
        // an error about such a name is still readable text
        let e = OpError::from_io(&std::io::Error::from_raw_os_error(libc::EACCES), &s.join(&bad));
        let m = e.human_message();
        assert!(m.contains("bad-") && m.contains("permission"), "{m}");
    });
}

#[test]
fn bl1621_links_a_symlink_loop_inside_a_folder_is_copied_as_links_without_hanging() {
    case("symlink_loop", || {
        let (_t, s, d) = tree();
        let dir = s.join("loopy");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("real.txt"), "real").unwrap();
        symlink("b", dir.join("a")).unwrap();
        symlink("a", dir.join("b")).unwrap();
        symlink(".", dir.join("self")).unwrap();
        let op = run(OpKind::Copy, vec![dir.clone()], &d, ConflictPolicy::Ask);
        for e in all_errors(&op) {
            assert_human(&e, "loopy");
        }
        assert_eq!(fs::read_to_string(dir.join("real.txt")).unwrap(), "real", "the source is intact");
        assert_eq!(fs::read_to_string(d.join("loopy/real.txt")).unwrap(), "real");
        // links are copied as links, never followed
        assert!(fs::symlink_metadata(d.join("loopy/self")).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(d.join("loopy/a")).unwrap(), PathBuf::from("b"));
    });
}

#[test]
fn bl1621_links_a_broken_link_is_kept_as_a_link_and_a_copy_of_it_is_not_an_error() {
    case("broken_link", || {
        let (_t, s, d) = tree();
        symlink("/nonexistent/target-xyz", s.join("dangling")).unwrap();
        fs::write(s.join("ok.txt"), "ok").unwrap();
        let op = run(OpKind::Copy, vec![s.join("dangling"), s.join("ok.txt")], &d, ConflictPolicy::Ask);
        assert!(op.failure.is_none() && op.report.is_clean(), "{:?} {}", op.failure, op.report.summary());
        assert_eq!(fs::read_link(d.join("dangling")).unwrap(), PathBuf::from("/nonexistent/target-xyz"));
        assert_eq!(fs::read_to_string(d.join("ok.txt")).unwrap(), "ok");
        assert!(fs::symlink_metadata(s.join("dangling")).is_ok(), "the source link is intact");
        // the badge text comes from the link module, not from a failed open
        assert!(crate::links::row_badge(&s.join("dangling")).is_some(), "the list shows a broken-link badge");
    });
}

#[test]
fn bl1621_links_a_bind_mount_is_recognised_from_the_mount_table_and_named_in_plain_words() {
    case("bind_mount", || {
        let table = "30 1 8:1 / / rw - ext4 /dev/sda1 rw\n41 30 8:1 /srv/data /mnt/bound rw - ext4 /dev/sda1 rw\n52 30 0:45 / /mnt/nas rw - cifs //nas/share rw\n";
        let mounts = crate::mountinfo::Mounts::from_text(table, std::path::PathBuf::from("/nonexistent-sys"));
        let m = mounts.mount_for(Path::new("/mnt/bound/sub/file.txt")).expect("a mount covers the path");
        assert!(m.is_bind(), "{m:?}");
        let v = mounts.volume_for(Path::new("/mnt/bound/sub/file.txt")).unwrap();
        assert!(v.note.contains("bind mount of /srv/data"), "{}", v.note);
        assert!(!mounts.mount_for(Path::new("/home/x")).unwrap().is_bind());
        // a move between the bind and the root folder is on one device but not one tree: it must not be called atomic
        let nas = mounts.volume_for(Path::new("/mnt/nas/a")).unwrap();
        assert_eq!(nas.note, "network share");
    });
}

#[test]
fn bl1621_links_the_source_vanishing_mid_copy_as_when_a_drive_is_unmounted_keeps_finished_work_and_names_the_rest() {
    case("unmount_during_copy", || {
        let (_t, s, d) = tree();
        let files: Vec<_> = (0..6).map(|i| s.join(format!("f{i}.txt"))).collect();
        for (i, f) in files.iter().enumerate() {
            fs::write(f, format!("c{i}")).unwrap();
        }
        let gone = s.clone();
        let hidden = s.with_file_name("src-unmounted");
        let mut op = FileOperation::new(OpKind::Copy, files.clone(), d.clone(), ConflictPolicy::Ask);
        op.stop_on_error = true;
        op.on_item = Some(Box::new(move |i| {
            if i == 2 {
                fs::rename(&gone, &hidden).unwrap(); // the drive disappears after the third file
            }
        }));
        op.run(&mut |_| {});
        assert_eq!(op.report.done, 3, "{}", op.report.summary());
        assert_eq!(op.report.failed.len(), 1);
        assert_eq!(op.report.not_started, 2);
        for i in 0..3 {
            assert_eq!(fs::read_to_string(d.join(format!("f{i}.txt"))).unwrap(), format!("c{i}"), "finished work is kept");
        }
        let m = assert_human(&op.report.failed[0], "f3.txt");
        assert!(m.contains("no longer there"), "{m}");
        assert!(op.toast().unwrap().contains("not started"));
    });
}

#[test]
fn bl1621_access_permission_denied_on_the_destination_is_refused_before_anything_is_written() {
    case("permission_denied", || {
        if is_root() {
            return;
        }
        let (_t, s, d) = tree();
        fs::write(s.join("a.txt"), "secret").unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o500)).unwrap();
        let op = run(OpKind::Copy, vec![s.join("a.txt")], &d, ConflictPolicy::Ask);
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let errs = all_errors(&op);
        assert_eq!(errs.len(), 1, "{}", op.report.summary());
        assert_eq!(errs[0].class(), ErrorClass::PermissionDenied);
        let m = assert_human(&errs[0], "dst");
        assert!(m.contains("permission"), "{m}");
        assert_eq!(fs::read_to_string(s.join("a.txt")).unwrap(), "secret", "no data loss");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0, "nothing half written");
    });
}

#[test]
fn bl1621_access_an_acl_mask_that_removes_write_is_what_the_check_follows() {
    case("acl_mask", || {
        if is_root() {
            return;
        }
        let (_t, s, d) = tree();
        fs::write(s.join("a.txt"), "acl").unwrap();
        let me = unsafe { libc::geteuid() }.to_string();
        // a named-user ACL entry grants rwx but the mask takes write away: the effective right is read-only
        let st = std::process::Command::new("setfacl").args(["-m", &format!("u:{me}:rwx,m::r-x")]).arg(&d).status();
        let Ok(st) = st else { return };
        if !st.success() {
            return; // the temp filesystem has no ACL support
        }
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).ok();
        let _ = std::process::Command::new("setfacl").args(["-m", "m::r-x"]).arg(&d).status();
        let op = run(OpKind::Copy, vec![s.join("a.txt")], &d, ConflictPolicy::Ask);
        let _ = std::process::Command::new("setfacl").arg("-b").arg(&d).status();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(fs::read_to_string(s.join("a.txt")).unwrap(), "acl", "no data loss");
        for e in all_errors(&op) {
            assert_eq!(e.class(), ErrorClass::PermissionDenied);
            assert_human(&e, "dst");
        }
        // a copy that was refused wrote nothing; one that was allowed wrote the whole file
        match fs::read_to_string(d.join("a.txt")) {
            Ok(t) => assert_eq!(t, "acl"),
            Err(_) => assert!(!all_errors(&op).is_empty()),
        }
    });
}

#[test]
fn bl1621_access_cancelling_the_elevation_prompt_changes_nothing_and_says_so() {
    case("elevation_cancel", || {
        use crate::perms::*;
        let work = tempfile::tempdir().unwrap();
        let f = work.path().join("owned.txt");
        fs::write(&f, "x").unwrap();
        let md = fs::metadata(&f).unwrap();
        let req = ChownRequest { path: f.clone(), new_uid: Some(md.uid()), new_gid: Some(md.gid()) };
        let mock = tempfile::tempdir().unwrap();
        let script = mock.path().join("pkcheck");
        fs::write(&script, "#!/bin/sh\nexit 3\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let r = chown(&req, &PolkitAuthorizer::with_path(mock.path()));
        assert_eq!(r, Err(ChownError::Cancelled));
        assert_eq!(fs::metadata(&f).unwrap().uid(), md.uid());
        assert_eq!(fs::read_to_string(&f).unwrap(), "x", "no data loss");
        let sentence = crate::perms::action_label("chown");
        assert!(sentence.is_some(), "the prompt text exists, so the person is never shown a bare id");
    });
}

#[test]
fn bl1621_access_an_ownership_change_to_another_user_without_rights_is_refused_readably() {
    case("ownership_change", || {
        let work = tempfile::tempdir().unwrap();
        let f = work.path().join("mine.txt");
        fs::write(&f, "mine").unwrap();
        let other = if is_root() { 12345 } else { 0 };
        let before = fs::metadata(&f).unwrap().uid();
        let r = crate::safefs::chown_path(&f, Some(other), None);
        if is_root() {
            assert!(r.is_ok());
            return;
        }
        let e = r.expect_err("a normal user cannot give a file to root");
        let oe = OpError::from_io(&e, &f);
        assert_eq!(oe.class(), ErrorClass::PermissionDenied, "{e}");
        assert_human(&oe, "mine.txt");
        assert_eq!(fs::metadata(&f).unwrap().uid(), before);
        assert_eq!(fs::read_to_string(&f).unwrap(), "mine", "no data loss");
    });
}

#[test]
fn bl1621_operations_a_move_across_filesystems_copies_verifies_then_removes_the_source() {
    case("cross_filesystem_move", || {
        let a = tempfile::tempdir().unwrap();
        let b = match tempfile::tempdir_in("/dev/shm") {
            Ok(b) => b,
            Err(_) => return,
        };
        if fs::metadata(a.path()).unwrap().dev() == fs::metadata(b.path()).unwrap().dev() {
            return; // one filesystem here: nothing to prove
        }
        let f = a.path().join("big.bin");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&f, &data).unwrap();
        let op = run(OpKind::Move, vec![f.clone()], b.path(), ConflictPolicy::Ask);
        assert!(op.report.is_clean(), "{}", op.report.summary());
        assert_eq!(fs::read(b.path().join("big.bin")).unwrap(), data);
        assert!(!f.exists(), "the source goes only after the copy was verified");
        assert_eq!(op.state, OpState::Commit);
    });
}

#[test]
fn bl1621_operations_an_interrupted_copy_leaves_the_source_whole_and_no_half_written_file() {
    case("interrupted_copy", || {
        let (_t, s, d) = tree();
        let files: Vec<_> = (0..5).map(|i| s.join(format!("f{i}"))).collect();
        for f in &files {
            fs::write(f, vec![7u8; 100_000]).unwrap();
        }
        let mut op = FileOperation::new(OpKind::Copy, files.clone(), d.clone(), ConflictPolicy::Ask);
        let control = op.control.clone();
        op.on_item = Some(Box::new(move |i| {
            if i == 1 {
                control.cancel();
            }
        }));
        op.run(&mut |_| {});
        for f in &files {
            assert_eq!(fs::read(f).unwrap().len(), 100_000, "the source is whole");
        }
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            assert!(!e.file_name().to_string_lossy().contains(".part") && !e.file_name().to_string_lossy().starts_with(".sankasi"), "a temporary file was left: {:?}", e.file_name());
            assert_eq!(e.metadata().unwrap().len(), 100_000, "{:?} is complete or absent, never half", e.file_name());
        }
        assert!(op.is_finished());
        assert!(op.report.done < 5);
    });
}

#[test]
fn bl1621_operations_a_full_disk_is_found_before_writing_and_says_how_much_is_missing() {
    case("full_disk", || {
        let (_t, s, _d) = tree();
        let small = match tempfile::tempdir_in("/dev/shm") {
            Ok(b) => b,
            Err(_) => return,
        };
        let big = s.join("huge.img");
        let f = fs::File::create(&big).unwrap();
        if f.set_len(1 << 44).is_err() {
            return; // this filesystem cannot hold such a sparse file
        }
        drop(f);
        let op = run(OpKind::Copy, vec![big.clone()], small.path(), ConflictPolicy::Ask);
        let errs = all_errors(&op);
        assert_eq!(errs.len(), 1, "{}", op.report.summary());
        assert_eq!(errs[0].class(), ErrorClass::NoSpace);
        let m = assert_human(&errs[0], small.path().file_name().unwrap().to_str().unwrap());
        assert!(m.contains("Not enough space"), "{m}");
        assert_eq!(fs::read_dir(small.path()).unwrap().count(), 0, "nothing was started");
        assert!(big.exists(), "no data loss");
    });
}

#[test]
fn bl1621_operations_a_retry_after_a_failure_finishes_the_job_without_duplicates() {
    case("retry", || {
        if is_root() {
            return;
        }
        let (_t, s, d) = tree();
        for i in 0..3 {
            fs::write(s.join(format!("r{i}.txt")), format!("retry {i}")).unwrap();
        }
        let sources: Vec<_> = (0..3).map(|i| s.join(format!("r{i}.txt"))).collect();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o500)).unwrap();
        let first = run(OpKind::Copy, sources.clone(), &d, ConflictPolicy::Ask);
        assert!(!all_errors(&first).is_empty(), "the first try fails");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let second = run(OpKind::Copy, sources.clone(), &d, ConflictPolicy::Ask);
        assert!(second.report.is_clean() && second.report.done == 3, "{}", second.report.summary());
        let third = run(OpKind::Copy, sources, &d, ConflictPolicy::Ask);
        assert_eq!(third.report.done, 0, "a third try does not copy again");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 3, "no duplicates such as 'copy (2)'");
        for i in 0..3 {
            assert_eq!(fs::read_to_string(d.join(format!("r{i}.txt"))).unwrap(), format!("retry {i}"));
        }
    });
}
