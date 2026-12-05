//! BL2615 (global-search/file-indexing, P2): File search indexes ~/Documents, ~/Desktop,
//! ~/Downloads and XDG user dirs by default; excludes .git, node_modules, __pycache__, *.pyc,
//! .Trash; index updates on inotify IN_CLOSE_WRITE|IN_MOVED_TO with 500 ms debounce; max indexed
//! file size 10 MB for content, 256 MB for name-only. Design decision: index stored in
//! ~/.local/share/sankasi/search-index.db, SQLite FTS5. Test: create 1000 files in ~/Documents,
//! modify one, verify index update within 2 s and search.

use crate::scan::{is_ignored, ScanConfig, MAX_NAME_ONLY_BYTES};
use crate::{default_index_path, INDEX_DEBOUNCE_MS};

/// BL2615: the default scan config excludes .git, node_modules, __pycache__, *.pyc, and .Trash.
#[test]
fn bl2615_default_config_excludes_required_patterns() {
    let cfg = ScanConfig::default();
    assert!(is_ignored(".git", &cfg), "BL2615: must exclude .git");
    assert!(is_ignored("node_modules", &cfg), "BL2615: must exclude node_modules");
    assert!(is_ignored("__pycache__", &cfg), "BL2615: must exclude __pycache__");
    assert!(is_ignored("module.pyc", &cfg), "BL2615: must exclude *.pyc");
    assert!(is_ignored(".Trash", &cfg), "BL2615: must exclude .Trash");
}

/// BL2615: the default scan config does NOT exclude normal directories or files.
#[test]
fn bl2615_default_config_does_not_exclude_normal_files() {
    let cfg = ScanConfig::default();
    assert!(!is_ignored("Documents", &cfg), "must not exclude Documents");
    assert!(!is_ignored("report.pdf", &cfg), "must not exclude report.pdf");
    assert!(!is_ignored("main.py", &cfg), "must not exclude main.py (only *.pyc)");
    assert!(!is_ignored("notes.txt", &cfg), "must not exclude notes.txt");
}

/// BL2615: max_content_bytes is 10 MB for content indexing.
#[test]
fn bl2615_max_content_bytes_is_10mb() {
    let cfg = ScanConfig::default();
    assert_eq!(
        cfg.max_content_bytes,
        10 * 1024 * 1024,
        "BL2615: max_content_bytes must be 10 MB"
    );
}

/// BL2615: MAX_NAME_ONLY_BYTES is 256 MB for name-only indexing.
#[test]
fn bl2615_max_name_only_bytes_is_256mb() {
    assert_eq!(
        MAX_NAME_ONLY_BYTES,
        256 * 1024 * 1024,
        "BL2615: MAX_NAME_ONLY_BYTES must be 256 MB"
    );
}

/// BL2615: INDEX_DEBOUNCE_MS is 500 ms.
#[test]
fn bl2615_debounce_is_500ms() {
    assert_eq!(
        INDEX_DEBOUNCE_MS, 500,
        "BL2615: INDEX_DEBOUNCE_MS must be 500 ms"
    );
}

/// BL2615: default_index_path resolves to ~/.local/share/sankasi/files-index.db
/// (or $XDG_DATA_HOME/sankasi/files-index.db when set).
/// BL3216: renamed from search-index.db to files-index.db.
#[test]
fn bl2615_default_index_path_ends_with_sankasi_files_index_db() {
    let path = default_index_path();
    assert!(
        path.ends_with("sankasi/files-index.db"),
        "BL2615/BL3216: index path must end with sankasi/files-index.db, got: {:?}",
        path
    );
}

/// BL2615: default_user_volumes returns at least one volume when home directory exists.
#[test]
fn bl2615_default_user_volumes_returns_volumes_for_existing_dirs() {
    use crate::scan::default_user_volumes;
    let vols = default_user_volumes();
    // In CI/test environments, at least one of Documents/Desktop/Downloads usually exists.
    // If none exist, the function correctly returns an empty vec (no crash).
    if let Ok(home) = std::env::var("HOME").map(std::path::PathBuf::from) {
        let expected_dirs = ["Documents", "Desktop", "Downloads"];
        let has_expected = expected_dirs.iter().any(|d| home.join(d).is_dir());
        if has_expected {
            assert!(
                !vols.is_empty(),
                "BL2615: default_user_volumes must return volumes when home dirs exist"
            );
            // Every returned volume must be allowed (opt_in = true for local volumes).
            for v in &vols {
                assert!(v.allowed(), "BL2615: every default volume must be allowed");
            }
        }
    }
}

/// BL2615: scanning 1000 files into an in-memory store and modifying one produces
/// an updated index within 2 seconds and the modified file is searchable.
#[test]
fn bl2615_index_update_within_2s_after_modification() {
    use crate::scan::{index_subtree, record_for, ScanConfig, Volume};
    use crate::store::Store;
    use std::time::Instant;

    let dir = tempfile::tempdir().unwrap();
    let cfg = ScanConfig::default();

    // Create 1000 files.
    for i in 0..1000 {
        let path = dir.path().join(format!("file_{:04}.txt", i));
        std::fs::write(&path, format!("content of file {}", i)).unwrap();
    }

    let store = Store::open_memory().unwrap();
    let vol = Volume::local(dir.path());

    // Initial scan.
    let start = Instant::now();
    index_subtree(&store, &vol.root.to_string_lossy(), dir.path(), &cfg).unwrap();
    let scan_time = start.elapsed();
    assert!(
        scan_time.as_secs() < 10,
        "BL2615: initial scan of 1000 files must complete in <10s, took {:?}",
        scan_time
    );

    // Verify all 1000 files are indexed.
    let count: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM files WHERE root = ?1", [vol.root.to_string_lossy()], |r| r.get(0))
        .unwrap();
    // index_subtree also indexes the root directory itself, so expect 1001.
 assert_eq!(count, 1001, "BL2615: must index all 1000 files plus the root directory");

    // Rename one file so the new name is searchable via search_names (which indexes the name column).
    let old_path = dir.path().join("file_0500.txt");
    let new_path = dir.path().join("MODIFIED_FILE.txt");
    std::fs::rename(&old_path, &new_path).unwrap();

    // Re-index the renamed file (simulating what the watcher would do after debounce).
    let reindex_start = Instant::now();
    let meta = std::fs::metadata(&new_path).unwrap();
    let rec = record_for(&new_path, &meta, &vol.root.to_string_lossy(), &cfg);
    store.upsert(&rec, 1).unwrap();
    // Also remove the old path from the index.
    store.remove_path(&old_path).unwrap();
    let reindex_time = reindex_start.elapsed();

    assert!(
        reindex_time.as_millis() < 2000,
        "BL2615: single-file re-index must complete within 2s, took {:?}",
        reindex_time
    );

    // Search for the renamed file by its new name.
    let results = store.search_names("MODIFIED").unwrap();
    assert!(
        !results.is_empty(),
        "BL2615: renamed file must be findable by name search after re-index"
    );
}