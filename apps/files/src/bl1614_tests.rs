//! BL1614: the error model on real errors and real temp directories.
use crate::ops::*;
use std::fs;
use std::io::Error;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn err(errno: i32) -> OpError {
    OpError::from_io(&Error::from_raw_os_error(errno), Path::new("/data/report.odt"))
}

#[test]
fn four_errno_errors_map_to_four_distinct_classes_with_distinct_human_messages() {
    let cases = [
        (libc::EACCES, ErrorClass::PermissionDenied, "do not have permission"),
        (libc::ENETUNREACH, ErrorClass::Offline, "offline"),
        (libc::EDQUOT, ErrorClass::QuotaExceeded, "quota"),
        (libc::EIO, ErrorClass::Corrupt, "damaged"),
    ];
    let mut messages = Vec::new();
    for (errno, class, word) in cases {
        let e = err(errno);
        assert_eq!(e.class(), class, "errno {errno}");
        let m = e.human_message();
        assert!(m.contains(word) && m.contains("report.odt"), "{m}");
        messages.push(m);
    }
    messages.sort();
    messages.dedup();
    assert_eq!(messages.len(), 4, "four different messages");
    // the existing broad kinds are unchanged
    assert_eq!(err(libc::ENOSPC).class(), ErrorClass::NoSpace);
    assert_eq!(err(libc::EROFS).class(), ErrorClass::ReadOnly);
    assert_eq!(err(libc::ENOENT).class(), ErrorClass::Missing);
}

#[test]
fn diagnostics_carry_the_real_errno_error_and_can_be_copied() {
    let d = err(libc::EACCES).diagnostics();
    assert!(d.contains("class: PermissionDenied"), "{d}");
    assert!(d.contains("system error: EACCES (13): Permission denied"), "{d}");
    assert!(d.contains("item: /data/report.odt"));
    let q = err(libc::EDQUOT).diagnostics();
    assert!(q.contains("EDQUOT"));
}

#[test]
fn diagnostics_for_an_sftp_url_with_a_password_never_contain_the_password() {
    let url = "sftp://alice:hunter2@files.example.org/home/alice/a.txt";
    let mut e = OpError::new(Kind::NotResponding, Path::new(url), format!("connect to {url} failed (password=hunter2, token=abc123XYZ)"));
    e.errno = Some(libc::ENETUNREACH);
    let d = e.diagnostics();
    assert!(!d.contains("hunter2"), "{d}");
    assert!(!d.contains("abc123XYZ"), "{d}");
    assert!(d.contains("sftp://alice@files.example.org/home/alice/a.txt"), "the user and host stay: {d}");
    assert!(d.contains("ENETUNREACH"));
    assert!(!e.human_message().contains("hunter2"));
}

#[test]
fn redaction_covers_urls_query_secrets_and_credential_paths() {
    assert_eq!(redact("smb://bob:pw@nas/share"), "smb://bob@nas/share");
    assert_eq!(redact("https://h/x?token=abc&y=1"), "https://h/x?token=[redacted]&y=1");
    assert_eq!(redact("API_KEY=zzz and password=p1;ok"), "API_KEY=[redacted] and password=[redacted];ok");
    assert_eq!(redact("apikey=zzz"), "apikey=[redacted]");
    assert_eq!(redact("/home/me/.ssh/id_ed25519 unreadable"), "[credential path] unreadable");
    assert_eq!(redact("/home/me/.aws/credentials"), "[credential path]");
    assert_eq!(redact("/home/me/Documents/plan.txt is fine"), "/home/me/Documents/plan.txt is fine");
    assert_eq!(redact(""), "");
}

#[test]
fn a_partial_copy_of_ten_files_with_the_sixth_failing_keeps_five_and_reports_four_not_started() {
    if unsafe { libc::geteuid() } == 0 {
        return; // root can read everything: the sixth file would not fail
    }
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let files: Vec<_> = (0..10).map(|i| src.join(format!("f{i}.txt"))).collect();
    for (i, f) in files.iter().enumerate() {
        fs::write(f, format!("content {i}")).unwrap();
    }
    let mut op = FileOperation::new(OpKind::Copy, files.clone(), dst.clone(), ConflictPolicy::Ask);
    op.stop_on_error = true;
    // after the fifth item, the sixth source becomes unreadable (after validation, as a real failure would)
    let sixth = files[5].clone();
    op.on_item = Some(Box::new(move |i| {
        if i == 4 {
            fs::set_permissions(&sixth, fs::Permissions::from_mode(0o000)).unwrap();
        }
    }));
    op.run(&mut |_| {});
    fs::set_permissions(&files[5], fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(op.report.done, 5, "{:?}", op.report);
    assert_eq!(op.report.failed.len(), 1);
    assert_eq!(op.report.not_started, 4);
    assert_eq!(op.report.failed[0].class(), ErrorClass::PermissionDenied);
    // completed work is kept and verified; nothing from the sixth on
    for i in 0..5 {
        assert_eq!(fs::read_to_string(dst.join(format!("f{i}.txt"))).unwrap(), format!("content {i}"));
    }
    for i in 5..10 {
        assert!(!dst.join(format!("f{i}.txt")).exists(), "f{i}");
    }
    assert_eq!(op.state, OpState::Commit);
    let toast = op.toast().unwrap();
    assert!(toast.starts_with("Copied 5 items") && toast.contains("1 failed") && toast.contains("4 not started."), "{toast}");
}

#[test]
fn without_stop_on_error_the_other_items_still_run() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst).unwrap();
    let files: Vec<_> = (0..4).map(|i| src.join(format!("f{i}"))).collect();
    for f in &files {
        fs::write(f, "x").unwrap();
    }
    let mut op = FileOperation::new(OpKind::Copy, files.clone(), dst.clone(), ConflictPolicy::Ask);
    let second = files[1].clone();
    op.on_item = Some(Box::new(move |i| {
        if i == 0 {
            fs::set_permissions(&second, fs::Permissions::from_mode(0o000)).unwrap();
        }
    }));
    op.run(&mut |_| {});
    fs::set_permissions(&files[1], fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!((op.report.done, op.report.failed.len(), op.report.not_started), (3, 1, 0));
}
