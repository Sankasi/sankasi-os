//! BL2137: the real thumbnail worker under its Landlock and seccomp profile. A corrupt PDF, a decompression-bomb PNG and an oversized
//! file are refused within the limits; a hostile extractor (this test binary, re-run as one) that opens a socket, writes outside its
//! directory, spins, eats memory or writes without end is denied or killed, and what the kernel denied is in the worker's log; and the
//! Files window keeps its frame time while workers run.
use crate::thumb_worker::{self, Extractor, Refusal, Verdict, WorkerLimits};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn crc(bytes: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(bytes);
    c.sum()
}

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = (body.len() as u32).to_be_bytes().to_vec();
    let mut tagged = kind.to_vec();
    tagged.extend_from_slice(body);
    v.extend_from_slice(&tagged);
    v.extend_from_slice(&crc(&tagged).to_be_bytes());
    v
}

/// A PNG whose header declares `w` x `h` and whose data is a few bytes: a decompression bomb when decoded naively.
fn bomb_png(w: u32, h: u32) -> Vec<u8> {
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut z, &vec![0u8; 4096]).unwrap();
    let idat = z.finish().unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &idat));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// A one-page PDF (a line of text) with a correct cross-reference table.
fn tiny_pdf() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        {
            let s = "BT /F1 24 Tf 20 100 Td (BL2137) Tj ET";
            format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len())
        },
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn limits() -> WorkerLimits {
    WorkerLimits { memory_bytes: 512 << 20, timeout_ms: 4_000, max_output: 8 << 20, max_input: 4 << 20, max_pixels: 16_000_000 }
}

fn workdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn log_has(r: &thumb_worker::Report, needle: &str) -> bool {
    r.log.iter().any(|l| l.contains(needle))
}

#[test]
fn a_real_pdf_gets_a_thumbnail_from_pdftoppm_inside_the_sandbox_and_a_corrupt_one_is_refused() {
    // wall-clock budget: run with no other test of this suite or host-mate running (BL2450)
    let _alone = crate::tenv::exclusive();
    let t = workdir();
    let out = t.path().join("cache");
    let good = t.path().join("good.pdf");
    fs::write(&good, tiny_pdf()).unwrap();
    let r = thumb_worker::run(&good, &out, "good", &Extractor::Pdf, &limits());
    match &r.verdict {
        Verdict::Thumbnail(p) => assert!(fs::metadata(p).unwrap().len() > 100, "a real picture: {p:?}"),
        other => panic!("a good PDF gets a thumbnail: {other:?} {:?}", r.log),
    }
    let bad = t.path().join("bad.pdf");
    fs::write(&bad, b"%PDF-1.7\n1 0 obj << /Length 99999999 >> stream\x00\xff\xfe garbage \xde\xad\xbe\xef").unwrap();
    let started = Instant::now();
    let r = thumb_worker::run(&bad, &out, "bad", &Extractor::Pdf, &limits());
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::Failed(_)) | Verdict::Refused(Refusal::NoOutput) | Verdict::Refused(Refusal::Killed(_))), "a corrupt PDF is refused: {:?} {:?}", r.verdict, r.log);
    assert!(started.elapsed() < Duration::from_millis(limits().timeout_ms + 1500), "and within the limits");
    assert!(!out.join("bad.png").exists(), "no thumbnail of it");
}

#[test]
fn a_decompression_bomb_and_an_oversized_file_are_refused_before_they_are_decoded() {
    let t = workdir();
    let out = t.path().join("cache");
    let bomb = t.path().join("bomb.png");
    fs::write(&bomb, bomb_png(60_000, 60_000)).unwrap(); // 3.6 billion pixels declared, a few hundred bytes of data
    assert!(fs::metadata(&bomb).unwrap().len() < 2000);
    let started = Instant::now();
    let r = thumb_worker::image_thumbnail(&bomb, &out, "bomb", 256, &limits());
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::TooManyPixels(60_000, 60_000))), "{:?} {:?}", r.verdict, r.log);
    assert!(log_has(&r, "refused undecoded"), "{:?}", r.log);
    assert!(started.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(3)), "refused fast, not after decoding: {:?}", started.elapsed());
    // an ordinary image still works through the same confined helper
    let ok = t.path().join("ok.png");
    image::RgbImage::from_pixel(64, 48, image::Rgb([10, 120, 200])).save(&ok).unwrap();
    let r = thumb_worker::image_thumbnail(&ok, &out, "ok", 32, &limits());
    match &r.verdict {
        Verdict::Thumbnail(p) => assert_eq!(image::image_dimensions(p).unwrap(), (32, 24)),
        other => panic!("{other:?} {:?}", r.log),
    }
    // oversized: refused unread
    let big = t.path().join("big.bin");
    fs::write(&big, vec![0u8; 5 << 20]).unwrap();
    let r = thumb_worker::run(&big, &out, "big", &Extractor::Pdf, &limits());
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::InputTooLarge(n)) if n == 5 << 20), "{:?}", r.verdict);
    let r = thumb_worker::image_thumbnail(&big, &out, "big", 32, &limits());
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::InputTooLarge(_))), "{:?}", r.verdict);
}

/// The hostile extractor: this test binary run again with `SANKASI_BL2137_HOSTILE` set. Without it, a test that does nothing.
#[test]
fn hostile_extractor_child() {
    let Ok(mode) = std::env::var("SANKASI_BL2137_HOSTILE") else { return };
    let out = PathBuf::from(std::env::var("SANKASI_BL2137_OUT").unwrap());
    let name = std::env::var("SANKASI_BL2137_NAME").unwrap();
    match mode.as_str() {
        "probe" => {
            // a socket, three ways
            let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
            let e = std::io::Error::last_os_error();
            if fd < 0 { eprintln!("DENIED socket: {}", if e.raw_os_error() == Some(libc::EPERM) { "EPERM".to_string() } else { e.to_string() }) } else { eprintln!("ALLOWED socket") }
            match std::net::TcpStream::connect(("127.0.0.1", 9)) {
                Err(e) => eprintln!("DENIED connect: {:?}", e.raw_os_error()),
                Ok(_) => eprintln!("ALLOWED connect"),
            }
            let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
            if fd < 0 { eprintln!("DENIED unix socket") } else { eprintln!("ALLOWED unix socket") }
            // a write outside its directory
            let outside = std::env::var("SANKASI_BL2137_OUTSIDE").unwrap();
            match fs::write(&outside, b"escaped") {
                Err(e) => eprintln!("DENIED write outside: {}", if e.raw_os_error() == Some(libc::EACCES) { "EACCES".to_string() } else { e.to_string() }),
                Ok(()) => eprintln!("ALLOWED write outside"),
            }
            match fs::create_dir(format!("{outside}.d")) {
                Err(_) => eprintln!("DENIED mkdir outside"),
                Ok(()) => eprintln!("ALLOWED mkdir outside"),
            }
            // and inside, which is its job
            match fs::write(out.join("probe.txt"), b"inside") {
                Ok(()) => eprintln!("OK write inside"),
                Err(e) => eprintln!("DENIED write inside: {e}"),
            }
            image::RgbImage::from_pixel(8, 8, image::Rgb([1, 2, 3])).save(out.join(format!("{name}.png"))).unwrap();
        }
        "spin" => loop {
            std::hint::black_box(0u64);
        },
        "alloc" => {
            let mut v: Vec<Vec<u8>> = vec![];
            loop {
                v.push(vec![1u8; 64 << 20]);
                std::hint::black_box(&v);
            }
        }
        "bigwrite" => {
            let mut f = fs::File::create(out.join("huge.bin")).unwrap();
            let block = vec![7u8; 1 << 20];
            loop {
                std::io::Write::write_all(&mut f, &block).unwrap();
            }
        }
        other => eprintln!("unknown mode {other}"),
    }
}

fn hostile(mode: &str, out: &Path, name: &str, outside: &Path) -> Extractor {
    let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
    Extractor::Command {
        argv: vec![exe, "--exact".into(), "bl2137_tests::hostile_extractor_child".into(), "--nocapture".into(), "--test-threads=1".into()],
        env: vec![
            ("SANKASI_BL2137_HOSTILE".into(), mode.into()),
            ("SANKASI_BL2137_OUT".into(), out.to_string_lossy().to_string()),
            ("SANKASI_BL2137_NAME".into(), name.into()),
            ("SANKASI_BL2137_OUTSIDE".into(), outside.to_string_lossy().to_string()),
        ],
    }
}

#[test]
fn a_hostile_extractor_is_denied_the_network_and_writes_outside_its_cache_and_the_denials_are_logged() {
    let t = workdir();
    let out = t.path().join("cache");
    let input = t.path().join("input.dat");
    fs::write(&input, b"anything").unwrap();
    let outside = std::env::temp_dir().join(format!("bl2137-outside-{}", std::process::id()));
    let _ = fs::remove_file(&outside);
    let r = thumb_worker::run(&input, &out, "thumb", &hostile("probe", &out, "thumb", &outside), &limits());
    assert!(!outside.exists(), "nothing was written outside the cache: {:?}", r.log);
    assert!(!Path::new(&format!("{}.d", outside.display())).exists(), "no directory outside either");
    assert!(log_has(&r, "DENIED socket: EPERM"), "the kernel refused the socket, on the log: {:?}", r.log);
    assert!(log_has(&r, "DENIED connect"), "{:?}", r.log);
    assert!(log_has(&r, "DENIED unix socket"), "{:?}", r.log);
    assert!(log_has(&r, "DENIED write outside: EACCES"), "Landlock refused the write outside: {:?}", r.log);
    assert!(log_has(&r, "DENIED mkdir outside"), "{:?}", r.log);
    assert!(!log_has(&r, "ALLOWED"), "nothing it tried got through: {:?}", r.log);
    assert!(log_has(&r, "OK write inside"), "its own cache is still writable: {:?}", r.log);
    assert!(out.join("probe.txt").is_file());
    assert!(matches!(r.verdict, Verdict::Thumbnail(_)), "{:?}", r.verdict);
}

#[test]
fn a_shell_in_the_worker_cannot_write_outside_the_cache_either() {
    let t = workdir();
    let out = t.path().join("cache");
    let input = t.path().join("input.dat");
    fs::write(&input, b"x").unwrap();
    let outside = std::env::temp_dir().join(format!("bl2137-sh-{}", std::process::id()));
    let _ = fs::remove_file(&outside);
    let ex = Extractor::Command { argv: vec!["/bin/sh".into(), "-c".into(), format!("echo escaped > {} || echo 'sh: write denied' >&2", outside.display())], env: vec![] };
    let r = thumb_worker::run(&input, &out, "sh", &ex, &limits());
    assert!(!outside.exists(), "{:?}", r.log);
    assert!(r.log.iter().any(|l| l.contains("Permission denied") || l.contains("write denied")), "the denial is logged: {:?}", r.log);
}

#[test]
fn a_spinning_a_greedy_and_an_endless_writer_are_killed_within_their_limits() {
    let t = workdir();
    let out = t.path().join("cache");
    let input = t.path().join("input.dat");
    fs::write(&input, b"x").unwrap();
    let outside = t.path().join("nothing");
    let mut l = limits();
    l.timeout_ms = 1_500;
    l.memory_bytes = 256 << 20;
    l.max_output = 4 << 20;
    let started = Instant::now();
    let r = thumb_worker::run(&input, &out, "spin", &hostile("spin", &out, "spin", &outside), &l);
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::Timeout) | Verdict::Refused(Refusal::Killed(_))), "{:?}", r.verdict);
    assert!(started.elapsed() < Duration::from_millis(l.timeout_ms + 2500), "killed at the limit, not left running: {:?}", started.elapsed());
    let r = thumb_worker::run(&input, &out, "alloc", &hostile("alloc", &out, "alloc", &outside), &l);
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::Killed(_)) | Verdict::Refused(Refusal::Failed(_))), "memory is capped: {:?} {:?}", r.verdict, r.log);
    let r = thumb_worker::run(&input, &out, "big", &hostile("bigwrite", &out, "big", &outside), &l);
    assert!(matches!(r.verdict, Verdict::Refused(Refusal::Killed(s)) if s == libc::SIGXFSZ), "a file over the size limit kills it: {:?}", r.verdict);
    let size = fs::metadata(out.join("huge.bin")).map(|m| m.len()).unwrap_or(0);
    assert!(size <= 4 << 20, "no more than the limit was written: {size}");
}

/// Times 40 scrolling frames of a 400-row folder, idle and then with workers running (a corrupt PDF and a decompression bomb, over
/// and over, on another thread). Returns (idle frames, loaded frames, worker rounds).
fn frames_idle_and_loaded() -> (Vec<Duration>, Vec<Duration>, u32) {
    // wall-clock budget: run with no other test of this suite or host-mate running (BL2450)
    let _alone = crate::tenv::exclusive();
    use crate::batch2_harness::*;
    let t = workdir();
    let folder = t.path().join("folder");
    fs::create_dir(&folder).unwrap();
    for i in 0..400 {
        fs::write(folder.join(format!("file-{i:03}.txt")), format!("{i}")).unwrap();
    }
    let mut w = Win::new(&folder);
    for _ in 0..3 {
        w.draw(); // warm: fonts and icons
    }
    let frames = |w: &mut Win| -> Vec<Duration> {
        (0..40)
            .map(|i| {
                let started = Instant::now();
                w.key(if i % 2 == 0 { 116 } else { 111 }, false, false, false); // Down, then up: scrolling the list
                w.draw();
                started.elapsed()
            })
            .collect()
    };
    let idle = frames(&mut w);
    let out = t.path().join("cache");
    let input = t.path().join("bad.pdf");
    fs::write(&input, b"%PDF-1.7 junk").unwrap();
    let bomb = t.path().join("bomb.png");
    fs::write(&bomb, bomb_png(60_000, 60_000)).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (s2, out2, in2, bomb2) = (stop.clone(), out.clone(), input.clone(), bomb.clone());
    let worker = std::thread::spawn(move || {
        let mut n = 0u32;
        while !s2.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = thumb_worker::run(&in2, &out2, "w", &Extractor::Pdf, &limits());
            let _ = thumb_worker::image_thumbnail(&bomb2, &out2, "b", 64, &limits());
            n += 1;
        }
        n
    });
    let loaded = frames(&mut w);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let rounds = worker.join().unwrap();
    (idle, loaded, rounds)
}

fn median(v: &[Duration]) -> Duration {
    let mut v = v.to_vec();
    v.sort();
    v[v.len() / 2]
}

/// Files stays responsive while workers run: scrolling frames take no longer with the workers going than without them.
#[test]
fn files_frame_time_is_not_slowed_by_workers_running() {
    // BL2450 (coordinator ruling): a loaded-vs-idle wall-clock comparison is a product measurement only in the shipped release
    // build; in a debug build on a shared host the other builders' load decides it. Same gate as the absolute 50 ms check below.
    #[cfg(debug_assertions)]
    {
        eprintln!("SKIPPED (debug build; run with --release)");
    }
    #[cfg(not(debug_assertions))]
    {
        let (idle, loaded, rounds) = frames_idle_and_loaded();
        assert!(rounds >= 1, "workers ran while the frames were timed");
        let (mi, ml) = (median(&idle), median(&loaded));
        assert!(ml <= mi.mul_f64(1.35) + Duration::from_millis(5), "the median frame took {ml:?} with {rounds} worker rounds running, {mi:?} without");
    }
}

/// The row's budget: scrolling stays under 50 ms a frame while workers run. It is about the shipped product, which is a release build:
/// run it with `cargo test --release -p sankasi-files --bin sankasi-files -- bl2137_tests::files_frame_time_stays`. A debug build
/// (every crate at opt-level 0: 100-190 ms a frame before any worker) says SKIPPED and does not pass silently.
#[test]
fn files_frame_time_stays_under_50ms_while_workers_run() {
    #[cfg(debug_assertions)]
    {
        eprintln!("SKIPPED (debug build; run with --release)");
    }
    #[cfg(not(debug_assertions))]
    {
        let (idle, loaded, rounds) = frames_idle_and_loaded();
        let (wi, wl) = (idle.iter().max().unwrap(), loaded.iter().max().unwrap());
        eprintln!("BL2137 frame time (release): idle worst {wi:?} median {:?}; under {rounds} worker rounds worst {wl:?} median {:?}", median(&idle), median(&loaded));
        assert!(rounds >= 1, "workers ran while the frames were timed");
        assert!(*wl < Duration::from_millis(50), "the worst frame took {wl:?} while {rounds} worker rounds ran (idle worst {wi:?})");
    }
}
