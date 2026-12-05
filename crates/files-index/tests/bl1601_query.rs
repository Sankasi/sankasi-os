use sankasi_files_index::query::{search, Cursor, Filters, FulltextMode, MatchKind, Order, SearchQuery};
use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
use sankasi_files_index::store::Store;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn put(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

/// 30 files: 12 PDFs named invoice_*, 10 PDFs mentioning "invoice" only in their text, 1 PDF that
/// becomes unreadable, 4 text files named invoice_*, 3 unrelated.
fn fixture() -> (tempfile::TempDir, Store) {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    for i in 0..12 {
        put(&r.join(format!("work/invoice_{i:02}.pdf")), "payment terms net 30");
    }
    for i in 0..10 {
        put(&r.join(format!("work/report_{i:02}.pdf")), "attached is the invoice for March");
    }
    put(&r.join("work/invoice_secret.pdf"), "invoice invoice");
    for i in 0..4 {
        put(&r.join(format!("work/invoice_{i}.txt")), "plain text");
    }
    for i in 0..3 {
        put(&r.join(format!("other/holiday_{i}.jpg")), "binary-ish");
    }
    let store = Store::open_memory().unwrap();
    scan_volume(&store, &Volume::local(r), &ScanConfig::default()).unwrap();
    assert_eq!(store.count().unwrap(), 30 + 2, "30 files plus the two directories");
    (t, store)
}

fn pdf_query() -> SearchQuery {
    let mut q = SearchQuery::new("invoice");
    q.filters = Filters { exts: vec!["pdf".into()], ..Default::default() };
    q.limit = 10;
    q
}

#[test]
fn bl1601_ranks_filename_hits_first_filters_pages_and_hides_unreadable() {
    let (t, store) = fixture();
    // Becomes unreadable after indexing: must never be returned.
    fs::set_permissions(t.path().join("work/invoice_secret.pdf"), fs::Permissions::from_mode(0o000)).unwrap();

    let mut q = pdf_query();
    let mut pages = vec![];
    let mut all = vec![];
    loop {
        let page = search(&store, &q).unwrap();
        assert_eq!(page.total, 22, "12 filename + 10 content-only PDF hits, secret and .txt excluded");
        pages.push(page.hits.len());
        all.extend(page.hits);
        match page.next {
            Some(c) => q.cursor = Some(c),
            None => break,
        }
    }
    assert_eq!(pages, vec![10, 10, 2], "limit 10 gives 3 pages");

    let unique: HashSet<_> = all.iter().map(|h| h.path.clone()).collect();
    assert_eq!(unique.len(), all.len(), "no overlap between pages");
    assert!(all.iter().all(|h| h.path.extension().unwrap() == "pdf"), "Type filter excludes txt/jpg");
    assert!(!all.iter().any(|h| h.name == "invoice_secret.pdf"), "unreadable file never returned");

    let first_content = all.iter().position(|h| h.kind == MatchKind::Content).unwrap();
    assert_eq!(first_content, 12);
    assert!(all[..12].iter().all(|h| h.kind == MatchKind::Filename && h.name.starts_with("invoice_")));
    assert!(all[12..].iter().all(|h| h.kind == MatchKind::Content && h.name.starts_with("report_")));
    // Real source path and highlighted preview.
    assert!(all.iter().all(|h| h.path.starts_with(t.path())));
    assert!(all[0].preview.to_lowercase().contains("[invoice]"), "filename preview: {}", all[0].preview);
    assert!(all[12].preview.contains("[invoice]"), "content preview: {}", all[12].preview);
    fs::set_permissions(t.path().join("work/invoice_secret.pdf"), fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn bl1601_fulltext_off_scope_ordering_and_cursor_past_end() {
    let (t, store) = fixture();
    let mut q = pdf_query();
    q.fulltext_mode = FulltextMode::Off;
    q.limit = 100;
    let page = search(&store, &q).unwrap();
    assert_eq!(page.total, 13, "12 + secret (readable here), content-only hits excluded");
    assert!(page.next.is_none());

    q.fulltext_mode = FulltextMode::On;
    q.scope = vec![t.path().join("other")];
    assert_eq!(search(&store, &q).unwrap().total, 0, "scope limits results to other/");

    let mut q = SearchQuery::new("");
    q.ordering = Order::Name;
    q.scope = vec![t.path().join("other")];
    let names: Vec<_> = search(&store, &q).unwrap().hits.into_iter().filter(|h| !h.is_dir).map(|h| h.name).collect();
    assert_eq!(names, vec!["holiday_0.jpg", "holiday_1.jpg", "holiday_2.jpg"], "empty keyword lists the scope by name");

    let mut q = pdf_query();
    q.cursor = Some(Cursor(10_000));
    assert!(search(&store, &q).unwrap().hits.is_empty());
}
