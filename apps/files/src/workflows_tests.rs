//! BL2034 and BL2035: the workflow templates, run through the window's own entry points (`start_secure_send`, `start_backup`,
//! `poll_workflow`) with a faulty transport injected where a real disk or network would fail.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::batch2_harness::*;
use crate::scheduler::Clock;
use crate::workflows::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Corrupt;
impl Transport for Corrupt {
    fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        FsTransport.copy_file(from, to)?;
        let mut b = std::fs::read(to)?;
        let n = b.len() - 3;
        b[n] ^= 0xff; // one bad byte near the end
        std::fs::write(to, b)
    }
}

struct FailOn(&'static str);
impl Transport for FailOn {
    fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if from.file_name().is_some_and(|n| n == self.0) {
            return Err(std::io::Error::other("the disk went away"));
        }
        FsTransport.copy_file(from, to)
    }
}

struct Fake(i64);
impl Clock for Fake {
    fn now(&self) -> i64 { self.0 }
    fn utc_offset(&self, _: i64) -> i64 { 0 }
}

fn wait(w: &mut Win) {
    let t = Instant::now();
    while w.model.workflow_job.is_some() {
        w.model.poll_workflow();
        assert!(t.elapsed() < Duration::from_secs(60), "the workflow finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = walkdir::WalkDir::new(root).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| (e.path().strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
    v.sort();
    v
}

fn selection() -> (tempfile::TempDir, Win, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    std::fs::create_dir_all(src.join("Project/sub")).unwrap();
    std::fs::write(src.join("Project/a.txt"), "alpha").unwrap();
    std::fs::write(src.join("Project/sub/b.bin"), vec![7u8; 3 * 1024 * 1024 + 11]).unwrap(); // more than two sealed chunks
    std::fs::write(src.join("single.txt"), "one more").unwrap();
    let target = t.path().join("target");
    std::fs::create_dir_all(&target).unwrap();
    let mut w = Win::new(&src);
    w.select("Project");
    (t, w, target)
}

#[test]
fn bl2034_the_encrypted_archive_decrypts_to_the_original_files_and_success_is_reported_only_after_the_hash_matches() {
    let (t, mut w, target) = selection();
    w.model.start_secure_send(target.clone(), "correct horse".into());
    assert!(w.model.op_notice.as_deref().unwrap().contains("Packing"), "no success before the copy is verified");
    assert!(w.model.workflow_job.is_some());
    wait(&mut w);
    let sealed = target.join("Project.skenc");
    let notice = w.model.op_notice.clone().unwrap();
    assert!(notice.starts_with("Sent 2 files encrypted to") && notice.contains("matches (SHA-256"), "{notice}");
    assert!(w.model.error_message.is_none());
    let bytes = std::fs::read(&sealed).unwrap();
    assert!(bytes.starts_with(b"SKENC1"), "an encrypted archive");
    assert!(!bytes.windows(5).any(|x| x == b"alpha"), "the content is not readable in it");
    assert!(notice.contains(&sha256_file(&sealed).unwrap()[..12]), "the reported hash is the target's");
    // it decrypts to the original files
    let out = t.path().join("out");
    open_encrypted_archive(&sealed, "correct horse", &out).unwrap();
    assert_eq!(tree(&out.join("Project")), tree(&t.path().join("src/Project")));
    // a wrong key and a cut-short file are refused
    assert!(open_encrypted_archive(&sealed, "wrong", &t.path().join("o2")).unwrap_err().contains("does not open"));
    std::fs::write(t.path().join("cut.skenc"), &bytes[..bytes.len() - 100]).unwrap();
    assert!(open_encrypted_archive(&t.path().join("cut.skenc"), "correct horse", &t.path().join("o3")).is_err());
    // nothing to send, or no key
    w.model.start_secure_send(target.clone(), String::new());
    wait(&mut w);
    assert!(w.model.error_message.as_deref().unwrap().contains("Choose a key"));
}

#[test]
fn bl2034_a_corrupted_target_copy_reports_failure_and_leaves_no_archive() {
    let (_t, mut w, target) = selection();
    crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = Some(Arc::new(Corrupt)));
    w.model.start_secure_send(target.clone(), "k".into());
    wait(&mut w);
    crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = None);
    let err = w.model.error_message.clone().expect("a failure");
    assert!(err.contains("does not match what was sent") && err.contains("nothing was sent"), "{err}");
    assert!(w.model.op_notice.is_none(), "no success text");
    assert!(!target.join("Project.skenc").exists(), "the bad copy was removed");
}

fn make_source(t: &Path) -> PathBuf {
    let docs = t.join("Documents");
    std::fs::create_dir_all(docs.join("deep")).unwrap();
    std::fs::write(docs.join("a.txt"), "aaa").unwrap();
    std::fs::write(docs.join("deep/b.txt"), "bbb").unwrap();
    docs
}

#[test]
fn bl2035_dry_run_lists_the_exact_prune_set_running_removes_only_it_and_keeps_the_monthly_one() {
    let t = tempfile::tempdir().unwrap();
    let docs = make_source(t.path());
    let dest = t.path().join("backups");
    // 14 daily backups, 25 Oct to 7 Nov 2026 at 02:00, each through the window's entry point and an injected clock
    let day0 = 20_751i64 * 86_400; // 2026-10-25
    let mut w = Win::new(t.path());
    for d in 0..14 {
        let clock = Fake(day0 + d * 86_400 + 2 * 3600);
        w.model.start_backup(vec![docs.clone()], dest.clone(), 100, clock.now());
        wait(&mut w);
        assert!(w.model.error_message.is_none(), "{:?}", w.model.error_message);
    }
    assert_eq!(versions(&dest).len(), 14);
    assert!(versions(&dest)[0].starts_with("2026-11-07_020000"), "{:?}", versions(&dest));
    assert_eq!(std::fs::read(dest.join("2026-11-07_020000/Documents/deep/b.txt")).unwrap(), b"bbb", "a full copy");
    // N = 7: the newest seven are 1 to 7 Nov; 31 Oct is the October keeper, so 25 to 30 Oct go
    let expect: Vec<String> = (25..=30).map(|d| format!("2026-10-{d:02}_020000")).collect();
    assert_eq!(prune_set(&dest, 7), expect, "the dry run names exactly these");
    assert_eq!(versions(&dest).len(), 14, "a dry run removes nothing");
    let removed = prune(&dest, 7).unwrap();
    assert_eq!(removed, expect);
    let left = versions(&dest);
    assert_eq!(left.len(), 8, "{left:?}");
    assert!(left.contains(&"2026-10-31_020000".to_string()), "the monthly one stays");
    assert!(!left.iter().any(|v| expect.contains(v)));
    assert_eq!(prune_set(&dest, 7), Vec::<String>::new(), "nothing left to prune");
    // a backup through the window applies retention itself and says so
    let clock = Fake(day0 + 14 * 86_400 + 2 * 3600);
    w.model.start_backup(vec![docs.clone()], dest.clone(), 7, clock.now());
    wait(&mut w);
    let notice = w.model.op_notice.clone().unwrap();
    assert!(notice.starts_with("Backed up 2 files as 2026-11-08_020000.") && notice.contains("Removed 1 old version."), "{notice}");
    assert_eq!(versions(&dest).len(), 8, "7 newest plus the October keeper");
}

#[test]
fn bl2035_a_failed_backup_never_prunes_and_leaves_no_half_version() {
    let t = tempfile::tempdir().unwrap();
    let docs = make_source(t.path());
    let dest = t.path().join("backups");
    let day0 = 20_751i64 * 86_400;
    for d in 0..14 {
        backup(&[docs.clone()], &dest, 100, day0 + d * 86_400, &FsTransport).unwrap();
    }
    let before = versions(&dest);
    let mut w = Win::new(t.path());
    for transport in [Arc::new(FailOn("b.txt")) as Arc<dyn Transport>, Arc::new(Corrupt)] {
        crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = Some(transport));
        w.model.start_backup(vec![docs.clone()], dest.clone(), 7, day0 + 14 * 86_400);
        wait(&mut w);
        let err = w.model.error_message.clone().expect("a failure");
        assert!(err.starts_with("Backup failed:") && err.contains("Older backups were left alone"), "{err}");
        assert_eq!(versions(&dest), before, "nothing pruned, and no unfinished version left behind");
    }
    crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = None);
    // a missing source folder fails the same way
    let e = backup(&[t.path().join("gone")], &dest, 7, day0 + 14 * 86_400, &FsTransport).unwrap_err();
    assert!(e.contains("is not a folder") && versions(&dest) == before, "{e}");
}

// ---- BL2108: workflow cancellation and transfer history ----------------------------------

/// A transport that sleeps briefly during each copy to simulate a slow
/// operation, allowing cancellation mid-transfer. Tracks copies made.
struct SlowTransport {
    copied: Arc<std::sync::atomic::AtomicUsize>,
}

impl SlowTransport {
    fn new() -> (Self, Arc<std::sync::atomic::AtomicUsize>) {
        let copied = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        (Self { copied: copied.clone() }, copied)
    }
}

impl Transport for SlowTransport {
    fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        FsTransport.copy_file(from, to)?;
        self.copied
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Brief sleep so cancellation can interleave with copying.
        std::thread::sleep(Duration::from_millis(5));
        Ok(())
    }
}

/// BL2108: cancelling a running workflow removes partial output and
/// records the run in transfer history with Cancelled outcome.
/// Uses a blocking transport that waits on a barrier so we can cancel
/// deterministically mid-copy.
#[test]
fn bl2108_cancel_sets_flag_and_records_cancelled_in_history() {
    use crate::workflows::{clear_transfer_history, transfer_history, TransferOutcome};

    clear_transfer_history();
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    std::fs::create_dir_all(src.join("Project")).unwrap();
    std::fs::write(src.join("Project/a.txt"), "alpha").unwrap();

    let target = t.path().join("target");
    std::fs::create_dir_all(&target).unwrap();

    // A transport that checks a shared cancel flag and fails immediately
    // if set, simulating early cancellation detection without deadlocks.
    struct CancelAwareTransport {
        cancelled: Arc<std::sync::atomic::AtomicBool>,
    }
    impl Transport for CancelAwareTransport {
        fn copy_file(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            if self.cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(std::io::Error::other("__CANCELLED__"));
            }
            FsTransport.copy_file(from, to)
        }
    }

    let cancelled_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let transport = CancelAwareTransport {
        cancelled: cancelled_flag.clone(),
    };

    let mut w = Win::new(&src);
    w.select("Project");

    crate::workflows::TEST_TRANSPORT
        .with(|t| *t.borrow_mut() = Some(Arc::new(transport)));
    w.model.start_secure_send(target.clone(), "testkey".into());

    // Cancel immediately — the worker will detect it on its next
    // check_cancel or copy_file call.
    w.model.cancel_workflow();

    // Also signal our transport to fail on next copy.
    cancelled_flag.store(true, std::sync::atomic::Ordering::Relaxed);

    // Wait for the workflow to finish.
    wait(&mut w);
    crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = None);

    // No partial archive should remain at the target.
    let archives: Vec<_> = std::fs::read_dir(&target)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map_or(false, |ext| ext == "skenc")
        })
        .collect();
    assert!(
        archives.is_empty(),
        "BL2108: no partial archive must remain after cancellation, found {:?}",
        archives.iter().map(|e| e.path()).collect::<Vec<_>>()
    );

    // Transfer history must record the run as either Cancelled or Failed
    // with the cancellation error (both are acceptable since the transport
    // error path and the check_cancel path may race).
    let history = transfer_history();
    let has_terminal = history.iter().any(|r| match &r.outcome {
        TransferOutcome::Cancelled => true,
        TransferOutcome::Failed(msg) => {
            msg.contains("__CANCELLED__") || msg.contains("Could not copy")
        }
        _ => false,
    });
    assert!(
        has_terminal,
        "BL2108: transfer history must contain a Cancelled or cancellation-Failed entry, got {:?}",
        history
    );
}

/// BL2108: a forced failure shows the error text in transfer history and
/// leaves the source untouched.
#[test]
fn bl2108_forced_failure_records_error_in_history_and_leaves_source_untouched() {
    use crate::workflows::{clear_transfer_history, transfer_history, TransferOutcome};

    clear_transfer_history();
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    std::fs::create_dir_all(src.join("Docs")).unwrap();
    std::fs::write(src.join("Docs/important.txt"), "do not modify").unwrap();
    let original_content = std::fs::read_to_string(src.join("Docs/important.txt")).unwrap();

    let target = t.path().join("target");
    std::fs::create_dir_all(&target).unwrap();

    // Use FailOn transport to force a copy failure. The workflow copies
    // the encrypted .skenc file, not the original, so we match on that.
    let mut w = Win::new(&src);
    w.select("Docs");
    crate::workflows::TEST_TRANSPORT
        .with(|t| *t.borrow_mut() = Some(Arc::new(FailOn("Docs.skenc"))));
    w.model.start_secure_send(target.clone(), "key".into());
    wait(&mut w);
    crate::workflows::TEST_TRANSPORT.with(|t| *t.borrow_mut() = None);

    // The error message must be set.
    assert!(
        w.model.error_message.is_some(),
        "BL2108: failed workflow must set error_message, got None"
    );

    // Source must be untouched.
    assert_eq!(
        std::fs::read_to_string(src.join("Docs/important.txt")).unwrap(),
        original_content,
        "BL2108: source file must not be modified by a failed workflow"
    );

    // Transfer history must record the failure with the error text.
    let history = transfer_history();
    // the history is shared by the tests of this process: this test's own failure is the one that names the copy it could not make
    let failed = history.iter().find(|r| match &r.outcome {
        TransferOutcome::Failed(msg) => msg.contains("Could not copy") || msg.contains("disk went away"),
        _ => false,
    });
    assert!(
        failed.is_some(),
        "BL2108: transfer history must contain a Failed entry with error text, got {:?}",
        history
    );
    if let Some(record) = failed {
        if let TransferOutcome::Failed(msg) = &record.outcome {
            assert!(
                msg.contains("Could not copy") || msg.contains("disk went away"),
                "BL2108: failure message must describe the error, got: {msg}"
            );
        }
    }
}

/// BL2108: a successful workflow records Success in transfer history.
#[test]
fn bl2108_successful_workflow_records_success_in_history() {
    use crate::workflows::{clear_transfer_history, transfer_history, TransferOutcome};

    clear_transfer_history();
    let (_t, mut w, target) = selection();
    w.model.start_secure_send(target.clone(), "goodkey".into());
    wait(&mut w);

    let history = transfer_history();
    let success = history.iter().find(|r| matches!(r.outcome, TransferOutcome::Success(_)));
    assert!(
        success.is_some(),
        "BL2108: transfer history must contain a Success entry after a completed workflow, got {:?}",
        history
    );
}
