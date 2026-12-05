use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume, VolumeKind};
use sankasi_files_index::store::Store;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn write(p: &std::path::Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

#[test]
fn bl1599_indexes_only_allowed_files_and_fts_finds_filenames() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write(&r.join("docs/invoice_march.pdf"), "total due");
    write(&r.join("docs/notes.txt"), "hello world");
    write(&r.join("node_modules/pkg/index.js"), "ignored");
    write(&r.join("secret/hidden.txt"), "no permission");
    fs::set_permissions(r.join("secret"), fs::Permissions::from_mode(0o000)).unwrap();

    let store = Store::open_memory().unwrap();
    let rep = scan_volume(&store, &Volume::local(r), &ScanConfig::default()).unwrap();
    fs::set_permissions(r.join("secret"), fs::Permissions::from_mode(0o755)).unwrap();

    let paths = store.all_paths().unwrap();
    assert!(paths.iter().any(|p| p.ends_with("docs/invoice_march.pdf")));
    assert!(paths.iter().any(|p| p.ends_with("docs/notes.txt")));
    assert!(!paths.iter().any(|p| p.contains("node_modules")), "ignored dir must not be indexed: {paths:?}");
    assert!(!paths.iter().any(|p| p.contains("secret")), "no-permission dir must not be indexed: {paths:?}");
    assert!(rep.skipped_ignored >= 1 && rep.skipped_unreadable >= 1);

    let hits = store.search_names("invoice").unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].ends_with("docs/invoice_march.pdf"));
    assert_eq!(store.search_names("march").unwrap().len(), 1, "tokens inside file names are searchable");
    assert!(store.search_names("zzzz").unwrap().is_empty());
}

#[test]
fn bl1599_remote_and_private_volumes_skipped_unless_opted_in() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("remote_report.txt"), "x");
    for kind in [VolumeKind::Remote, VolumeKind::Private] {
        let store = Store::open_memory().unwrap();
        let mut vol = Volume { root: t.path().to_path_buf(), kind, opt_in: false };
        let rep = scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
        assert!(rep.volume_skipped);
        assert_eq!(store.count().unwrap(), 0);
        vol.opt_in = true;
        let rep = scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
        assert!(!rep.volume_skipped);
        assert_eq!(store.search_names("remote_report").unwrap().len(), 1);
    }
}

#[test]
fn bl1599_rescan_purges_vanished_files_and_store_persists_on_disk() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("data/alpha.txt"), "alpha");
    write(&t.path().join("data/beta.txt"), "beta");
    let dbp = tempfile::NamedTempFile::new().unwrap();
    let store = Store::open(dbp.path()).unwrap();
    let vol = Volume::local(t.path().join("data"));
    scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
    assert_eq!(store.search_names("alpha").unwrap().len(), 1);
    fs::remove_file(t.path().join("data/beta.txt")).unwrap();
    let rep = scan_volume(&store, &vol, &ScanConfig::default()).unwrap();
    assert_eq!(rep.removed, 1);
    drop(store);
    let reopened = Store::open(dbp.path()).unwrap();
    assert!(reopened.search_names("beta").unwrap().is_empty());
    assert_eq!(reopened.search_names("alpha").unwrap().len(), 1);
}
