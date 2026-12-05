//! BL1854: launcher search covers files beyond Recent — with three or more characters typed it queries the Files index
//! service and lists up to 5 matching files by name under a Files section, Enter opens the file with its default app,
//! and a missing index shows no section instead of an error.
use crate::search_all::{self, build_rows, IndexFile, RowKind};
use sankasi_files_index::query::{set_backend_override, FulltextMode, Page, SearchBackend, SearchQuery};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// Serialize tests that mutate the global BACKEND_OVERRIDE (parallel execution causes races).
static BACKEND_LOCK: Mutex<()> = Mutex::new(());

/// A fake index backend that returns canned hits for a given keyword.
struct FakeIndex {
    hits: Vec<sankasi_files_index::query::Hit>,
}

impl SearchBackend for FakeIndex {
    fn ready(&self) -> bool {
        true
    }
    fn search(&self, q: &SearchQuery, _cancel: &AtomicBool) -> Option<Page> {
        let matched: Vec<_> = self
            .hits
            .iter()
            .filter(|h| h.name.to_lowercase().contains(&q.keyword.to_lowercase()))
            .cloned()
            .take(q.limit)
            .collect();
        Some(Page {
            total: matched.len(),
            next: None,
            hits: matched,
        })
    }
}

fn make_hit(name: &str, path: &str) -> sankasi_files_index::query::Hit {
    sankasi_files_index::query::Hit {
        path: std::path::PathBuf::from(path),
        name: name.to_string(),
        size: 1024,
        mtime: 1700000000,
        is_dir: false,
        kind: sankasi_files_index::query::MatchKind::Filename,
        score: 1.0,
        preview: String::new(),
    }
}

fn hit_to_index_file(h: &sankasi_files_index::query::Hit) -> IndexFile {
    let ext = h.name.rsplit('.').next().unwrap_or("");
    IndexFile {
        path: h.path.to_string_lossy().into_owned(),
        name: h.name.clone(),
        mime_icon: crate::search_all::mime_icon_for_extension(ext).to_string(),
    }
}

/// Query the fake backend and convert hits to IndexFile rows (simulates what launcher_search_rows does).
fn query_index(query: &str, limit: usize) -> Vec<IndexFile> {
    sankasi_files_index::query::backend()
        .and_then(|b| {
            let mut q = SearchQuery::new(query);
            q.limit = limit;
            q.fulltext_mode = FulltextMode::Off;
            b.search(&q, &AtomicBool::new(false))
        })
        .map(|page| page.hits.iter().map(hit_to_index_file).collect())
        .unwrap_or_default()
}

/// With ≥3 characters and a working backend, the Files section appears with up to 5 hits.
#[test]
fn bl1854_files_section_appears_with_three_char_query_and_index_hits() {
    let _lock = BACKEND_LOCK.lock().unwrap();
    let fake = Arc::new(FakeIndex {
        hits: vec![
            make_hit("report-q3.pdf", "/home/user/docs/report-q3.pdf"),
            make_hit("report-final.odt", "/home/user/docs/report-final.odt"),
            make_hit("budget.xlsx", "/home/user/finance/budget.xlsx"),
        ],
    });
    set_backend_override(Some(fake as Arc<dyn SearchBackend>));

    // Query "rep" (3 chars) should produce a Files section with the two report hits.
    let index_files = query_index("rep", search_all::MAX_INDEX_FILES);
    let rows = build_rows(&[], "rep", &[], &[], &index_files, 0);
    let files_header = rows.iter().find(|r| r.kind == RowKind::Header && r.title == "Files");
    assert!(files_header.is_some(), "Files section header must appear for 3-char query with index hits");

    let file_rows: Vec<_> = rows.iter().filter(|r| r.kind == RowKind::File && r.id.starts_with("idxfile:")).collect();
    assert_eq!(file_rows.len(), 2, "only the two 'report' hits should appear");
    assert!(file_rows.iter().all(|r| r.cmd.starts_with("xdg-open ")), "each file row must use xdg-open");

    // Query "re" (2 chars) should NOT produce a Files section even if index_files are passed,
    // because build_rows gates on query length.
    let short_rows = build_rows(&[], "re", &[], &[], &index_files, 0);
    assert!(!short_rows.iter().any(|r| r.kind == RowKind::Header && r.title == "Files"),
        "Files section must not appear for queries shorter than 3 characters");

    set_backend_override(None);
}

/// Enter on a Files row produces an xdg-open command.
#[test]
fn bl1854_enter_on_files_row_produces_xdg_open_command() {
    let _lock = BACKEND_LOCK.lock().unwrap();
    let fake = Arc::new(FakeIndex {
        hits: vec![make_hit("report.pdf", "/home/user/report.pdf")],
    });
    set_backend_override(Some(fake as Arc<dyn SearchBackend>));

    let index_files = query_index("rep", search_all::MAX_INDEX_FILES);
    let rows = build_rows(&[], "rep", &[], &[], &index_files, 0);
    let file_row = rows.iter().find(|r| r.kind == RowKind::File && r.id.starts_with("idxfile:"))
        .expect("must have a file row");
    assert_eq!(file_row.cmd, "xdg-open '/home/user/report.pdf'",
        "Enter on the file row must run xdg-open with the file path");

    set_backend_override(None);
}

/// A missing or stopped index service produces no Files section and no error.
#[test]
fn bl1854_missing_index_shows_no_files_section_instead_of_error() {
    let _lock = BACKEND_LOCK.lock().unwrap();
    // No backend installed at all.
    set_backend_override(None);
    let index_files = query_index("report", search_all::MAX_INDEX_FILES);
    assert!(index_files.is_empty(), "no index files when backend is missing");
    let rows = build_rows(&[], "report", &[], &[], &index_files, 0);
    assert!(!rows.iter().any(|r| r.kind == RowKind::Header && r.title == "Files"),
        "no Files section when the index service is missing");
    assert!(!rows.iter().any(|r| r.title.contains("error") || r.title.contains("Error")),
        "no error row when the index service is missing");

    // Backend installed but returns None (simulating a stopped service).
    struct DeadBackend;
    impl SearchBackend for DeadBackend {
        fn ready(&self) -> bool { false }
        fn search(&self, _q: &SearchQuery, _cancel: &AtomicBool) -> Option<Page> { None }
    }
    set_backend_override(Some(Arc::new(DeadBackend) as Arc<dyn SearchBackend>));
    let index_files = query_index("report", search_all::MAX_INDEX_FILES);
    assert!(index_files.is_empty(), "no index files when backend returns None");
    let rows = build_rows(&[], "report", &[], &[], &index_files, 0);
    assert!(!rows.iter().any(|r| r.kind == RowKind::Header && r.title == "Files"),
        "no Files section when the index service returns None");

    set_backend_override(None);
}

/// Up to 5 indexed files are shown; extras are truncated.
#[test]
fn bl1854_files_section_caps_at_five_results() {
    let _lock = BACKEND_LOCK.lock().unwrap();
    let hits: Vec<_> = (0..8)
        .map(|i| make_hit(&format!("report-{i}.txt"), &format!("/docs/report-{i}.txt")))
        .collect();
    let fake = Arc::new(FakeIndex { hits });
    set_backend_override(Some(fake as Arc<dyn SearchBackend>));

    let index_files = query_index("report", search_all::MAX_INDEX_FILES);
    let rows = build_rows(&[], "report", &[], &[], &index_files, 0);
    let file_rows: Vec<_> = rows.iter().filter(|r| r.kind == RowKind::File && r.id.starts_with("idxfile:")).collect();
    assert_eq!(file_rows.len(), search_all::MAX_INDEX_FILES,
        "at most MAX_INDEX_FILES results in the Files section");

    set_backend_override(None);
}