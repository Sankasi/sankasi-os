//! BL1609, closing the loop: provenance is recorded by the live system. Browser xattrs are read, new files in
//! the Downloads folder are adopted by the index watcher, and files Files copies in from a remote location
//! get their origin.
use crate::index_service::IndexService;
use crate::model::FileModel;
use crate::provenance;
use serial_test::serial;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

fn dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(15), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn browser_origin_xattrs_are_read_as_provenance() {
    let d = dir();
    let f = d.path().join("report.pdf");
    fs::write(&f, "x").unwrap();
    assert!(provenance::read(&f).origin.is_none());
    provenance::set_xattr(&f, "user.xdg.referrer.url", b"https://example.org/page").unwrap();
    let o = provenance::read(&f).origin.expect("referrer alone is an origin");
    assert_eq!((o.app.as_str(), o.url.as_deref()), ("Web browser", Some("https://example.org/page")));
    provenance::set_xattr(&f, "user.xdg.origin.url", b"https://example.org/report.pdf").unwrap();
    let o = provenance::read(&f).origin.unwrap();
    assert_eq!(o.url.as_deref(), Some("https://example.org/report.pdf"), "the origin url wins over the referrer");
    assert!(o.time > 1_700_000_000);
    let rows = provenance::inspector_rows(&f);
    assert!(rows.iter().any(|(k, v)| k == "Origin" && v.contains("https://example.org/report.pdf")), "{rows:?}");
}

#[test]
#[serial]
fn the_index_watcher_adopts_new_downloads_and_quarantines_launchable_ones() {
    let root = dir();
    let downloads = root.path().join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(root.path().join("elsewhere.sh"), "#!/bin/sh\n").unwrap();
    let log = root.path().join("audit.log");
    crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", &log);
    let dbdir = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap();
    let svc = IndexService::start_full(dbdir.path().join("i.sqlite3"), vec![root.path().to_path_buf()], sys.path().to_path_buf(), Some(downloads.clone()));
    wait_for("the first scan", || svc.ready());

    // A browser writes the download under a temporary name, sets its xattrs, then renames it into place.
    for (name, body, mode) in [("setup.sh", &b"#!/bin/sh\necho hi\n"[..], 0o755), ("photo.png", &b"not really a png"[..], 0o644)] {
        let tmp = downloads.join(format!("{name}.crdownload"));
        fs::write(&tmp, body).unwrap();
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).unwrap();
        provenance::set_xattr(&tmp, "user.xdg.origin.url", format!("https://example.com/{name}").as_bytes()).unwrap();
        fs::rename(&tmp, downloads.join(name)).unwrap();
    }
    let script = downloads.join("setup.sh");
    let photo = downloads.join("photo.png");
    wait_for("the script to be adopted", || provenance::is_quarantined(&script));
    wait_for("the photo to be adopted", || provenance::read(&photo).origin.is_some_and(|o| o.app == "Web browser"));
    let s = provenance::read(&script);
    assert_eq!(s.origin.unwrap().url.as_deref(), Some("https://example.com/setup.sh"));
    assert!(!provenance::read(&photo).quarantined, "an image keeps its origin without quarantine");
    assert!(!downloads.join("setup.sh.crdownload").exists());
    // Not in Downloads: untouched.
    assert!(provenance::read(&root.path().join("elsewhere.sh")).origin.is_none());
    let audit = fs::read_to_string(&log).unwrap();
    assert!(audit.contains("received+quarantined") && audit.contains("setup.sh"), "{audit}");
    svc.stop();
    crate::tenv::remove_var("SANKASI_FILES_AUDIT_LOG");
}

#[test]
#[serial]
fn files_copied_in_from_a_remote_location_get_their_origin() {
    let log_dir = dir();
    crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", log_dir.path().join("audit.log"));
    let home = crate::tenv::var("HOME").unwrap();
    let remote = std::path::PathBuf::from(home).join(".local/share/sankasi-files/sshfs/box/docs");
    fs::create_dir_all(&remote).unwrap();
    fs::write(remote.join("deploy.sh"), "#!/bin/sh\n").unwrap();
    fs::write(remote.join("notes.txt"), "notes").unwrap();
    let dest = dir();

    // The synchronous paste path.
    let mut model = FileModel::new();
    model.navigate_to(dest.path().to_str().unwrap());
    model.set_clipboard_for_test(vec![remote.join("deploy.sh"), remote.join("notes.txt")]);
    model.paste();
    model.poll_transfer();
    let script = provenance::read(&dest.path().join("deploy.sh"));
    let o = script.origin.expect("copied script has an origin");
    assert_eq!(o.app, "Files (copied from SFTP box)");
    assert_eq!(o.url.as_deref(), Some("sftp://box/docs/deploy.sh"));
    assert!(script.quarantined, "a script copied from a remote location is quarantined");
    let notes = provenance::read(&dest.path().join("notes.txt"));
    assert!(notes.origin.is_some() && !notes.quarantined);

    // The background transfer path.
    let dest2 = dir();
    let mut model = FileModel::new();
    model.enable_background_transfers();
    model.navigate_to(dest2.path().to_str().unwrap());
    model.set_clipboard_for_test(vec![remote.join("deploy.sh")]);
    model.paste();
    wait_for("the transfer", || {
        model.poll_transfer();
        model.entries().iter().any(|e| e.name == "deploy.sh") && provenance::read(&dest2.path().join("deploy.sh")).origin.is_some()
    });
    assert!(provenance::is_quarantined(&dest2.path().join("deploy.sh")));

    // A local copy is not given an origin.
    let local = dir();
    fs::write(local.path().join("mine.txt"), "m").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dest.path().to_str().unwrap());
    model.set_clipboard_for_test(vec![local.path().join("mine.txt")]);
    model.paste();
    model.poll_transfer();
    assert!(dest.path().join("mine.txt").exists() && provenance::read(&dest.path().join("mine.txt")).origin.is_none());
    crate::tenv::remove_var("SANKASI_FILES_AUDIT_LOG");
}
