use sankasi_files_index::extract::{run_pending, ExtractError, Extracted, ExtractorPool, PoolConfig};
use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
use sankasi_files_index::store::Store;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

fn pdf_stream_object(content: &str) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(content.as_bytes()).unwrap();
    let comp = z.finish().unwrap();
    let mut out = format!("4 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n", comp.len()).into_bytes();
    out.extend(comp);
    out.extend(b"\nendstream\nendobj\n");
    out
}

/// A small but real PDF: catalog, page, a Flate-compressed content stream and an Info dictionary.
fn valid_pdf(path: &Path) {
    let mut f = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>\nendobj\n".to_vec();
    f.extend(pdf_stream_object("BT /F1 12 Tf 72 700 Td (Quarterly zebrafinch revenue) Tj ET\nBT 72 680 Td [(appendix ) -20 (marmalade)] TJ ET"));
    f.extend(b"5 0 obj\n<< /Title (Annual Report) /Author (Priya Raman) >>\nendobj\ntrailer\n<< /Root 1 0 R /Info 5 0 R >>\n%%EOF\n");
    std::fs::write(path, f).unwrap();
}

fn zip_file(path: &Path, entries: &[(&str, &str)]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, c) in entries {
        z.start_file(*n, o).unwrap();
        z.write_all(c.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

fn docx(path: &Path) {
    zip_file(
        path,
        &[
            ("word/document.xml", "<?xml version=\"1.0\"?><w:document xmlns:w=\"x\"><w:body><w:p><w:r><w:t>Contract for gooseberry supply</w:t></w:r></w:p></w:body></w:document>"),
            ("docProps/core.xml", "<cp:coreProperties xmlns:cp=\"c\" xmlns:dc=\"d\"><dc:title>Supply Contract</dc:title><dc:creator>Anil Kumar</dc:creator></cp:coreProperties>"),
        ],
    );
}

/// JPEG with an EXIF APP1 segment (little-endian TIFF, IFD0 with Make and Model, Exif IFD with DateTimeOriginal).
fn jpeg_with_exif(path: &Path) {
    fn entry(tag: u16, count: u32, value: u32) -> Vec<u8> {
        let mut e = tag.to_le_bytes().to_vec();
        e.extend(2u16.to_le_bytes());
        e.extend(count.to_le_bytes());
        e.extend(value.to_le_bytes());
        e
    }
    let make = b"Nikonic\0";
    let model = b"Zephyr Z9\0";
    let date = b"2024:03:09 10:15:00\0";
    // layout: header(8) | IFD0 at 8: count(2)+3 entries(36)+next(4)=42 -> 50 | make @50 | model @58 | exifIFD @68 | date @68+18
    let exif_ifd_off = 68u32;
    let date_off = exif_ifd_off + 2 + 12 + 4;
    let mut t = b"II*\0".to_vec();
    t.extend(8u32.to_le_bytes());
    t.extend(3u16.to_le_bytes());
    t.extend(entry(0x010F, make.len() as u32, 50));
    t.extend(entry(0x0110, model.len() as u32, 58));
    let mut ptr = 0x8769u16.to_le_bytes().to_vec();
    ptr.extend(4u16.to_le_bytes());
    ptr.extend(1u32.to_le_bytes());
    ptr.extend(exif_ifd_off.to_le_bytes());
    t.extend(ptr);
    t.extend(0u32.to_le_bytes());
    assert_eq!(t.len(), 50);
    t.extend(make);
    t.extend(model);
    assert_eq!(t.len() as u32, exif_ifd_off);
    t.extend(1u16.to_le_bytes());
    t.extend(entry(0x9003, date.len() as u32, date_off));
    t.extend(0u32.to_le_bytes());
    t.extend(date);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(t);
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    jpg.extend(((app1.len() + 2) as u16).to_be_bytes());
    jpg.extend(app1);
    jpg.extend([0xFF, 0xD9]);
    std::fs::write(path, jpg).unwrap();
}

#[test]
fn pool_extracts_pdf_docx_and_exif_and_records_a_malformed_pdf_as_failed() {
    let d = tempfile::tempdir().unwrap();
    valid_pdf(&d.path().join("report.pdf"));
    docx(&d.path().join("contract.docx"));
    jpeg_with_exif(&d.path().join("holiday.jpg"));
    std::fs::write(d.path().join("broken.pdf"), b"%PDF-1.4\n1 0 obj << /Type /Cata\xff\xfe truncated").unwrap();

    let store = Store::open_memory().unwrap();
    scan_volume(&store, &Volume::local(d.path()), &ScanConfig::default()).unwrap();
    assert!(store.search_names("zebrafinch").unwrap().is_empty(), "before extraction nothing is known about the contents");

    let pool = ExtractorPool::new(PoolConfig::default());
    let rep = run_pending(&store, &pool, 100).unwrap();
    assert_eq!((rep.extracted, rep.failed), (3, 1));

    let hit = |kw: &str| -> Vec<String> {
        let mut q = sankasi_files_index::query::SearchQuery::new(kw);
        q.limit = 50;
        sankasi_files_index::query::search(&store, &q).unwrap().hits.into_iter().map(|h| h.name).collect()
    };
    assert_eq!(hit("zebrafinch"), ["report.pdf"], "PDF text is searchable (content hit)");
    assert_eq!(hit("marmalade"), ["report.pdf"], "TJ arrays are read");
    assert_eq!(hit("Priya"), ["report.pdf"], "PDF metadata is searchable");
    assert_eq!(hit("gooseberry"), ["contract.docx"], "docx body text");
    assert_eq!(hit("Anil"), ["contract.docx"], "docx author");
    assert_eq!(hit("Zephyr"), ["holiday.jpg"], "EXIF camera model");
    assert_eq!(hit("2024"), ["holiday.jpg"], "EXIF date taken");

    assert_eq!(store.extraction_state(&d.path().join("report.pdf")).unwrap().as_deref(), Some("ok"));
    let bad = store.extraction_state(&d.path().join("broken.pdf")).unwrap().unwrap();
    assert!(bad.starts_with("not extracted"), "{bad}");
    assert!(hit("Cata").is_empty(), "nothing from the broken file leaked into the index");
    // A rescan keeps what was extracted (the files did not change)...
    scan_volume(&store, &Volume::local(d.path()), &ScanConfig::default()).unwrap();
    assert_eq!(hit("zebrafinch"), ["report.pdf"]);
    // ...and a changed file is extracted again.
    let pdf = d.path().join("report.pdf");
    let mut bytes = std::fs::read(&pdf).unwrap();
    bytes.extend(b"\n% changed\n");
    std::fs::write(&pdf, bytes).unwrap();
    scan_volume(&store, &Volume::local(d.path()), &ScanConfig::default()).unwrap();
    assert_eq!(store.extraction_state(&pdf).unwrap().as_deref(), Some(""), "changed file awaits extraction");
    assert_eq!(run_pending(&store, &pool, 100).unwrap().extracted, 1);
    // Already-processed files are not picked up again.
    assert_eq!(run_pending(&store, &pool, 100).unwrap(), Default::default());
}

#[test]
fn a_worker_past_its_timeout_is_killed_and_the_pool_keeps_serving() {
    let d = tempfile::tempdir().unwrap();
    valid_pdf(&d.path().join("ok.pdf"));
    let pool = ExtractorPool::new(PoolConfig { timeout_ms: 400, ..PoolConfig::default() });
    let started = Instant::now();
    let r = pool.run(&d.path().join("ok.pdf"), |_| {
        std::thread::sleep(Duration::from_secs(60));
        Ok(Extracted::default())
    });
    assert_eq!(r, Err(ExtractError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(4), "killed at the deadline");
    let pid = sankasi_files_index::sandbox::LAST_PID.with(|c| c.get());
    assert!(pid > 0 && unsafe { libc::kill(pid, 0) } != 0, "the hung worker is gone");
    let again = pool.extract(&d.path().join("ok.pdf")).unwrap();
    assert!(again.text.contains("zebrafinch"), "the pool still serves after a kill");
}

#[test]
fn workers_have_a_memory_cap_and_no_network_and_a_crash_is_contained() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("x.pdf"), b"x").unwrap();
    let pool = ExtractorPool::new(PoolConfig { memory_bytes: 256 << 20, ..PoolConfig::default() });
    let r = pool.run(&d.path().join("x.pdf"), |_| {
        let mut v = vec![0u8; 3 << 30];
        v[2 << 30] = 1;
        Ok(Extracted { text: v[2 << 30].to_string(), meta: vec![] })
    });
    assert!(matches!(r, Err(ExtractError::Crashed(_))), "{r:?}");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let r = pool.run(&d.path().join("x.pdf"), move |_| Ok(Extracted { text: format!("{}", std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()), meta: vec![] })).unwrap();
    assert_eq!(r.text, "false", "no network from a worker");
    let r = pool.run(&d.path().join("x.pdf"), |_| -> Result<Extracted, String> { panic!("worker bug") });
    assert!(matches!(r, Err(ExtractError::Crashed(_))));
    assert!(pool.extract(&d.path().join("x.pdf")).is_err(), "still serving (and x.pdf is just not a PDF)");
}
