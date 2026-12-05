use super::*;
use std::fs;

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--help").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// zip, tar and xz: every build host has them, so a missing one fails the test rather than skipping it.
fn tools_present() -> bool {
    for t in ["zip", "tar", "xz"] {
        assert!(have(t), "{t} must be installed to run these tests");
    }
    true
}

/// 7z is the OS's tool for .7z and encrypted archives; some build hosts do not have it, and then the tests that need it say SKIPPED.
fn seven_zip() -> bool {
    if !have("7z") {
        eprintln!("SKIPPED (7z is not installed on this host)");
        return false;
    }
    true
}

/// A folder of `n` files of `size` bytes of pseudo-random (incompressible) data.
fn folder(root: &Path, name: &str, n: usize, size: usize) -> PathBuf {
    let d = root.join(name);
    fs::create_dir_all(d.join("sub")).unwrap();
    let mut x: u64 = 0x9E3779B97F4A7C15;
    for i in 0..n {
        let mut v = vec![0u8; size];
        for b in v.iter_mut() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *b = x as u8;
        }
        let p = if i % 2 == 0 { d.join(format!("f{i:03}.bin")) } else { d.join("sub").join(format!("g{i:03}.bin")) };
        fs::write(p, v).unwrap();
    }
    d
}

#[test]
fn bl2634_progress_is_published_every_100ms_or_at_one_percent_whichever_is_sooner() {
    let t0 = Instant::now();
    let mut th = Throttle::new();
    assert!(th.should_publish(t0, 0), "the first is published");
    assert!(!th.should_publish(t0 + Duration::from_millis(30), 0), "nothing moved and 100 ms have not passed");
    assert!(th.should_publish(t0 + Duration::from_millis(40), 1), "1 % moved: at once, before the 100 ms");
    assert!(!th.should_publish(t0 + Duration::from_millis(80), 1));
    assert!(th.should_publish(t0 + Duration::from_millis(141), 1), "100 ms since the last publication: published although the percentage did not move");
    assert_eq!(PUBLISH_EVERY, Duration::from_millis(100));
}

#[test]
fn bl2634_every_format_compresses_a_folder_into_an_archive_that_reads_back() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "Project", 6, 20_000);
    for f in Format::ALL.into_iter().filter(|f| *f != Format::SevenZ || seven_zip()) {
        if f == Format::TarZst {
            assert!(have("zstd"), "zstd must be installed to run these tests");
        }
        let mut job = compress(&src, d.path(), f).unwrap();
        let p = job.wait(Duration::from_secs(60));
        let State::Done(archive) = p.state.clone() else { panic!("{f:?}: {p:?}") };
        assert!(archive.exists() && archive.to_string_lossy().ends_with(f.ext()), "{archive:?}");
        assert_eq!(p.percent, 100);
        let l = list(&archive, None).unwrap_or_else(|e| panic!("{f:?}: {e:?}"));
        let files: Vec<&str> = l.entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
        assert_eq!(files.len(), 6, "{f:?}: {files:?}");
        assert!(files.iter().all(|n| n.starts_with("Project/")), "entries are named relative to the folder's parent: {files:?}");
        assert!(!d.path().read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".partial")), "no partial file is left");
    }
    // a second archive of the same folder gets its own name
    let mut again = compress(&src, d.path(), Format::Zip).unwrap();
    let p = again.wait(Duration::from_secs(60));
    assert_eq!(p.state, State::Done(d.path().join("Project (2).zip")));
}

#[test]
fn bl2634_progress_climbs_to_100_with_the_file_being_packed_and_cancel_leaves_no_archive() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "Big", 40, 1_500_000);
    // a whole run: monotonic percent, a file name, several publications
    let mut job = compress(&src, d.path(), Format::TarXz).unwrap();
    let mut seen: Vec<(u8, String)> = Vec::new();
    let end = Instant::now() + Duration::from_secs(120);
    while Instant::now() < end {
        let p = job.progress();
        seen.push((p.percent, p.file.clone()));
        if p.state != State::Running {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let fin = job.wait(Duration::from_secs(30));
    assert!(matches!(fin.state, State::Done(_)), "{fin:?}");
    assert!(seen.windows(2).all(|w| w[1].0 >= w[0].0), "the percentage never goes back");
    assert!(seen.iter().any(|(_, f)| f.starts_with("Big/")), "the file being packed is named");
    assert!(fin.updates >= 3, "progress was published along the way ({} times)", fin.updates);
    assert!(fin.elapsed > Duration::ZERO);
    // cancel part-way: nothing is left
    let d2 = tempfile::tempdir().unwrap();
    let src2 = folder(d2.path(), "Big", 40, 1_500_000);
    let mut job = compress(&src2, d2.path(), Format::TarXz).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().updates == 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(2));
    }
    job.cancel();
    let p = job.wait(Duration::from_secs(30));
    assert_eq!(p.state, State::Cancelled, "{p:?}");
    let left: Vec<String> = d2.path().read_dir().unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left, vec!["Big".to_string()], "no archive and no partial file remain: {left:?}");
}

#[test]
fn bl2635_the_destination_is_a_folder_named_after_the_archive_or_the_archives_own_folder() {
    assert_eq!(archive_stem("report.tar.xz"), "report");
    assert_eq!(archive_stem("photos.ZIP"), "photos");
    assert_eq!(archive_stem("data.7z"), "data");
    assert_eq!(archive_stem("a.b.tgz"), "a.b");
    assert_eq!(archive_stem("plain"), "plain");
    assert_eq!(destination(Path::new("/home/me/Downloads/report.tar.xz"), false), PathBuf::from("/home/me/Downloads/report"));
    assert_eq!(destination(Path::new("/home/me/Downloads/report.tar.xz"), true), PathBuf::from("/home/me/Downloads"), "Extract Here");
    assert!(can_read(Path::new("x.rar")) && can_read(Path::new("x.7z")) && !can_read(Path::new("x.pdf")));
}

/// secret/a.txt and secret/b.txt in secret.zip.
fn make_zip(dir: &Path) -> PathBuf {
    let src = dir.join("secret");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("b.txt"), "bravo").unwrap();
    let out = dir.join("secret.zip");
    assert!(Command::new("zip").args(["-r", "-q"]).arg(&out).arg("secret").current_dir(dir).status().unwrap().success());
    out
}

fn make_7z(dir: &Path, password: Option<&str>) -> PathBuf {
    let src = dir.join("secret");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("b.txt"), "bravo").unwrap();
    let out = dir.join("secret.7z");
    let mut c = Command::new("7z");
    c.args(["a", "-y", "-bso0", "-bsp0"]);
    if let Some(p) = password {
        c.arg(format!("-p{p}")).arg("-mhe=on");
    }
    c.arg(&out).arg("secret").current_dir(dir);
    assert!(c.status().unwrap().success());
    out
}

#[test]
fn bl2635_an_encrypted_archive_asks_for_the_password_and_a_wrong_one_asks_again() {
    if !seven_zip() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let archive = make_7z(d.path(), Some("hunter2"));
    assert_eq!(list(&archive, None), Err(ListError::Password), "listing needs the password");
    assert_eq!(list(&archive, Some("nope")), Err(ListError::Password));
    let l = list(&archive, Some("hunter2")).unwrap();
    assert!(l.encrypted && l.entries.iter().any(|e| e.name == "secret/a.txt"));
    let dest = d.path().join("out");
    let mut job = extract(&archive, &dest, None, Resolution::Rename).unwrap();
    assert_eq!(job.wait(Duration::from_secs(30)).state, State::NeedsPassword, "no password: the prompt");
    let mut job = extract(&archive, &dest, Some("nope".into()), Resolution::Rename).unwrap();
    assert_eq!(job.wait(Duration::from_secs(30)).state, State::NeedsPassword, "a wrong password: the prompt again");
    assert!(!dest.exists(), "nothing was written");
    let mut job = extract(&archive, &dest, Some("hunter2".into()), Resolution::Rename).unwrap();
    let p = job.wait(Duration::from_secs(30));
    assert_eq!(p.state, State::Done(dest.clone()), "{p:?}");
    assert_eq!(fs::read_to_string(dest.join("secret/b.txt")).unwrap(), "bravo");
}

#[test]
fn bl2635_names_that_exist_are_listed_and_skip_replace_and_rename_each_do_what_they_say() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    // a zip, read and written by this process, so the test runs on every host
    let archive = make_zip(d.path());
    let l = list(&archive, None).unwrap();
    assert!(!l.encrypted);
    let run = |res: Resolution| -> (PathBuf, State) {
        let dest = d.path().join(format!("dest-{res:?}"));
        fs::create_dir_all(dest.join("secret")).unwrap();
        fs::write(dest.join("secret/a.txt"), "OLD").unwrap();
        let c = conflicts(&l, &dest);
        assert_eq!(c, vec!["secret/a.txt".to_string()], "only the name that exists is a conflict");
        let mut job = extract(&archive, &dest, None, res).unwrap();
        (dest, job.wait(Duration::from_secs(30)).state)
    };
    let (dest, st) = run(Resolution::Skip);
    assert!(matches!(st, State::Done(_)));
    assert_eq!(fs::read_to_string(dest.join("secret/a.txt")).unwrap(), "OLD", "skip keeps the old file");
    assert_eq!(fs::read_to_string(dest.join("secret/b.txt")).unwrap(), "bravo", "and extracts the rest");
    let (dest, st) = run(Resolution::Replace);
    assert!(matches!(st, State::Done(_)));
    assert_eq!(fs::read_to_string(dest.join("secret/a.txt")).unwrap(), "alpha");
    let (dest, st) = run(Resolution::Rename);
    assert!(matches!(st, State::Done(_)));
    assert_eq!(fs::read_to_string(dest.join("secret/a.txt")).unwrap(), "OLD");
    assert_eq!(fs::read_to_string(dest.join("secret/a (2).txt")).unwrap(), "alpha", "both are kept");
    assert_eq!(Resolution::ALL.len(), 3, "the dialog offers skip, replace and rename");
    // no staging folder is left beside the destination
    assert!(!d.path().read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".extracting-")));
}

#[test]
fn bl2635_extraction_reports_progress_and_cancel_leaves_nothing() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "Big", 30, 1_500_000);
    let mut c = compress(&src, d.path(), Format::TarGz).unwrap();
    let State::Done(archive) = c.wait(Duration::from_secs(60)).state else { panic!() };
    let dest = d.path().join("Big-out");
    let mut job = extract(&archive, &dest, None, Resolution::Rename).unwrap();
    let mut last = 0u8;
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().state == State::Running && Instant::now() < end {
        let p = job.progress();
        assert!(p.percent >= last, "the percentage never goes back");
        last = p.percent;
        std::thread::sleep(Duration::from_millis(5));
    }
    let p = job.wait(Duration::from_secs(30));
    assert_eq!(p.state, State::Done(dest.clone()), "{p:?}");
    assert_eq!(p.percent, 100);
    assert_eq!(tree_bytes(&dest), tree_bytes(&src), "everything arrived");
    // cancel
    let dest2 = d.path().join("Big-cancel");
    let mut job = extract(&archive, &dest2, None, Resolution::Rename).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    job.cancel();
    let p = job.wait(Duration::from_secs(30));
    assert!(matches!(p.state, State::Cancelled | State::Done(_)), "{p:?}");
    if p.state == State::Cancelled {
        assert!(!dest2.exists(), "a cancelled extraction leaves no destination");
    }
    assert!(!d.path().read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".extracting-")), "no staging folder");
}

// ── BL2512: size estimate, 500 MB tar.xz integrity, cancel-mid-extract orphan cleanup ──

/// BL2512: compress ~500 MB to tar.xz, verify archive integrity (all files present and
/// sizes match) and that the size estimate is within 5 % of the actual archive size.
#[test]
fn bl2512_compress_500mb_tar_xz_size_estimate_within_5_percent_and_archive_intact() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    // ~500 MB: 50 files × 10 MB of incompressible pseudo-random data
    let src = folder(d.path(), "BigProject", 50, 10_000_000);
    let raw_bytes = tree_bytes(&src);
    assert!(raw_bytes >= 490_000_000, "source must be ~500 MB (got {})", raw_bytes);

    let estimate = estimate_compress_size(&src, Format::TarXz);
    assert!(estimate > 0, "BL2512: estimate must be positive");

    let mut job = compress(&src, d.path(), Format::TarXz).unwrap();
    let p = job.wait(Duration::from_secs(600));
    let State::Done(archive) = &p.state else { panic!("BL2512: compress failed: {:?}", p.state) };
    assert!(archive.exists(), "BL2512: archive must exist");

    let actual = std::fs::metadata(archive).unwrap().len();
    // The estimate is raw + overhead (an upper bound for incompressible data).
    // It must be at least as large as the actual archive and within 5% above it.
    assert!(
        estimate >= actual,
        "BL2512: estimate {} must be >= actual {} (upper bound)",
        estimate, actual
    );
    let overshoot = (estimate as f64 - actual as f64) / actual as f64;
    assert!(
        overshoot <= 0.05,
        "BL2512: estimate {} must be within 5% above actual {} (overshoot {:.3})",
        estimate, actual, overshoot
    );

    // Archive integrity: list entries and verify all 50 files are present with correct sizes.
    let listing = list(archive, None).expect("BL2512: archive must be readable");
    let files: Vec<&Entry> = listing.entries.iter().filter(|e| !e.is_dir).collect();
    assert_eq!(files.len(), 50, "BL2512: archive must contain all 50 files, got {}", files.len());
    for entry in &files {
        assert_eq!(entry.size, 10_000_000, "BL2512: file {} must be 10 MB, got {}", entry.name, entry.size);
    }
}

/// BL2512: cancel mid-extract leaves no orphan files — no destination folder, no staging
/// folder, no partial files anywhere under the temp directory.
#[test]
fn bl2512_cancel_mid_extract_leaves_no_orphan_files() {
    tools_present();
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "ExtractCancel", 40, 5_000_000);
    let mut c = compress(&src, d.path(), Format::TarGz).unwrap();
    let State::Done(archive) = c.wait(Duration::from_secs(120)).state else { panic!("compress failed") };

    let dest = d.path().join("ExtractCancel-out");
    let mut job = extract(&archive, &dest, None, Resolution::Rename).unwrap();

    // Wait until some progress has been made (at least 1 %), then cancel.
    let deadline = Instant::now() + Duration::from_secs(60);
    while job.progress().percent < 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    job.cancel();
    let p = job.wait(Duration::from_secs(30));
    assert!(matches!(p.state, State::Cancelled | State::Done(_)), "BL2512: unexpected state {:?}", p.state);

    if p.state == State::Cancelled {
        assert!(!dest.exists(), "BL2512: cancelled extraction must leave no destination folder");
    }

    // No staging folders or partial files anywhere under the temp directory.
    let orphans: Vec<_> = walkdir::WalkDir::new(d.path())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            name.contains(".extracting-") || name.ends_with(".partial")
        })
        .map(|e| e.path().to_path_buf())
        .collect();
    assert!(orphans.is_empty(), "BL2512: no orphan staging/partial files after cancel: {:?}", orphans);
}

/// BL2512: estimate_compress_size returns a positive value for every format and tracks
/// tree_bytes proportionally.
#[test]
fn bl2512_estimate_compress_size_returns_positive_for_every_format() {
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "Estimate", 4, 100_000);
    let raw = tree_bytes(&src);
    for f in Format::ALL {
        let est = estimate_compress_size(&src, f);
        assert!(est > 0, "BL2512: estimate for {:?} must be positive", f);
        // The estimate is raw + container overhead, so it exceeds raw for any non-empty source.
    assert!(est >= raw, "BL2512: estimate for {:?} ({}) must be >= raw ({})", f, est, raw);
    }
}

#[test]
fn bl2634_a_tar_zst_is_written_listed_and_extracted() {
    tools_present();
    assert!(have("zstd"));
    let d = tempfile::tempdir().unwrap();
    let src = folder(d.path(), "Z", 5, 30_000);
    let mut job = compress(&src, d.path(), Format::TarZst).unwrap();
    let State::Done(archive) = job.wait(Duration::from_secs(60)).state else { panic!() };
    assert!(archive.to_string_lossy().ends_with(".tar.zst"));
    let l = list(&archive, None).unwrap();
    assert_eq!(l.entries.iter().filter(|e| !e.is_dir).count(), 5);
    assert_eq!(archive_stem("Z.tar.zst"), "Z");
    assert!(can_read(&archive));
    let dest = d.path().join("Z-out");
    let mut ex = extract(&archive, &dest, None, Resolution::Rename).unwrap();
    let p = ex.wait(Duration::from_secs(60));
    assert_eq!(p.state, State::Done(dest.clone()), "{p:?}");
    assert_eq!(tree_bytes(&dest), tree_bytes(&src), "everything arrived");
    assert!(!d.path().read_dir().unwrap().any(|e| { let n = e.unwrap().file_name().to_string_lossy().into_owned(); n.contains("zst-tar") || n.contains(".extracting-") }), "no temp files");
}
