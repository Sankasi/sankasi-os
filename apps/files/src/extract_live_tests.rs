//! BL1662 in the live app: the index service runs the extractor pool in the background, so the search
//! field finds words inside PDFs and Office files, and a file that cannot be read is marked not extracted.
use crate::index_service::{self, IndexService};
use crate::model::FileModel;
use serial_test::serial;
use sankasi_files_index::query::SearchQuery;
use std::io::Write;
use std::time::{Duration, Instant};

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[serial]
fn pdf_and_office_contents_become_searchable_and_failures_are_marked() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("home");
    std::fs::create_dir_all(&r).unwrap();
    std::fs::write(r.join("plan.pdf"), b"%PDF-1.4\n1 0 obj\n<< >>\nendobj\n4 0 obj\n<< /Length 40 >>\nstream\nBT (Quarterly zebrafinch outlook) Tj ET\nendstream\nendobj\n%%EOF\n").unwrap();
    std::fs::write(r.join("broken.pdf"), b"%PDF-1.4\n garbage without an end").unwrap();
    let mut z = zip::ZipWriter::new(std::fs::File::create(r.join("letter.docx")).unwrap());
    z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(b"<w:document xmlns:w=\"x\"><w:body><w:p><w:r><w:t>Dear gooseberry grower</w:t></w:r></w:p></w:body></w:document>").unwrap();
    z.finish().unwrap();

    let dbdir = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap();
    let svc = IndexService::start_with(dbdir.path().join("i.sqlite3"), vec![r.clone()], sys.path().to_path_buf());
    wait_for("the first scan", || svc.ready());
    index_service::install(svc.clone());

    let hits = |kw: &str| -> Vec<String> {
        let mut q = SearchQuery::new(kw);
        q.limit = 50;
        svc.search(&q).map(|p| p.hits.into_iter().map(|h| h.name).collect()).unwrap_or_default()
    };
    wait_for("extraction", || !hits("zebrafinch").is_empty() && !hits("gooseberry").is_empty());
    assert_eq!(hits("zebrafinch"), ["plan.pdf"]);
    assert_eq!(hits("gooseberry"), ["letter.docx"]);

    // Through the search field: results come from the index, ranked as content hits.
    let mut model = FileModel::new();
    model.navigate_to(r.to_str().unwrap());
    model.search_live("zebrafinch");
    model.settle_search();
    let names: Vec<String> = model.entries().iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["plan.pdf"], "the search field finds text inside a PDF");

    // The malformed PDF is recorded as failed and the inspector says so.
    wait_for("the broken file to be tried", || svc.extraction_state(&r.join("broken.pdf")).is_some_and(|s| s.starts_with("not extracted")));
    let entry = crate::model::Entry { name: "broken.pdf".into(), path: r.join("broken.pdf"), is_dir: false, size: 30, modified: std::time::SystemTime::now(), mime: "application/pdf".into() };
    let rows = crate::preview::build(&entry).rows;
    assert!(rows.iter().any(|(k, v)| k == "Search index" && v.starts_with("not extracted")), "{rows:?}");
    let ok = crate::model::Entry { name: "plan.pdf".into(), path: r.join("plan.pdf"), ..entry };
    assert!(!crate::preview::build(&ok).rows.iter().any(|(k, _)| k == "Search index"), "extracted files show no warning");
    index_service::uninstall();
}
