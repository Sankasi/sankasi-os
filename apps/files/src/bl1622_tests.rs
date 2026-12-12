#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1622: the Files release acceptance matrix, part 2 (files-browser-ux.txt p.31: network, scale, index, preview,
//! recovery, power, accessibility). One named case per item, each under the ten second watchdog of part 1, each
//! asserting the BL1614 error model (class, readable sentence, no secrets) and that nothing stalls silently.
use crate::batch2_harness::*;
use crate::bl1621_tests::{all_errors, assert_human, case, case_within, is_root, run, tree};
use crate::controls::Act;
use crate::ops::*;
use crate::provider_events::ProviderEvent as E;
use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
use sankasi_files_index::store::Store;
use sankasi_files_index::watch::Watcher;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn many(dir: &Path, n: usize) {
    for i in 0..n {
        fs::write(dir.join(format!("file_{i:06}.txt")), b"x").unwrap();
    }
}

fn disk(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            out.insert(e.path().to_string_lossy().into_owned());
            if e.file_type().unwrap().is_dir() {
                st.push(e.path());
            }
        }
    }
    out
}

fn stored(store: &Store) -> BTreeSet<String> {
    store.all_paths().unwrap().into_iter().collect()
}

fn watched(cap: usize, cfg: ScanConfig) -> (tempfile::TempDir, Store, Watcher) {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("sub")).unwrap();
    fs::write(t.path().join("sub/old.txt"), "old").unwrap();
    let store = Store::open_memory().unwrap();
    let w = Watcher::new(&store, vec![Volume::local(t.path())], cfg, cap).unwrap();
    (t, store, w)
}

#[test]
fn bl1622_the_watchdog_itself_fails_a_case_that_stalls() {
    let r = std::panic::catch_unwind(|| case_within("stalled", Duration::from_millis(200), || std::thread::sleep(Duration::from_secs(3))));
    let msg = *r.expect_err("a stalled case must fail").downcast::<String>().unwrap();
    assert!(msg.contains("stalled") && msg.contains("watchdog"), "{msg}");
}

// ---- network -------------------------------------------------------------------------------------------------------

#[test]
fn bl1622_network_smb_disconnect_mid_transfer_keeps_finished_files_and_reports_offline_without_the_password() {
    case("smb_disconnect", || {
        // the share vanishes after the second file
        let (_t, s, d) = tree();
        let files: Vec<_> = (0..4).map(|i| s.join(format!("f{i}.bin"))).collect();
        for f in &files {
            fs::write(f, vec![1u8; 4096]).unwrap();
        }
        let share = d.clone();
        let mut op = FileOperation::new(OpKind::Copy, files.clone(), d.clone(), ConflictPolicy::Ask);
        op.stop_on_error = true;
        op.on_item = Some(Box::new(move |i| {
            if i == 1 {
                let _ = fs::remove_dir_all(&share);
            }
        }));
        op.run(&mut |_| {});
        assert!(op.is_finished(), "the operation ended instead of waiting for the share");
        for f in &files {
            assert_eq!(fs::read(f).unwrap().len(), 4096, "the sources are intact");
        }
        let errs = all_errors(&op);
        assert!(!errs.is_empty(), "the loss of the share is reported: {}", op.report.summary());
        for e in &errs {
            assert_human(e, "f");
        }
        // the Linux errors a dead SMB or SFTP connection gives are all the "offline" class with one clear sentence
        let url = Path::new("smb://bob:hunter2@nas.local/share/report.odt");
        for errno in [libc::ENOTCONN, libc::ECONNREFUSED, libc::ETIMEDOUT, libc::EHOSTUNREACH, libc::ENETDOWN] {
            let mut e = OpError::from_io(&std::io::Error::from_raw_os_error(errno), url);
            e.detail = format!("{url:?} password=hunter2");
            assert_eq!(e.class(), ErrorClass::Offline, "errno {errno}");
            let m = assert_human(&e, "report.odt");
            assert!(m.contains("offline"), "{m}");
            assert!(!e.diagnostics().contains("hunter2"), "{}", e.diagnostics());
        }
    });
}

#[test]
fn bl1622_network_sftp_credentials_that_expire_show_a_sign_in_banner_and_keep_the_view() {
    case("sftp_credentials", || {
        let d = tempfile::tempdir().unwrap();
        let share = d.path().join("sftp-share");
        fs::create_dir_all(share.join("docs")).unwrap();
        fs::write(share.join("docs/report.txt"), "r").unwrap();
        let mut w = Win::new(&share.join("docs"));
        let mut sb = crate::sidebar::Sidebar::new();
        w.model.provider_sink().emit(E::AuthExpired(share.clone()));
        assert!(w.model.pump_provider_events(&mut sb));
        let msg = w.model.auth_banner().expect("a banner, not a silent failure");
        assert!(msg.contains("sign-in") && msg.contains("expired"), "{msg}");
        assert_eq!(w.model.entries().len(), 1, "the listing stays");
        w.model.reauth_hook = Some(Box::new(|_| Err("the password is wrong".to_string())));
        assert!(w.click(&Act::SignInAgain));
        assert!(w.model.error_message.as_deref().unwrap().contains("wrong"), "{:?}", w.model.error_message);
        assert!(w.model.auth_banner().is_some(), "still expired after a failed sign-in");
        w.model.reauth_hook = Some(Box::new(|_| Ok(())));
        assert!(w.click(&Act::SignInAgain));
        assert!(w.model.auth_banner().is_none());
        // a secret in the error that comes back never reaches the screen or the diagnostics
        let e = OpError::new(Kind::Permission, Path::new("sftp://eve:s3cret@host/home/eve/a.txt"), "token=abc123 refused");
        assert!(!e.diagnostics().contains("s3cret") && !e.diagnostics().contains("abc123"));
    });
}

#[test]
fn bl1622_network_high_latency_slow_items_still_finish_and_the_operation_can_be_cancelled_between_them() {
    case("high_latency", || {
        let (_t, s, d) = tree();
        let files: Vec<_> = (0..6).map(|i| s.join(format!("slow{i}.txt"))).collect();
        for f in &files {
            fs::write(f, "latency").unwrap();
        }
        let started = Instant::now();
        let mut op = FileOperation::new(OpKind::Copy, files.clone(), d.clone(), ConflictPolicy::Ask);
        op.on_item = Some(Box::new(|_| std::thread::sleep(Duration::from_millis(60))));
        op.run(&mut |_| {});
        assert!(op.report.is_clean() && op.report.done == 6, "{}", op.report.summary());
        assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(5)));
        // the same slow job is cancelled on the second item: the rest is not started, nothing half written remains
        let d2 = d.with_file_name("dst2");
        fs::create_dir(&d2).unwrap();
        let mut op = FileOperation::new(OpKind::Copy, files, d2.clone(), ConflictPolicy::Ask);
        let c = op.control.clone();
        op.on_item = Some(Box::new(move |i| {
            std::thread::sleep(Duration::from_millis(60));
            if i == 1 {
                c.cancel();
            }
        }));
        op.run(&mut |_| {});
        assert!(op.is_finished());
        assert!(fs::read_dir(&d2).unwrap().all(|e| e.unwrap().metadata().unwrap().len() == 7), "no half files");
        // a timeout is a readable "offline" sentence, not a hang or a raw code
        let e = OpError::from_io(&std::io::Error::from_raw_os_error(libc::ETIMEDOUT), Path::new("/run/user/1000/gvfs/sftp:host=h/a.txt"));
        assert!(assert_human(&e, "a.txt").contains("try again"));
    });
}

// ---- scale ---------------------------------------------------------------------------------------------------------

// The scale cases build their fixture (10 000 to 100 000 files) inside the case, which a loaded machine running a
// thousand parallel tests can take longer than ten seconds to do; the operation under test keeps its own budget below.
fn sorted_load(n: usize) {
    let t = tempfile::tempdir().unwrap();
    many(t.path(), n);
    let started = Instant::now();
    let mut m = crate::model::FileModel::new();
    m.navigate_to(t.path().to_str().unwrap());
    assert_eq!(m.entries().len(), n, "every entry is listed");
    for key in [crate::model::SortKey::Size, crate::model::SortKey::Date, crate::model::SortKey::Type, crate::model::SortKey::Name] {
        m.set_sort_key(key);
        assert_eq!(m.entries().len(), n);
    }
    m.set_sort_key(crate::model::SortKey::Name); // flips: descending
    assert_eq!(m.entries().first().unwrap().name, format!("file_{:06}.txt", n - 1), "descending name order is exact");
    m.set_sort_key(crate::model::SortKey::Name);
    assert_eq!(m.entries().first().unwrap().name, "file_000000.txt");
    assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(8)), "{n} entries took {:?}", started.elapsed());
}

#[test]
fn bl1622_scale_ten_thousand_entries_sort_by_every_key_within_the_watchdog() {
    case_within("sort_10k", sankasi_test_timing::scaled(Duration::from_secs(30)), || sorted_load(10_000));
}

#[test]
fn bl1622_scale_one_hundred_thousand_entries_load_and_sort_without_stalling() {
    case_within("sort_100k", sankasi_test_timing::scaled(Duration::from_secs(30)), || sorted_load(100_000));
}

#[test]
fn bl1622_scale_searching_ten_thousand_indexed_files_returns_the_exact_hit_fast() {
    case_within("search_10k", sankasi_test_timing::scaled(Duration::from_secs(30)), || {
        let t = tempfile::tempdir().unwrap();
        many(t.path(), 10_000);
        let store = Store::open_memory().unwrap();
        let cfg = ScanConfig { index_content: false, ..ScanConfig::default() };
        let rep = scan_volume(&store, &Volume::local(t.path()), &cfg).unwrap();
        assert!(rep.indexed >= 10_000, "{rep:?}");
        let started = Instant::now();
        let mut q = sankasi_files_index::query::SearchQuery::new("file_009999");
        q.limit = 25;
        let page = sankasi_files_index::query::search(&store, &q).unwrap();
        assert!(page.hits.iter().any(|h| h.name == "file_009999.txt"), "{:?}", page.hits.len());
        assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(3)), "{:?}", started.elapsed());
    });
}

#[test]
fn bl1622_scale_cancel_loading_a_slow_search_stops_the_backend_and_leaves_nothing_busy() {
    case("cancel_loading", || {
        use crate::index_service::SearchBackend;
        use sankasi_files_index::query::{Page, SearchQuery};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        struct Slow(AtomicUsize);
        impl SearchBackend for Slow {
            fn ready(&self) -> bool {
                true
            }
            fn search(&self, _q: &SearchQuery, cancel: &AtomicBool) -> Option<Page> {
                for _ in 0..2000 {
                    std::thread::sleep(Duration::from_millis(2));
                    if cancel.load(Ordering::Relaxed) {
                        self.0.fetch_add(1, Ordering::SeqCst);
                        return None;
                    }
                }
                Some(Page { hits: vec![], next: None, total: 0 })
            }
        }
        let backend: Arc<dyn SearchBackend> = Arc::new(Slow(AtomicUsize::new(0)));
        let slow = backend.clone();
        let mut c = crate::search_async::Coordinator::new();
        let t0 = Instant::now();
        c.submit("anything", t0);
        c.poll(t0 + Duration::from_secs(2), &backend, &|t| SearchQuery::new(t));
        assert_eq!(c.started, 1, "the request is running");
        c.cancel_all();
        let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(3));
        while c.busy() && Instant::now() < deadline {
            c.poll(t0 + Duration::from_secs(3), &backend, &|t| SearchQuery::new(t));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!c.busy(), "cancelling ended the request quickly");
        drop(slow);
    });
}

// ---- index ---------------------------------------------------------------------------------------------------------

#[test]
fn bl1622_index_event_overflow_is_reconciled_by_one_rescan() {
    case("index_overflow", || {
        let (t, store, mut w) = watched(4, ScanConfig::default());
        many(t.path(), 200);
        let rep = w.pump(&store).unwrap();
        assert!(rep.overflowed && rep.rescans == 1, "{rep:?}");
        assert_eq!(stored(&store), disk(t.path()), "the index equals the disk, nothing lost");
    });
}

#[test]
fn bl1622_index_a_rename_replaces_the_old_name_with_the_new_one() {
    case("index_rename", || {
        let (t, store, mut w) = watched(1024, ScanConfig::default());
        fs::rename(t.path().join("sub/old.txt"), t.path().join("sub/renamed.txt")).unwrap();
        w.pump(&store).unwrap();
        assert!(store.contains(&t.path().join("sub/renamed.txt")).unwrap());
        assert!(!store.contains(&t.path().join("sub/old.txt")).unwrap(), "no stale row for the old name");
    });
}

#[test]
fn bl1622_index_a_move_to_another_folder_follows_the_file() {
    case("index_move", || {
        let (t, store, mut w) = watched(1024, ScanConfig::default());
        fs::create_dir(t.path().join("other")).unwrap();
        w.pump(&store).unwrap();
        fs::rename(t.path().join("sub/old.txt"), t.path().join("other/old.txt")).unwrap();
        w.pump(&store).unwrap();
        assert!(store.contains(&t.path().join("other/old.txt")).unwrap());
        assert!(!store.contains(&t.path().join("sub/old.txt")).unwrap());
    });
}

#[test]
fn bl1622_index_a_source_deleted_before_it_was_read_is_dropped_without_an_error() {
    case("index_deleted_source", || {
        let (t, store, mut w) = watched(1024, ScanConfig::default());
        fs::write(t.path().join("flash.txt"), "here and gone").unwrap();
        fs::remove_file(t.path().join("flash.txt")).unwrap();
        let rep = w.pump(&store);
        assert!(rep.is_ok(), "a vanished file is not an error: {rep:?}");
        assert!(!store.contains(&t.path().join("flash.txt")).unwrap());
        assert_eq!(stored(&store), disk(t.path()));
    });
}

#[test]
fn bl1622_index_an_excluded_folder_is_never_indexed_and_excluding_later_removes_what_was_there() {
    case("index_excluded", || {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("private")).unwrap();
        fs::write(t.path().join("private/diary.txt"), "secret").unwrap();
        fs::write(t.path().join("public.txt"), "ok").unwrap();
        let store = Store::open_memory().unwrap();
        let cfg = ScanConfig { exclude_paths: vec![t.path().join("private")], ..ScanConfig::default() };
        let mut w = Watcher::new(&store, vec![Volume::local(t.path())], cfg, 1024).unwrap();
        fs::write(t.path().join("private/new.txt"), "later").unwrap();
        w.pump(&store).unwrap();
        assert!(store.contains(&t.path().join("public.txt")).unwrap());
        assert!(!store.contains(&t.path().join("private/diary.txt")).unwrap() && !store.contains(&t.path().join("private/new.txt")).unwrap());
        // excluding after the fact purges the rows that are already there
        let (t2, store2, mut w2) = watched(1024, ScanConfig::default());
        assert!(store2.contains(&t2.path().join("sub/old.txt")).unwrap());
        w2.exclude(&store2, &t2.path().join("sub")).unwrap();
        assert!(!store2.contains(&t2.path().join("sub/old.txt")).unwrap());
        assert_eq!(fs::read_to_string(t2.path().join("sub/old.txt")).unwrap(), "old", "the files themselves are untouched");
    });
}

// ---- preview -------------------------------------------------------------------------------------------------------

#[test]
fn bl1622_preview_a_malicious_pdf_is_withheld_with_a_placeholder_never_opened() {
    case("malicious_pdf", || {
        let d = tempfile::tempdir().unwrap();
        let pdf = d.path().join("invoice.pdf");
        fs::write(&pdf, b"%PDF-1.7\n1 0 obj << /Type /Catalog /OpenAction << /S /JavaScript /JS (app.alert(1)) >> >> endobj\n").unwrap();
        let out = crate::sandbox::preview(&crate::sandbox::PreviewRequest { file_ref: pdf.clone(), preview_kind: crate::sandbox::PreviewKind::Text, max_bytes: 1 << 20, sandbox_profile: crate::sandbox::Profile::Strict, timeout_ms: 3000 });
        let text = out.placeholder().expect("a placeholder instead of a preview");
        assert!(text.contains("active content"), "{text}");
        assert!(fs::read(&pdf).unwrap().starts_with(b"%PDF"), "the file is untouched");
    });
}

#[test]
fn bl1622_preview_a_corrupt_thumbnail_source_and_a_corrupt_cache_entry_fall_back_cleanly() {
    case("corrupt_thumbnail", || {
        let d = tempfile::tempdir().unwrap();
        let png = d.path().join("broken.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xff\xff\xff\xff\xff\xff\xff\xff\x08\x06\0\0\0garbage").unwrap();
        assert!(crate::sandbox::open_image(&png).is_err());
        let mtime = fs::metadata(&png).unwrap().modified().unwrap();
        assert!(crate::thumbnail_cache::generate(&png, "image/png", mtime, crate::thumbnail_cache::Size::Normal).is_none(), "no thumbnail is invented");
        // a damaged file in the thumbnail cache is not trusted either
        let uri = crate::thumbnail_cache::path_to_uri(&png);
        if let Some(cached) = crate::thumbnail_cache::cache_path(&uri, crate::thumbnail_cache::Size::Normal) {
            fs::create_dir_all(cached.parent().unwrap()).unwrap();
            fs::write(&cached, b"not a png at all").unwrap();
            assert!(!crate::thumbnail_cache::is_valid(&uri, mtime, crate::thumbnail_cache::Size::Normal));
        }
        assert!(fs::metadata(&png).is_ok(), "the source stays");
    });
}

fn zip_of(path: &Path, items: &[(&str, Vec<u8>)]) {
    let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, data) in items {
        z.start_file(*n, opts).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

#[test]
fn bl1622_preview_archive_traversal_entries_never_write_outside_the_destination() {
    case("archive_traversal", || {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("evil.zip");
        zip_of(&archive, &[("../../escaped.txt", b"pwned".to_vec()), ("/abs/escaped2.txt", b"pwned".to_vec()), ("fine.txt", b"fine".to_vec())]);
        let dest = d.path().join("out/inner");
        let res = crate::archive_extract::extract(&archive, &dest, false);
        assert!(!d.path().join("escaped.txt").exists() && !d.path().join("out/escaped.txt").exists() && !Path::new("/abs/escaped2.txt").exists(), "nothing outside the destination");
        match res {
            Ok(rep) => assert!(rep.summary().to_lowercase().contains("skipped") || rep.summary().contains("unsafe"), "unsafe entries are reported: {}", rep.summary()),
            Err(e) => assert!(e.len() > 10 && !e.contains("panicked"), "{e}"),
        }
        let gate = crate::sandbox::gate_archive(&archive);
        assert!(gate.is_err(), "the gate refuses it before extraction");
        assert!(!gate.unwrap_err().is_empty());
    });
}

#[test]
fn bl1622_preview_a_zip_bomb_is_refused_with_a_sentence_and_leaves_nothing_behind() {
    case("zip_bomb", || {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bomb.zip");
        zip_of(&archive, &[("zeros.bin", vec![0u8; 24 << 20])]);
        let dest = d.path().join("out");
        let started = Instant::now();
        let err = crate::archive_extract::extract(&archive, &dest, false).unwrap_err();
        assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(3)));
        assert!(err.contains("zip bomb"), "{err}");
        assert!(fs::read_dir(&dest).map(|d| d.count()).unwrap_or(0) == 0, "the partial file was rolled back");
        assert!(crate::sandbox::gate_archive(&archive).is_err());
    });
}

// ---- recovery ------------------------------------------------------------------------------------------------------

fn trash_win() -> (tempfile::TempDir, PathBuf, Win) {
    let t = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(t.path().join("Trash"));
    let docs = t.path().join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("a.txt"), "a").unwrap();
    let w = Win::new(&docs);
    (t, docs, w)
}

#[test]
fn bl1622_recovery_trash_unsupported_asks_before_a_permanent_delete_and_names_the_reason() {
    case("trash_unsupported", || {
        use crate::capabilities::*;
        let (_t, docs, mut w) = trash_win();
        let place = docs.clone();
        set_override(Some(Box::new(move |p: &Path| p.starts_with(&place).then_some(ProviderKind::Sftp.capabilities()))));
        w.model.navigate_to(docs.to_str().unwrap());
        w.select("a.txt");
        w.key(111, false, false, false);
        let Some(crate::dialogs::ActiveDialog::PermanentDelete { reason, .. }) = &w.model.active_dialog else { panic!("a permanent-delete confirmation was expected") };
        assert!(reason.contains("no Trash") && reason.contains("cannot be recovered"), "{reason}");
        assert!(docs.join("a.txt").exists(), "nothing was deleted without asking");
        assert!(w.click(&Act::DeleteCancel));
        assert!(docs.join("a.txt").exists());
        set_override(None);
    });
}

#[test]
fn bl1622_recovery_a_restore_into_a_taken_name_comes_back_renamed_and_overwrites_nothing() {
    case("trash_collision", || {
        let (_t, docs, mut w) = trash_win();
        w.select("a.txt");
        w.key(111, false, false, false);
        fs::write(docs.join("a.txt"), "the newcomer").unwrap();
        w.model.navigate_to(crate::model::trash_files_dir().to_str().unwrap());
        w.select("a.txt");
        w.model.restore_selected_trash();
        assert_eq!(fs::read_to_string(docs.join("a.txt")).unwrap(), "the newcomer");
        assert_eq!(fs::read_to_string(docs.join("a (2).txt")).unwrap(), "a", "no data loss: both exist");
        assert!(w.model.op_notice.as_deref().unwrap_or("").contains("renamed"), "{:?}", w.model.op_notice);
    });
}

#[test]
fn bl1622_recovery_a_volume_without_snapshots_says_so_and_offers_no_restore() {
    case("snapshot_absent", || {
        let vol = tempfile::tempdir().unwrap();
        let f = vol.path().join("doc.txt");
        fs::write(&f, "now").unwrap();
        let list = crate::versions::list_versions(&f, vol.path(), None);
        assert!(!list.can_restore());
        assert_eq!(list.message(), "no versions available");
        assert_eq!(crate::versions::plan_restore(&list, 0, vol.path()).unwrap_err(), crate::versions::RestoreError::NoVersions);
        let notes = crate::versions::volume_notes(vol.path(), 1000);
        assert!(notes.iter().any(|n| n.contains("keeps no snapshots") && n.contains("cannot be undone")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("Trash: not supported")), "{notes:?}");
        assert_eq!(fs::read_to_string(&f).unwrap(), "now");
    });
}

#[test]
fn bl1622_recovery_a_restore_that_cannot_write_fails_readably_and_keeps_the_old_version() {
    case("restore_error", || {
        if is_root() {
            return;
        }
        let vol = tempfile::tempdir().unwrap();
        let snap = vol.path().join(".snapshots/1/snapshot");
        fs::create_dir_all(&snap).unwrap();
        fs::write(snap.join("doc.txt"), "old version").unwrap();
        let f = vol.path().join("doc.txt");
        fs::write(&f, "now").unwrap();
        let list = crate::versions::list_versions(&f, vol.path(), None);
        assert!(list.can_restore());
        let ro = vol.path().join("readonly");
        fs::create_dir(&ro).unwrap();
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o500)).unwrap();
        let plan = crate::versions::plan_restore(&list, 0, &ro).unwrap();
        let r = crate::versions::restore(&plan, None);
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
        let Err(crate::versions::RestoreError::Failed(msg)) = r else { panic!("expected a readable failure, got {r:?}") };
        assert!(msg.len() > 15 && !msg.contains("os error") && !msg.contains("panicked"), "{msg}");
        assert_eq!(fs::read_to_string(snap.join("doc.txt")).unwrap(), "old version", "the old version is still there");
        assert_eq!(fs::read_to_string(&f).unwrap(), "now");
    });
}

// ---- power ---------------------------------------------------------------------------------------------------------

#[test]
fn bl1622_power_suspend_during_a_copy_pauses_between_items_and_resumes_without_loss() {
    case("suspend_during_copy", || {
        let (_t, s, d) = tree();
        let files: Vec<_> = (0..5).map(|i| s.join(format!("p{i}.bin"))).collect();
        for (i, f) in files.iter().enumerate() {
            fs::write(f, vec![i as u8; 50_000]).unwrap();
        }
        let mut op = FileOperation::new(OpKind::Copy, files.clone(), d.clone(), ConflictPolicy::Ask);
        op.verify_content = true;
        let c = op.control.clone();
        op.on_item = Some(Box::new(move |i| {
            if i == 1 {
                c.pause(); // the lid closes
            }
        }));
        assert_eq!(op.run(&mut |_| {}), RunStatus::Paused);
        std::thread::sleep(Duration::from_millis(150)); // the machine sleeps; nothing moves
        assert_eq!(fs::read_dir(&d).unwrap().count(), 2, "no item started while paused");
        op.control.resume();
        assert_eq!(op.run(&mut |_| {}), RunStatus::Finished);
        assert!(op.report.is_clean() && op.report.done == 5, "{}", op.report.summary());
        for (i, f) in files.iter().enumerate() {
            assert_eq!(fs::read(d.join(f.file_name().unwrap())).unwrap(), vec![i as u8; 50_000]);
        }
    });
}

#[test]
fn bl1622_power_ejecting_a_usb_drive_that_is_in_use_names_the_application_and_changes_nothing() {
    case("usb_eject", || {
        let mount = tempfile::tempdir().unwrap();
        fs::write(mount.path().join("photo.jpg"), "data").unwrap();
        let mut holder = std::process::Command::new("sleep").arg("30").current_dir(mount.path()).spawn().expect("sleep starts");
        crate::drives::test_runner::install(vec![("unmount", Err("Error unmounting /dev/sdz1: target is busy"))]);
        let drive = crate::drives::Drive { label: "USB STICK".into(), mount_point: mount.path().to_path_buf(), total_bytes: 0, free_bytes: 0, is_removable: true, object_path: String::new(), is_mounted: true, device_path: "/dev/sdz1".into() };
        let out = crate::drives::eject_checked(&drive);
        let _ = holder.kill();
        let _ = holder.wait();
        let crate::drives::EjectOutcome::Busy(holders) = out else { panic!("a busy drive was expected: {out:?}") };
        assert!(holders.iter().any(|h| h.name == "sleep"), "{holders:?}");
        let lines = crate::eject::busy_lines(&drive.label, &holders);
        assert!(lines[0].contains("in use") && lines.iter().any(|l| l.contains("sleep")) && lines.last().unwrap().contains("retry"), "{lines:?}");
        assert_eq!(fs::read_to_string(mount.path().join("photo.jpg")).unwrap(), "data", "the files are untouched");
        let calls = crate::drives::test_runner::calls();
        assert!(!calls.iter().any(|c| c.first().map(|s| s.as_str()) == Some("power-off")), "the device is not powered off while busy: {calls:?}");
    });
}

#[test]
fn bl1622_power_a_low_battery_pauses_background_indexing_with_a_reason() {
    case("low_battery", || {
        use sankasi_files_index::policy::*;
        let sys = tempfile::tempdir().unwrap();
        let bat = sys.path().join("power_supply/BAT0");
        fs::create_dir_all(&bat).unwrap();
        for (f, v) in [("type", "Battery"), ("status", "Discharging"), ("capacity", "9")] {
            fs::write(bat.join(f), v).unwrap();
        }
        assert_eq!(pause_reason(&read_from(sys.path())), Some("low battery"));
        fs::write(bat.join("status"), "Charging").unwrap();
        assert_eq!(pause_reason(&read_from(sys.path())), None, "plugged in: no pause");
        fs::write(bat.join("status"), "Discharging").unwrap();
        fs::write(bat.join("capacity"), "80").unwrap();
        assert_eq!(pause_reason(&read_from(sys.path())), None, "a healthy battery: no pause");
        // a copy never depends on the battery state: it keeps its data safe
        let (_t, s, d) = tree();
        fs::write(s.join("a.txt"), "a").unwrap();
        assert!(run(OpKind::Copy, vec![s.join("a.txt")], &d, ConflictPolicy::Ask).report.is_clean());
    });
}

#[test]
fn bl1622_power_a_restart_does_not_repeat_a_scheduled_run_and_catches_up_a_missed_one_once() {
    case("restart", || {
        use crate::rules::{Filter, Plan, Rule, Safety, Trigger};
        use crate::scheduler::{Clock, Scheduler};
        use std::cell::Cell;
        use std::time::SystemTime;
        struct Fake(Cell<i64>);
        impl Clock for Fake {
            fn now(&self) -> i64 {
                self.0.get()
            }
            fn utc_offset(&self, _: i64) -> i64 {
                0
            }
        }
        fn epoch(y: i64, m: i64, d: i64, h: i64, mi: i64) -> i64 {
            let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
            let era = y2.div_euclid(400);
            let yoe = y2 - era * 400;
            let doy = (153 * m2 + 2) / 5 + d - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            (era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60
        }
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("Invoices");
        fs::create_dir(&folder).unwrap();
        let mut r = Rule { id: "weekly".into(), name: "Friday sort".into(), trigger: Trigger::Weekly { weekday: 4, hour: 18, minute: 0 }, folder: folder.clone(), filter: Filter::default(), plan: Plan::MoveToDateFolders { pattern: "YYYY/MM".into() }, safety: Safety::default(), paused: false, approval: None };
        let dry = r.dry_run(SystemTime::now());
        assert!(r.approve(&dry));
        let state = d.path().join("state.json");
        let reports = d.path().join("reports");
        let clock = Fake(Cell::new(epoch(2026, 11, 27, 17, 0)));
        let first = Scheduler::at(state.clone(), reports.clone());
        assert!(first.tick(&[r.clone()], &clock).is_empty());
        let may = epoch(2026, 5, 10, 12, 0);
        fs::write(folder.join("a.pdf"), "a").unwrap();
        filetime::set_file_mtime(folder.join("a.pdf"), filetime::FileTime::from_unix_time(may as i64, 0)).unwrap();
        clock.0.set(epoch(2026, 11, 27, 18, 1));
        assert_eq!(first.tick(&[r.clone()], &clock).len(), 1);
        drop(first); // the session ends: restart
        let second = Scheduler::at(state.clone(), reports.clone());
        clock.0.set(epoch(2026, 11, 27, 18, 5));
        assert!(second.tick(&[r.clone()], &clock).is_empty(), "the restart does not run it twice");
        fs::write(folder.join("b.pdf"), "b").unwrap();
        filetime::set_file_mtime(folder.join("b.pdf"), filetime::FileTime::from_unix_time(may as i64, 0)).unwrap();
        clock.0.set(epoch(2026, 12, 14, 9, 0));
        assert_eq!(second.tick(&[r.clone()], &clock).len(), 1, "the missed Fridays run once");
        assert!(folder.join("2026/05/a.pdf").exists() && folder.join("2026/05/b.pdf").exists(), "no data loss");
    });
}

// ---- accessibility -------------------------------------------------------------------------------------------------

#[test]
fn bl1622_a11y_screen_reader_every_control_and_every_file_has_a_name_and_a_role() {
    case("screen_reader", || {
        use crate::{a11y_tree, focusnav::FilesFocus, sidebar::Sidebar, toolbar::Toolbar, view::ContentView};
        use sankasi_toolkit::{icons::IconCache, render::Renderer, text::FontCache};
        let t = tempfile::tempdir().unwrap();
        for n in ["alpha.txt", "beta.txt", "gamma.txt"] {
            fs::write(t.path().join(n), n).unwrap();
        }
        let mut model = crate::model::FileModel::new();
        model.navigate_to(t.path().to_str().unwrap());
        let content = ContentView::new();
        let mut frame = Renderer::new(1200, 760);
        crate::draw_frame(&mut frame, &sankasi_ui::theme::Theme::dark(), &mut FontCache::new(13.0), &mut IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &content);
        let mut focus = FilesFocus::new();
        focus.sync();
        let tree = a11y_tree::tree(&model, &content, &focus, frame.size(), &crate::sidebar::Sidebar::new());
        assert!(!tree.nodes.is_empty());
        for n in &tree.nodes {
            assert!(!n.name.trim().is_empty(), "node {:?} has no accessible name", n.key);
        }
        for f in ["alpha.txt", "beta.txt", "gamma.txt"] {
            assert!(tree.nodes.iter().any(|n| n.key.starts_with("file:") && n.name == f), "{f} is exposed to the screen reader");
        }
        // every painted control can be described with a role and a name
        for hit in crate::controls::all() {
            let (_role, name) = crate::focusnav::describe(&hit.act);
            assert!(!name.trim().is_empty(), "{:?}", hit.act);
        }
    });
}

#[test]
fn bl1622_a11y_text_at_200_percent_keeps_every_control_inside_the_window_and_clickable() {
    case("font_200", || {
        let t = tempfile::tempdir().unwrap();
        many(t.path(), 8);
        let mut w = Win::new(t.path());
        w.text_scale(2.0);
        w.draw();
        assert_eq!(crate::view::list_row_h(), 56, "rows grow with the text (BL5285: 28 px base)");
        let hits = crate::controls::all();
        assert!(!hits.is_empty());
        for h in &hits {
            assert!(h.x >= 0 && h.y >= 0 && h.w > 0 && h.h > 0 && h.x + h.w <= W as i32 && h.y + h.h <= H as i32, "{:?} leaves the window: {},{} {}x{}", h.act, h.x, h.y, h.w, h.h);
        }
        assert!(w.click(&Act::SortCycle), "the sort control still works at 200%");
        w.text_scale(1.0);
    });
}

#[test]
fn bl1622_a11y_right_to_left_names_are_isolated_keep_their_order_and_copy_intact() {
    case("rtl", || {
        let (_t, s, d) = tree();
        let name = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}-\u{645}\u{631}\u{62d}\u{628}\u{627}.txt";
        fs::write(s.join(name), "rtl").unwrap();
        let shown = crate::names::shown(name);
        assert!(shown.starts_with(crate::names::FSI) && shown.ends_with(crate::names::PDI), "isolated so it cannot reorder its neighbours");
        let line = crate::names::display_path(&s.join(name));
        assert!(line.starts_with("/") && line.find("src").unwrap() < line.find('\u{5e9}').unwrap(), "{line:?}: the order of the parts is the order on disk");
        let op = run(OpKind::Copy, vec![s.join(name)], &d, ConflictPolicy::Ask);
        assert!(op.report.is_clean());
        assert_eq!(fs::read_to_string(d.join(name)).unwrap(), "rtl");
        let e = OpError::from_io(&std::io::Error::from_raw_os_error(libc::EACCES), &s.join(name));
        assert!(e.human_message().contains(name));
        // listed with the exact name (painting an RTL name loads fallback fonts, which takes seconds: the pixel check
        // is left to the font tests so this case stays inside the watchdog)
        let mut m = crate::model::FileModel::new();
        m.navigate_to(d.to_str().unwrap());
        assert_eq!(m.entries().len(), 1);
        assert_eq!(m.entries()[0].name, name);
    });
}

#[test]
fn bl1622_a11y_keyboard_only_a_file_can_be_copied_into_a_folder_without_the_pointer() {
    case("keyboard_only", || {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(t.path().join("dest")).unwrap();
        fs::write(t.path().join("a.txt"), "kb").unwrap();
        let mut w = Win::new(t.path());
        assert_eq!(w.model.entries()[0].name, "dest", "folders first");
        w.key(108, false, false, false); // Down: first row (dest)
        w.key(108, false, false, false); // Down: a.txt
        assert_eq!(w.model.selected_entry().map(|e| e.name.clone()), Some("a.txt".to_string()));
        w.key(46, false, true, false); // Ctrl+C
        w.key(103, false, false, false); // Up: dest
        w.key(28, false, false, false); // Enter: open it
        assert!(w.model.current_path_str().ends_with("dest"), "{}", w.model.current_path_str());
        w.key(47, false, true, false); // Ctrl+V
        assert_eq!(fs::read_to_string(t.path().join("dest/a.txt")).unwrap(), "kb");
        assert!(t.path().join("a.txt").exists(), "a copy leaves the original");
    });
}
