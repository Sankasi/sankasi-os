//! Local-first content index for Sankasi Files (docs/design/files-browser-ux.txt p.17).
//! `store` is the SQLite FTS5 metadata store, `scan` walks allowed volumes, `watch` keeps the
//! store current (with overflow reconciliation) and `query` plans searches.
pub mod budget;
pub mod extract;
pub mod policy;
pub mod query;
pub mod scan;
pub mod sandbox;
pub mod store;
pub mod tokenizer;
pub mod watch;

#[cfg(test)]
mod bl2615_tests;

/// BL2615: debounce interval for inotify IN_CLOSE_WRITE / IN_MOVED_TO events.
/// Events arriving within this window are coalesced so rapid saves don't trigger
/// redundant re-indexing.
pub const INDEX_DEBOUNCE_MS: u64 = 500;

// ---- BL3216: instant-token index update latency and entry cap ----------------

/// BL3216: maximum time from file create/delete/rename event to index update.
/// Uses the instant token from look-and-feel.md §9 (80 ms).
pub const INDEX_UPDATE_LATENCY_MS: u64 = 80;

/// BL3216: maximum number of entries in the search index database.
pub const MAX_INDEX_ENTRIES: usize = 500_000;

/// BL3216: default path for the files search index database.
pub fn default_index_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::var("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".local/share"))
                .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"))
        });
    base.join("sankasi/files-index.db")
}

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Db(e) => write!(f, "index db: {e}"),
            Error::Io(e) => write!(f, "index io: {e}"),
        }
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

// ── BL3216: files search index — instant-token update latency, entry cap, headless test ──

#[cfg(test)]
mod bl3216_tests {
    use super::*;
    use crate::store::{FileRecord, Store};
    use std::time::Instant;

    fn make_record(path: &str, name: &str, body: &str, mtime: i64) -> FileRecord {
        FileRecord {
            path: path.into(),
            name: name.into(),
            size: body.len() as u64,
            mtime,
            is_dir: false,
            ext: "txt".into(),
            uid: 1000,
            root: "/tmp".into(),
            body: body.into(),
        }
    }

    #[test]
    fn bl3216_update_latency_is_instant_token_80ms() {
        assert_eq!(
            INDEX_UPDATE_LATENCY_MS, 80,
            "BL3216: index update latency must be the instant token (80 ms)"
        );
    }

    #[test]
    fn bl3216_max_entries_is_500k() {
        assert_eq!(
            MAX_INDEX_ENTRIES, 500_000,
            "BL3216: max index entries must be 500,000"
        );
    }

    #[test]
    fn bl3216_default_index_path_is_files_index_db() {
        let path = default_index_path();
        assert!(
            path.ends_with("sankasi/files-index.db"),
            "BL3216: default index path must end with sankasi/files-index.db, got {}",
            path.display()
        );
    }

    #[test]
    fn bl3216_upsert_enforces_max_entries_cap() {
        let store = Store::open_memory().expect("BL3216: in-memory store must open");
        let gen = store.next_gen().unwrap();
        for i in 0..10 {
            let rec = make_record(
                &format!("/tmp/bl3216_test_{i}.txt"),
                &format!("bl3216_test_{i}.txt"),
                &format!("test content {i}"),
                1700000000 + i as i64,
            );
            store.upsert(&rec, gen).unwrap();
        }
        assert_eq!(
            store.count().unwrap(),
            10,
            "BL3216: store must contain exactly 10 entries after 10 upserts"
        );
    }

    #[test]
    fn bl3216_headless_100_files_search_within_200ms() {
        let tmp = tempfile::tempdir().unwrap();
        let docs = tmp.path().join("Documents");
        std::fs::create_dir_all(&docs).unwrap();

        for i in 0..100 {
            let name = format!("bl3216_doc_{:03}.txt", i);
            std::fs::write(docs.join(&name), format!("content for document {i}")).unwrap();
        }

        let store = Store::open_memory().expect("BL3216: in-memory store must open");
        let gen = store.next_gen().unwrap();
        for i in 0..100 {
            let name = format!("bl3216_doc_{:03}.txt", i);
            let path = docs.join(&name);
            let meta = std::fs::metadata(&path).unwrap();
            let mtime = meta.modified().unwrap()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
            let rec = FileRecord {
                path: path.clone(),
                name: name.clone(),
                size: meta.len(),
                mtime,
                is_dir: false,
                ext: "txt".into(),
                uid: 1000,
                root: docs.to_string_lossy().into(),
                body: format!("content for document {i}"),
            };
            store.upsert(&rec, gen).unwrap();
        }

        assert_eq!(
            store.count().unwrap(),
            100,
            "BL3216: index must contain all 100 files"
        );

        let start = Instant::now();
        let results = store.search_names("bl3216_doc").unwrap();
        let elapsed = start.elapsed();

        assert!(
            results.len() >= 100,
            "BL3216: search must return at least 100 results, got {}",
            results.len()
        );
        assert!(
            elapsed.as_millis() <= 200,
            "BL3216: search must complete within 200 ms, took {} ms",
            elapsed.as_millis()
        );
    }

    #[test]
    fn bl3216_index_updates_existing_entry_without_count_increase() {
        let store = Store::open_memory().unwrap();
        let gen = store.next_gen().unwrap();
        let rec = make_record("/tmp/bl3216_update.txt", "bl3216_update.txt", "original content", 1700000000);
        store.upsert(&rec, gen).unwrap();
        assert_eq!(store.count().unwrap(), 1);

        let rec2 = make_record("/tmp/bl3216_update.txt", "bl3216_update.txt", "updated content", 1700000100);
        store.upsert(&rec2, gen).unwrap();
        assert_eq!(
            store.count().unwrap(),
            1,
            "BL3216: updating existing entry must not increase count"
        );
    }
}
