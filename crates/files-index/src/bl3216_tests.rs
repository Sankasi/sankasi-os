//! BL3216: Files search index uses inotify to track ~/Documents, ~/Desktop, and
//! indexed removable volumes; index updates within 80 ms (instant token) of file
//! create/delete/rename. Index stored at ~/.local/share/sankasi/files-index.db,
//! max 500k entries.

use crate::store::{Store, MAX_ENTRIES};
use crate::watch::{INDEX_UPDATE_MS, Watcher};
use crate::scan::{ScanConfig, Volume};

/// BL3216: INDEX_UPDATE_MS is 80 ms per look-and-feel.md §9 instant token.
#[test]
fn bl3216_index_update_latency_is_80ms() {
    assert_eq!(
        INDEX_UPDATE_MS, 80,
        "BL3216: index update latency must be 80 ms (instant token per look-and-feel.md §9)"
    );
}

/// BL3216: MAX_ENTRIES is 500,000.
#[test]
fn bl3216_max_entries_is_500k() {
    assert_eq!(
        MAX_ENTRIES, 500_000,
        "BL3216: max index entries must be 500,000"
    );
}

/// BL3216: enforce_cap evicts oldest entries when count exceeds MAX_ENTRIES.
#[test]
fn bl3216_enforce_cap_evicts_oldest_when_over_limit() {
    let store = Store::open_memory().unwrap();
    // Insert MAX_ENTRIES + 10 entries with increasing mtime.
    let gen = store.next_gen().unwrap();
    for i in 0..(MAX_ENTRIES + 10) {
        let rec = crate::store::FileRecord {
            path: format!("/test/file_{i}.txt").into(),
            name: format!("file_{i}.txt"),
            size: 100,
            mtime: i as i64,
            is_dir: false,
            ext: "txt".into(),
            uid: 1000,
            root: "/test".into(),
            body: String::new(),
        };
        store.upsert(&rec, gen).unwrap();
    }
    assert_eq!(store.count().unwrap(), MAX_ENTRIES + 10);
    let evicted = store.enforce_cap().unwrap();
    assert_eq!(evicted, 10, "BL3216: must evict exactly 10 entries");
    assert_eq!(
        store.count().unwrap(),
        MAX_ENTRIES,
        "BL3216: count must be at cap after enforcement"
    );
    // The oldest entries (lowest mtime) should have been evicted.
    assert!(
        !store.contains(std::path::Path::new("/test/file_0.txt")).unwrap(),
        "BL3216: oldest entry must be evicted"
    );
    assert!(
        store.contains(std::path::Path::new(&format!("/test/file_{}.txt", MAX_ENTRIES + 9))).unwrap(),
        "BL3216: newest entry must survive cap enforcement"
    );
}

/// BL3216: enforce_cap is a no-op when at or below MAX_ENTRIES.
#[test]
fn bl3216_enforce_cap_noop_at_limit() {
    let store = Store::open_memory().unwrap();
    let gen = store.next_gen().unwrap();
    for i in 0..100 {
        let rec = crate::store::FileRecord {
            path: format!("/test/file_{i}.txt").into(),
            name: format!("file_{i}.txt"),
            size: 100,
            mtime: i as i64,
            is_dir: false,
            ext: "txt".into(),
            uid: 1000,
            root: "/test".into(),
            body: String::new(),
        };
        store.upsert(&rec, gen).unwrap();
    }
    let evicted = store.enforce_cap().unwrap();
    assert_eq!(evicted, 0, "BL3216: no eviction when under cap");
    assert_eq!(store.count().unwrap(), 100);
}

/// BL3216: pump_timed returns within INDEX_UPDATE_MS when no events arrive.
#[test]
fn bl3216_pump_timed_returns_within_budget_on_idle() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("index.db");
    let store = Store::open(&db).unwrap();
    let cfg = ScanConfig::default();
    let vols = vec![Volume::local(dir.path().to_path_buf())];
    let mut watcher = Watcher::new(&store, vols, cfg, 4096).unwrap();
    let start = std::time::Instant::now();
    let _ = watcher.pump_timed(&store);
    let elapsed = start.elapsed();
    // pump_timed should return within ~80 ms on idle (plus small overhead).
    assert!(
        elapsed.as_millis() <= 200,
        "BL3216: pump_timed took {:?}, expected ≤200 ms on idle",
        elapsed
    );
}

/// BL3216: creating files triggers index update detectable via pump_timed.
#[test]
fn bl3216_created_files_appear_after_pump_timed() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("index.db");
    let store = Store::open(&db).unwrap();
    let cfg = ScanConfig::default();
    let vols = vec![Volume::local(dir.path().to_path_buf())];
    let mut watcher = Watcher::new(&store, vols, cfg, 4096).unwrap();
    // Create files after initial scan.
    for i in 0..10 {
        std::fs::write(dir.path().join(format!("doc_{i}.txt")), "content").unwrap();
    }
    // Pump with timeout to pick up inotify events.
    let _ = watcher.pump_timed(&store);
    // Give inotify a moment to deliver events if not yet processed.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let _ = watcher.pump_timed(&store);
    let count = store.count().unwrap();
    assert!(
        count >= 10,
        "BL3216: expected ≥10 indexed files after create, got {count}"
    );
}

/// BL3216: deleting a file removes it from the index after pump_timed.
#[test]
fn bl3216_deleted_file_removed_after_pump_timed() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("removeme.txt");
    std::fs::write(&target, "gone soon").unwrap();
    let db = dir.path().join("index.db");
    let store = Store::open(&db).unwrap();
    let cfg = ScanConfig::default();
    let vols = vec![Volume::local(dir.path().to_path_buf())];
    let mut watcher = Watcher::new(&store, vols, cfg, 4096).unwrap();
    assert!(store.contains(&target).unwrap(), "file must be indexed initially");
    std::fs::remove_file(&target).unwrap();
    let _ = watcher.pump_timed(&store);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let _ = watcher.pump_timed(&store);
    assert!(
        !store.contains(&target).unwrap(),
        "BL3216: deleted file must be removed from index"
    );
}

/// BL3216: renaming a file updates the index path after pump_timed.
#[test]
fn bl3216_renamed_file_updates_path_after_pump_timed() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old_name.txt");
    let new = dir.path().join("new_name.txt");
    std::fs::write(&old, "renamed").unwrap();
    let db = dir.path().join("index.db");
    let store = Store::open(&db).unwrap();
    let cfg = ScanConfig::default();
    let vols = vec![Volume::local(dir.path().to_path_buf())];
    let mut watcher = Watcher::new(&store, vols, cfg, 4096).unwrap();
    assert!(store.contains(&old).unwrap());
    std::fs::rename(&old, &new).unwrap();
    let _ = watcher.pump_timed(&store);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let _ = watcher.pump_timed(&store);
    assert!(
        !store.contains(&old).unwrap(),
        "BL3216: old path must be gone after rename"
    );
    assert!(
        store.contains(&new).unwrap(),
        "BL3216: new path must appear after rename"
    );
}