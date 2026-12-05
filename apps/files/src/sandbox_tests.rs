//! BL1617: hostile inputs through the real preview, thumbnail and archive paths. Every helper is confined
//! (memory cap, no network, killed at its timeout) and the UI shows a placeholder instead of hanging.
use crate::model::{Entry, FileModel};
use crate::sandbox::{self, Failure, Limits};
use serial_test::serial;
use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant, SystemTime};

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks existence.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn entry(path: &std::path::Path, mime: &str) -> Entry {
    Entry { name: path.file_name().unwrap().to_string_lossy().into_owned(), path: path.to_path_buf(), is_dir: false, size: 0, modified: SystemTime::now(), mime: mime.into() }
}

fn rows(e: &Entry) -> Vec<(String, String)> {
    crate::preview::build(e).rows
}

#[test]
fn the_helper_is_killed_at_its_timeout_and_reaped() {
    let started = Instant::now();
    let r = sandbox::run_sandboxed(&Limits { memory_bytes: 1 << 28, timeout_ms: 300, max_output: 1 << 20 }, || {
        std::thread::sleep(Duration::from_secs(60));
        vec![]
    });
    assert_eq!(r, Err(Failure::Timeout));
    assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(3)), "killed at the deadline, not after the sleep");
    let pid = sandbox::LAST_PID.with(|c| c.get());
    assert!(pid > 0 && !alive(pid), "the helper process is gone");
}

#[test]
fn the_helper_has_a_memory_cap() {
    let ok = sandbox::run_sandboxed(&Limits { memory_bytes: 1 << 28, timeout_ms: 5000, max_output: 1 << 20 }, || {
        let v = vec![7u8; 16 << 20];
        vec![v[1000]]
    });
    assert_eq!(ok, Ok(vec![7]), "a modest allocation is fine");
    let r = sandbox::run_sandboxed(&Limits { memory_bytes: 1 << 28, timeout_ms: 5000, max_output: 1 << 20 }, || {
        let mut v = vec![0u8; 4 << 30]; // far beyond the 256 MiB cap
        v[(3 << 30) as usize] = 1;
        vec![v[3 << 30]]
    });
    assert!(matches!(r, Err(Failure::Crashed(_))), "allocation beyond the cap fails: {r:?}");
}

#[test]
fn the_helper_has_no_network_and_cannot_write_files_or_exec() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let lim = Limits { memory_bytes: 1 << 28, timeout_ms: 5000, max_output: 1 << 20 };
    let r = sandbox::run_sandboxed(&lim, move || match std::net::TcpStream::connect(("127.0.0.1", port)) {
        Ok(_) => b"connected".to_vec(),
        Err(e) => format!("denied:{:?}", e.kind()).into_bytes(),
    })
    .unwrap();
    assert!(String::from_utf8_lossy(&r).starts_with("denied"), "{}", String::from_utf8_lossy(&r));
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err(), "the server never saw a connection");

    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("written");
    let t2 = target.clone();
    let r = sandbox::run_sandboxed(&lim, move || {
        let w = std::fs::File::create(&t2).and_then(|mut f| f.write_all(&[1u8; 4096]).and_then(|_| f.sync_all()));
        let x = std::process::Command::new("/bin/true").status();
        format!("write_ok={} exec_ok={}", w.is_ok() && std::fs::metadata(&t2).map(|m| m.len() > 0).unwrap_or(false), x.is_ok()).into_bytes()
    });
    // SIGXFSZ may end the helper on the write; either way nothing was written and nothing ran.
    if let Ok(b) = r {
        assert!(String::from_utf8_lossy(&b).contains("exec_ok=false"), "{}", String::from_utf8_lossy(&b));
    }
    assert!(!target.exists() || std::fs::metadata(&target).unwrap().len() == 0, "no file content could be written");
}

#[test]
#[serial]
fn hostile_files_show_placeholders_not_hangs_or_crashes() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();

    // A malicious PDF (active content) is never previewed.
    let pdf = d.join("invoice.pdf");
    std::fs::write(&pdf, b"%PDF-1.7\n1 0 obj << /Type /Catalog /OpenAction << /S /JavaScript /JS (app.alert(1)) >> >> endobj\n").unwrap();
    let r = rows(&entry(&pdf, "application/pdf"));
    assert!(r.iter().any(|(k, v)| k == "Preview" || v.contains("active content")) || sandbox::risk_by_name(&pdf).is_none(), "{r:?}");
    let out = sandbox::preview(&sandbox::PreviewRequest { file_ref: pdf.clone(), preview_kind: sandbox::PreviewKind::Text, max_bytes: 1 << 20, sandbox_profile: sandbox::Profile::Strict, timeout_ms: 3000 });
    assert!(matches!(&out, sandbox::Outcome::Withheld(w) if w.contains("active content")), "{out:?}");

    // A corrupt thumbnail source: the helper fails cleanly, the UI gets a placeholder row.
    let png = d.join("broken.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xff\xff\xff\xff\xff\xff\xff\xff\x08\x06\0\0\0garbage").unwrap();
    let r = rows(&entry(&png, "image/png"));
    let note = r.iter().find(|(k, _)| k == "Preview").map(|(_, v)| v.clone()).expect("a placeholder row instead of an image");
    assert!(note.starts_with("Preview unavailable"), "{note}");
    assert!(crate::sandbox::open_image(&png).is_err());

    // A hanging file (a FIFO nobody writes to) is killed at the timeout and shows a placeholder.
    crate::tenv::set_var("SANKASI_PREVIEW_TIMEOUT_MS", "400");
    let fifo = d.join("hang.txt");
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let t = Instant::now();
    let r = rows(&entry(&fifo, "text/plain"));
    assert!(t.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(3)), "the UI did not hang: {:?}", t.elapsed());
    assert!(r.iter().any(|(k, v)| k == "Preview" && v.contains("took too long")), "{r:?}");
    crate::tenv::remove_var("SANKASI_PREVIEW_TIMEOUT_MS");

    // Sensitive files and executables are not previewed automatically.
    let key = d.join("server.key");
    std::fs::write(&key, "-----BEGIN PRIVATE KEY-----").unwrap();
    assert!(rows(&entry(&key, "text/plain")).iter().any(|(k, v)| k == "Preview" && v.contains("sensitive")));
    let elf = d.join("tool.txt");
    std::fs::write(&elf, b"\x7fELF\x02\x01\x01 payload").unwrap();
    assert!(rows(&entry(&elf, "text/plain")).iter().any(|(k, v)| k == "Preview" && v.contains("executable")));

    // A normal text file still previews.
    let ok = d.join("notes.txt");
    std::fs::write(&ok, "hello\nworld\n").unwrap();
    let p = crate::preview::build(&entry(&ok, "text/plain"));
    assert!(matches!(&p.kind, crate::preview::Kind::Text(l) if l == &["hello", "world"]), "text preview works");
}

fn zip_with(path: &std::path::Path, names: &[&str]) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for n in names {
        z.start_file(*n, opts).unwrap();
        z.write_all(&[b'x'; 1024]).unwrap();
    }
    z.finish().unwrap();
}

#[test]
#[serial]
fn archives_with_traversal_paths_or_bomb_sizes_are_flagged_and_never_extracted() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();

    // ../ entries
    let evil = d.join("evil.zip");
    zip_with(&evil, &["ok.txt", "../escape.txt"]);
    let out = sandbox::preview(&sandbox::PreviewRequest { file_ref: evil.clone(), preview_kind: sandbox::PreviewKind::Archive, max_bytes: 1 << 30, sandbox_profile: sandbox::Profile::Strict, timeout_ms: 5000 });
    match out {
        sandbox::Outcome::Archive(l) => {
            assert!(l.entries.iter().any(|e| e.name == "../escape.txt" && e.unsafe_path));
            assert!(l.entries.iter().any(|e| e.name == "ok.txt" && !e.unsafe_path));
        }
        o => panic!("{o:?}"),
    }
    let mut model = FileModel::new();
    model.navigate_to(d.to_str().unwrap());
    let idx = model.entries().iter().position(|e| e.name == "evil.zip").unwrap();
    model.select_index(idx);
    let err = model.extract_selected().unwrap_err();
    assert!(err.contains("unsafe path") && err.contains("../escape.txt"), "{err}");
    assert!(!d.join("evil").exists() && !d.join("escape.txt").exists(), "nothing was extracted");
    assert!(FileModel::list_archive_contents(&evil).unwrap_err().contains("unsafe path"), "the listing is withheld too");

    // tar with an absolute path and a traversal path
    let tar = d.join("evil.tar");
    let mut bytes = vec![];
    for name in ["/etc/cron.d/x", "a/../../b"] {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..107].copy_from_slice(b"0000644");
        h[124..135].copy_from_slice(b"00000000000"); // size 0
        h[156] = b'0';
        bytes.extend_from_slice(&h);
    }
    bytes.extend_from_slice(&[0u8; 1024]);
    std::fs::write(&tar, bytes).unwrap();
    assert!(sandbox::gate_archive(&tar).unwrap_err().contains("unsafe path"));

    // zip bomb: tiny file declaring a multi-gigabyte entry
    let bomb = d.join("bomb.zip");
    zip_with(&bomb, &["huge.bin"]);
    let mut raw = std::fs::read(&bomb).unwrap();
    let cd = raw.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    raw[cd + 24..cd + 28].copy_from_slice(&0x7FFF_FFF0u32.to_le_bytes()); // uncompressed size in the central directory
    std::fs::write(&bomb, raw).unwrap();
    let err = sandbox::gate_archive(&bomb).unwrap_err();
    assert!(err.contains("zip bomb"), "{err}");

    // a clean archive passes
    let clean = d.join("clean.zip");
    zip_with(&clean, &["a.txt", "dir/b.txt"]);
    assert_eq!(sandbox::gate_archive(&clean), Ok(()));
}
