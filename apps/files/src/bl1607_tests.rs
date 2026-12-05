//! BL1607: checksums against the system's own sha256sum / b2sum.
use crate::checksum::*;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{Duration, Instant};

fn pattern(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i.wrapping_mul(31).wrapping_add(i >> 8)) as u8).collect()
}

fn system_sum(tool: &str, p: &Path) -> String {
    let out = Command::new(tool).arg(p).output().unwrap();
    String::from_utf8(out.stdout).unwrap().split_whitespace().next().unwrap().to_string()
}

#[test]
fn sha256_of_a_10_mib_fixture_matches_sha256sum() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("fixture.bin");
    fs::write(&p, pattern(10 * 1024 * 1024)).unwrap();
    let got = ChecksumJob::spawn(vec![p.clone()], Algo::Sha256).wait();
    let JobResult::Done(v) = got else { panic!("{got:?}") };
    assert_eq!(v[0].1, system_sum("sha256sum", &p));
    assert_eq!(v[0].1.len(), 64);
    // and the textbook vector
    let abc = d.path().join("abc");
    fs::write(&abc, "abc").unwrap();
    let JobResult::Done(v) = ChecksumJob::spawn(vec![abc], Algo::Sha256).wait() else { panic!() };
    assert_eq!(v[0].1, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn blake2b_matches_the_rfc_vector_and_b2sum_across_block_boundaries() {
    let d = tempfile::tempdir().unwrap();
    let abc = d.path().join("abc");
    fs::write(&abc, "abc").unwrap();
    let JobResult::Done(v) = ChecksumJob::spawn(vec![abc], Algo::Blake2b512).wait() else { panic!() };
    assert_eq!(
        v[0].1,
        "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
    );
    for n in [0usize, 1, 127, 128, 129, 255, 256, 257, 65_536, 1_000_003] {
        let p = d.path().join(format!("f{n}"));
        fs::write(&p, pattern(n)).unwrap();
        let JobResult::Done(v) = ChecksumJob::spawn(vec![p.clone()], Algo::Blake2b512).wait() else { panic!() };
        assert_eq!(v[0].1, system_sum("b2sum", &p), "length {n}");
    }
}

#[test]
fn a_pasted_digest_is_compared_and_a_wrong_one_is_a_mismatch() {
    let actual = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(compare(actual, actual, Algo::Sha256), Verdict::Match);
    assert_eq!(compare(actual, &format!("  {}  \n", actual.to_uppercase()), Algo::Sha256), Verdict::Match);
    assert_eq!(compare(actual, &format!("{actual}  abc.txt"), Algo::Sha256), Verdict::Match, "sha256sum output pastes fine");
    let wrong = "0".repeat(64);
    assert_eq!(compare(actual, &wrong, Algo::Sha256), Verdict::Mismatch { expected: wrong.clone(), actual: actual.to_string() });
    assert_eq!(compare(actual, "hello", Algo::Sha256), Verdict::NotADigest);
    assert_eq!(compare(actual, &"a".repeat(63), Algo::Sha256), Verdict::NotADigest);
    // inspector and selection summary wording
    let m = ChecksumState::after_compare(actual, &compare(actual, &wrong, Algo::Sha256));
    assert_eq!(m, ChecksumState::Mismatch);
    assert!(m.inspector_line(Algo::Sha256).unwrap().contains("does not match"));
    let ok = ChecksumState::after_compare(actual, &Verdict::Match);
    assert_eq!(ok.inspector_line(Algo::Sha256).unwrap(), "Verified hash available");
    assert_eq!(ok.summary_note(Algo::Sha256).unwrap(), "Verified hash available");
    assert_eq!(ChecksumState::NotComputed.inspector_line(Algo::Sha256).unwrap(), "SHA-256 available");
    assert_eq!(ChecksumState::NotComputed.summary_note(Algo::Sha256).unwrap(), "SHA-256 available");
}

#[test]
fn cancelling_mid_hash_stops_within_200_ms() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("big.bin");
    let f = fs::File::create(&p).unwrap();
    f.set_len(2u64 << 30).unwrap(); // 2 GiB sparse: seconds of hashing if not cancelled
    drop(f);
    let job = ChecksumJob::spawn(vec![p], Algo::Sha256);
    while job.progress() == 0.0 {
        std::thread::sleep(Duration::from_millis(2));
    }
    let t = Instant::now();
    job.cancel();
    let r = job.wait();
    let took = t.elapsed();
    assert_eq!(r, JobResult::Cancelled);
    assert!(took < Duration::from_millis(200), "cancel took {took:?}");
}

#[test]
fn hashing_100_mib_never_stalls_ui_frames() {
    crate::tenv::isolated(|| {
    crate::tenv::retry_timing(hashing_100_mib_attempt);
    });
}

fn hashing_100_mib_attempt() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("hundred.bin");
    fs::write(&p, pattern(100 * 1024 * 1024)).unwrap();
    let mut job = ChecksumJob::spawn(vec![p.clone()], Algo::Sha256);
    // a stand-in UI loop at about 120 frames a second. A frame is held up when the UI thread itself works too long on it (hashing
    // on the UI thread would): its own CPU time per frame, so a busy host cannot fake a stall.
    let (mut worst, mut frames) = (Duration::ZERO, 0);
    let result = loop {
        std::thread::sleep(Duration::from_millis(8));
        frames += 1;
        let c0 = crate::tenv::thread_cpu_time();
        let _ = job.progress();
        let r = job.try_result();
        worst = worst.max(crate::tenv::thread_cpu_time().saturating_sub(c0));
        if let Some(r) = r {
            break r;
        }
    };
    let JobResult::Done(v) = result else { panic!("{result:?}") };
    assert_eq!(v[0].1, system_sum("sha256sum", &p));
    assert!(frames > 5, "the hash was slow enough to observe frames: {frames}");
    assert!(worst < Duration::from_millis(16), "a frame was held up by {worst:?}");
}

#[test]
fn an_unreadable_file_reports_a_plain_failure() {
    let _ = (AtomicBool::new(false), AtomicU64::new(0));
    let r = ChecksumJob::spawn(vec!["/nonexistent/zzz".into()], Algo::Sha256).wait();
    let JobResult::Failed(m) = r else { panic!() };
    assert!(m.contains("no longer there"));
}
