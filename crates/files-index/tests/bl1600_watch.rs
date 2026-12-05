use sankasi_files_index::scan::{ScanConfig, Volume};
use sankasi_files_index::store::Store;
use sankasi_files_index::watch::Watcher;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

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

fn setup(cap: usize) -> (tempfile::TempDir, Store, Watcher) {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("sub")).unwrap();
    fs::write(t.path().join("sub/old.txt"), "old").unwrap();
    let store = Store::open_memory().unwrap();
    let w = Watcher::new(&store, vec![Volume::local(t.path())], ScanConfig::default(), cap).unwrap();
    (t, store, w)
}

#[test]
fn bl1600_queue_overflow_with_5000_files_converges_in_one_rescan() {
    let (t, store, mut w) = setup(16);
    for i in 0..5000 {
        fs::write(t.path().join(format!("burst_{i:04}.txt")), "x").unwrap();
    }
    let rep = w.pump(&store).unwrap();
    assert!(rep.overflowed, "a 16-event queue must overflow under 5000 files");
    assert_eq!(rep.rescans, 1, "exactly one reconciling rescan");
    assert_eq!(stored(&store), disk(t.path()), "store must equal the filesystem after one rescan");
    assert_eq!(store.search_names("burst_4999").unwrap().len(), 1);
    // Back to incremental operation afterwards.
    fs::write(t.path().join("after.txt"), "x").unwrap();
    let rep = w.pump(&store).unwrap();
    assert!(!rep.overflowed && rep.applied >= 1);
    assert!(store.contains(&t.path().join("after.txt")).unwrap());
}

#[test]
fn bl1600_rename_and_delete_are_reflected() {
    let (t, store, mut w) = setup(1024);
    fs::rename(t.path().join("sub/old.txt"), t.path().join("sub/renamed.txt")).unwrap();
    fs::write(t.path().join("gone.txt"), "x").unwrap();
    w.pump(&store).unwrap();
    assert!(store.contains(&t.path().join("gone.txt")).unwrap());
    fs::remove_file(t.path().join("gone.txt")).unwrap();
    let rep = w.pump(&store).unwrap();
    assert!(!rep.overflowed);
    assert!(!store.contains(&t.path().join("sub/old.txt")).unwrap(), "old name removed");
    assert!(store.contains(&t.path().join("sub/renamed.txt")).unwrap(), "new name added");
    assert!(!store.contains(&t.path().join("gone.txt")).unwrap(), "deleted file removed");
    assert_eq!(stored(&store), disk(t.path()));
    // Renaming a directory moves its subtree.
    fs::rename(t.path().join("sub"), t.path().join("moved")).unwrap();
    w.pump(&store).unwrap();
    assert_eq!(stored(&store), disk(t.path()));
}

#[test]
fn bl1600_new_nested_directory_files_are_picked_up() {
    let (t, store, mut w) = setup(1024);
    let before = w.watch_count();
    fs::create_dir_all(t.path().join("a/b")).unwrap();
    fs::write(t.path().join("a/b/early.txt"), "created before the watch existed").unwrap();
    w.pump(&store).unwrap();
    assert!(store.contains(&t.path().join("a/b/early.txt")).unwrap());
    assert_eq!(w.watch_count(), before + 2, "watches added for a and a/b");
    fs::write(t.path().join("a/b/late.txt"), "x").unwrap();
    w.pump(&store).unwrap();
    assert!(store.contains(&t.path().join("a/b/late.txt")).unwrap(), "new watch delivers later events");
    assert_eq!(stored(&store), disk(t.path()));
}

#[test]
fn bl1600_mount_change_triggers_reconciling_rescan() {
    let (t, store, mut w) = setup(1024);
    // Simulate a change the watcher missed entirely (no event delivered), then a mount-change notice.
    store.upsert(&sankasi_files_index::store::FileRecord { path: t.path().join("phantom.txt"), name: "phantom.txt".into(), root: t.path().to_string_lossy().into_owned(), ..Default::default() }, 1).unwrap();
    w.mark_mount_changed();
    let rep = w.pump(&store).unwrap();
    assert_eq!(rep.rescans, 1);
    assert!(!store.contains(&t.path().join("phantom.txt")).unwrap(), "rescan purges rows not on disk");
}

// ---- BL2138: real index overflow recovery (files-browser-ux.txt p.17) ----

#[test]
fn bl2138_overflow_recovery_converges_within_30s_with_no_duplicates() {
    let (t, store, mut w) = setup(8); // deliberately tiny queue to force overflow
    let start = std::time::Instant::now();

    // Create 5000 files quickly to overflow the inotify queue.
    for i in 0..5000 {
        fs::write(t.path().join(format!("f_{i:05}.txt")), "x").unwrap();
    }

    // Pump until converged or 30 s elapsed.
    let deadline = std::time::Duration::from_secs(30);
    let mut saw_overflow = false;
    loop {
        let rep = w.pump(&store).unwrap();
        if rep.overflowed {
            saw_overflow = true;
        }
        // Check convergence: store count equals filesystem count.
        let disk_count = disk(t.path()).len();
        let store_count = stored(&store).len();
        if store_count == disk_count && saw_overflow {
            break;
        }
        assert!(
            start.elapsed() < deadline,
            "BL2138: index did not converge within 30 s (disk={disk_count}, store={store_count})"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    assert!(saw_overflow, "BL2138: overflow must have been detected");

    // Assert no duplicates: every path appears exactly once.
    let paths = store.all_paths().unwrap();
    let unique: BTreeSet<String> = paths.iter().cloned().collect();
    assert_eq!(
        paths.len(),
        unique.len(),
        "BL2138: index must contain no duplicate paths ({} total, {} unique)",
        paths.len(),
        unique.len()
    );

    // Final equality check.
    assert_eq!(stored(&store), disk(t.path()), "BL2138: store must equal filesystem after recovery");
}
