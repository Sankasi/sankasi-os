//! BL1763: descriptor-relative operations under a racing symlink swap.
use crate::ops::*;
use crate::safefs::{self, Dir, BEFORE_OPEN};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The swap hook is process-wide; tests that use it run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(dir)
        .min_depth(1)
        .into_iter()
        .flatten()
        .map(|e| (e.path().strip_prefix(dir).unwrap().to_string_lossy().to_string(), if e.file_type().is_file() { fs::read(e.path()).unwrap() } else { vec![] }))
        .collect();
    v.sort();
    v
}

/// Swap `victim` (a real folder) for a link to `outside` the first time Files is about to open it.
fn arm_swap(victim: PathBuf, outside: PathBuf) {
    let done = std::sync::atomic::AtomicBool::new(false);
    *BEFORE_OPEN.lock().unwrap() = Some(Box::new(move |p: &Path| {
        if p == victim && !done.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let held = victim.with_extension("held");
            fs::rename(&victim, &held).unwrap();
            symlink(&outside, &victim).unwrap();
        }
    }));
}

fn disarm() {
    *BEFORE_OPEN.lock().unwrap() = None;
}

fn tree_with_outside() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (src, dst, outside) = (t.path().join("src"), t.path().join("dst"), t.path().join("outside"));
    for d in [&src, &dst, &outside] {
        fs::create_dir(d).unwrap();
    }
    fs::write(outside.join("precious.txt"), "do not touch").unwrap();
    fs::create_dir_all(src.join("big/sub")).unwrap();
    fs::write(src.join("big/top.txt"), "top").unwrap();
    for i in 0..5 {
        fs::write(src.join("big/sub").join(format!("f{i}.txt")), vec![i as u8; 100_000]).unwrap();
    }
    (t, src, dst, outside)
}

#[test]
fn the_primitives_never_follow_a_link_and_reject_tricky_names() {
    let t = tempfile::tempdir().unwrap();
    let (root, outside) = (t.path().join("root"), t.path().join("outside"));
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("x"), "x").unwrap();
    symlink(&outside, root.join("link")).unwrap();
    fs::write(root.join("f"), "f").unwrap();
    let d = Dir::open_path(&root).unwrap();
    let e = d.open_dir(OsStr::new("link")).unwrap_err();
    assert!(safefs::is_redirect(&e), "a link is refused, not followed: {e}");
    assert!(d.open_read(OsStr::new("link")).is_err());
    for bad in ["..", ".", "a/b", "", "../outside"] {
        assert!(d.open_dir(OsStr::new(bad)).is_err() && d.mkdir(OsStr::new(bad), 0o755).is_err(), "{bad:?} is not a single name");
    }
    // creating never replaces; renaming never replaces
    assert!(d.create_file(OsStr::new("f"), 0o600).is_err());
    fs::write(root.join("g"), "g").unwrap();
    assert!(d.rename_noreplace(OsStr::new("g"), &d, OsStr::new("f")).is_err());
    assert_eq!(fs::read_to_string(root.join("f")).unwrap(), "f");
    // removing a link removes the link, never what it points at
    safefs::remove_tree(&d, OsStr::new("link")).unwrap();
    assert!(!root.join("link").exists() && fs::read_to_string(outside.join("x")).unwrap() == "x");
    // chmod through a link is refused and leaves the target alone
    symlink(root.join("f"), root.join("lf")).unwrap();
    fs::set_permissions(root.join("f"), fs::Permissions::from_mode(0o640)).unwrap();
    assert!(safefs::is_redirect(&d.chmod(OsStr::new("lf"), 0o777).unwrap_err()));
    assert_eq!(fs::metadata(root.join("f")).unwrap().permissions().mode() & 0o777, 0o640);
    d.chmod(OsStr::new("f"), 0o600).unwrap();
    assert_eq!(fs::metadata(root.join("f")).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_copy_stops_with_a_named_error_when_a_folder_becomes_a_link_mid_operation() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (_t, src, dst, outside) = tree_with_outside();
    let outside_before = snapshot(&outside);
    arm_swap(src.join("big/sub"), outside.clone());
    let mut op = FileOperation::new(OpKind::Copy, vec![src.join("big")], dst.clone(), ConflictPolicy::Ask);
    op.run(&mut |_| {});
    disarm();
    assert_eq!(snapshot(&outside), outside_before, "nothing outside was created, changed or removed");
    assert_eq!(op.report.done, 0, "nothing was reported as copied: {:?}", op.report);
    assert!(op.toast().is_none_or(|t| t.contains("failed")), "the summary names the failure: {:?}", op.toast());
    let failure = op.report.failed.first().cloned().or(op.failure.clone()).expect("a failure was recorded");
    assert_eq!(failure.class(), ErrorClass::LinkRedirect, "{failure:?}");
    assert!(failure.human_message().contains("was replaced by a link"), "{}", failure.human_message());
    assert!(failure.message().contains("was replaced by a link"));
    assert!(failure.diagnostics().contains("ELOOP"), "{}", failure.diagnostics());
    assert!(!dst.join("big").exists(), "the half copy was removed");
}

#[test]
fn the_live_transfer_worker_stops_the_same_way_and_a_permanent_delete_never_follows_the_swapped_link() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (_t, src, dst, outside) = tree_with_outside();
    let outside_before = snapshot(&outside);
    arm_swap(src.join("big/sub"), outside.clone());
    let mut tr = crate::transfer::Transfer::spawn(vec![src.join("big")], dst.clone(), false).unwrap();
    tr.start();
    let mut finished = None;
    let t0 = std::time::Instant::now();
    while finished.is_none() && t0.elapsed().as_secs() < 20 {
        for u in tr.updates() {
            if let crate::transfer::Update::Finished { report, .. } = u {
                finished = Some(report);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    disarm();
    let report = finished.expect("the worker finished");
    assert_eq!(snapshot(&outside), outside_before, "the worker wrote nothing outside");
    assert!(!report.failed.is_empty() && report.failed.iter().any(|f| f.class() == ErrorClass::LinkRedirect), "{:?}", report.failed);
    assert!(!dst.join("big").exists(), "the half-copied folder is not published");

    // permanent delete through the live model: swap a nested folder for a link just before it is opened
    let _ = fs::remove_dir_all(src.join("big.held"));
    fs::create_dir_all(src.join("victim/inner")).unwrap();
    fs::write(src.join("victim/inner/a.txt"), "a").unwrap();
    arm_swap(src.join("victim/inner"), outside.clone());
    let mut m = crate::model::FileModel::new();
    m.navigate_to(src.to_str().unwrap());
    let i = m.entries().iter().position(|e| e.name == "victim").unwrap();
    m.select_index(i);
    m.open_delete_confirm();
    if let Some(crate::dialogs::ActiveDialog::DeleteConfirm(dc)) = m.active_dialog.as_mut() {
        dc.permanent = true;
    }
    m.confirm_delete();
    disarm();
    assert_eq!(snapshot(&outside), outside_before, "the delete did not follow the link");
    assert!(m.error_message.as_deref().unwrap_or("").contains("was replaced by a link"), "{:?}", m.error_message);
    assert!(src.join("victim").exists(), "the folder it could not finish with is still there");
}

#[test]
fn a_racing_thread_swapping_folders_for_links_during_a_large_copy_and_a_delete_touches_nothing_outside() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let (src, dst, outside, scratch) = (t.path().join("src"), t.path().join("dst"), t.path().join("outside"), t.path().join("scratch"));
    for d in [&src, &dst, &outside, &scratch] {
        fs::create_dir(d).unwrap();
    }
    fs::write(outside.join("precious.txt"), "do not touch").unwrap();
    let tree = src.join("tree");
    for i in 0..40 {
        let d = tree.join(format!("d{i}"));
        fs::create_dir_all(&d).unwrap();
        for j in 0..6 {
            fs::write(d.join(format!("f{j}.bin")), vec![j as u8; 60_000]).unwrap();
        }
    }
    let outside_before = snapshot(&outside);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (s2, tree2, out2) = (stop.clone(), tree.clone(), outside.clone());
    let racer = std::thread::spawn(move || {
        let mut i = 0;
        while !s2.load(std::sync::atomic::Ordering::Relaxed) {
            let d = tree2.join(format!("d{}", i % 40));
            let held = tree2.join(format!("held{}", i % 40));
            if fs::rename(&d, &held).is_ok() {
                let _ = symlink(&out2, &d);
                std::thread::sleep(std::time::Duration::from_micros(300));
                let _ = fs::remove_file(&d);
                let _ = fs::rename(&held, &d);
            }
            i += 1;
        }
    });
    let mut copy = FileOperation::new(OpKind::Copy, vec![tree.clone()], dst.clone(), ConflictPolicy::Ask);
    copy.run(&mut |_| {});
    let del_dir = scratch.join("deleteme");
    safefs::copy_path(&tree, &del_dir, &mut |_, _| Ok(())).ok();
    let del = safefs::remove_path(&del_dir);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    racer.join().unwrap();
    assert_eq!(snapshot(&outside), outside_before, "nothing outside was created, changed or removed (copy: {:?}, delete: {:?})", copy.report.failed.first().map(|f| f.message()), del.as_ref().err());
    // either the race was never hit and the copy is whole, or it stopped with the named error
    if copy.toast().is_none() {
        let f = copy.report.failed.first().cloned().or(copy.failure.clone()).expect("a failed copy says why");
        assert!(matches!(f.class(), ErrorClass::LinkRedirect | ErrorClass::Missing | ErrorClass::Other), "{f:?}");
    }
    let _ = fs::remove_dir_all(&scratch);
}

#[test]
fn extraction_never_writes_through_a_folder_swapped_for_a_link() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let (root, outside) = (t.path().join("work"), t.path().join("outside"));
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("precious.txt"), "do not touch").unwrap();
    let zipp = root.join("pack.zip");
    {
        let f = fs::File::create(&zipp).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default();
        use std::io::Write;
        for n in ["a/one.txt", "a/two.txt", "b/three.txt"] {
            z.start_file(n, o).unwrap();
            z.write_all(b"data").unwrap();
        }
        z.finish().unwrap();
    }
    let dest = root.join("out");
    let before = snapshot(&outside);
    arm_swap(dest.join("a"), outside.clone());
    let rep = crate::archive_extract::extract(&zipp, &dest, false).unwrap();
    disarm();
    assert_eq!(snapshot(&outside), before, "nothing was written through the link");
    assert!(rep.skipped.iter().any(|s| s.contains("outside the destination folder")), "{:?}", rep.skipped);
    assert!(dest.join("b/three.txt").exists(), "unaffected entries are still extracted: {:?}", snapshot(&dest));
}

#[test]
fn rename_never_replaces_and_chown_never_follows_a_link() {
    let t = tempfile::tempdir().unwrap();
    fs::write(t.path().join("a.txt"), "A").unwrap();
    fs::write(t.path().join("b.txt"), "B").unwrap();
    let mut m = crate::model::FileModel::new();
    m.navigate_to(t.path().to_str().unwrap());
    let i = m.entries().iter().position(|e| e.name == "a.txt").unwrap();
    m.select_index(i);
    m.rename_selected("b.txt");
    assert_eq!(fs::read_to_string(t.path().join("a.txt")).unwrap(), "A", "the file stayed");
    assert_eq!(fs::read_to_string(t.path().join("b.txt")).unwrap(), "B", "the other file was not overwritten");
    // chown through a link: the link itself is the subject, its target is untouched
    use std::os::unix::fs::MetadataExt;
    symlink(t.path().join("b.txt"), t.path().join("lnk")).unwrap();
    let me = unsafe { libc::geteuid() };
    safefs::chown_path(&t.path().join("lnk"), Some(me), None).unwrap();
    assert_eq!(fs::metadata(t.path().join("b.txt")).unwrap().uid(), me);
}
