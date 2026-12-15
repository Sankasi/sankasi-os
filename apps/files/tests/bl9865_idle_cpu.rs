//! BL9865: Files that nobody touches is idle: under 2 % of one core ten seconds after its launch, also over a home with more text than the index
//! gets through in that time and a log that another program writes to all the while. The real app runs against a private headless server.
use sankasi_compositor::probe::AppRun;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Processor time of `pid` and its ended children, in seconds.
fn cpu(pid: u32) -> f64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("the app runs");
    let ticks: u64 = stat[stat.rfind(')').unwrap() + 2..].split(' ').skip(11).take(4).map(|f| f.parse::<u64>().unwrap()).sum();
    ticks as f64 / unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64
}

/// `bytes` of text without two equal words: the dearest to index.
fn text(seed: u64, bytes: usize) -> String {
    let (mut x, mut s) = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, String::with_capacity(bytes + 16));
    while s.len() < bytes {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push_str(&format!("{:x} ", x >> 24));
    }
    s
}

#[test]
fn bl9865_files_is_idle_ten_seconds_after_its_launch() {
    let root = tempfile::tempdir().unwrap();
    let docs = root.path().join("Documents");
    for n in 0..1500u64 {
        let dir = docs.join(format!("project-{}", n % 30));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("note-{n}.txt")), text(n + 1, 60_000)).unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_sankasi-files"));
    command.arg(&docs);
    let mut run = AppRun::launch(command, "sankasi-files", root.path(), Duration::from_secs(60)).expect("the app must paint");

    let stop = Arc::new(AtomicBool::new(false));
    let (done, log, line) = (stop.clone(), root.path().join("Documents/project-0/app.log"), text(77, 500_000));
    let writer = std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            std::fs::write(&log, &line).unwrap();
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    let mut wait = |s: u64| {
        let end = Instant::now() + Duration::from_secs(s);
        while Instant::now() < end {
            run.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        (cpu(run.pid()), Instant::now())
    };
    let (launched, _) = wait(10);
    let (c0, t0) = wait(0);
    let (c1, t1) = wait(20);
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    let share = (c1 - c0) / (t1 - t0).as_secs_f64() * 100.0;
    eprintln!("BL9865 Files: {launched:.2} s of processor time in the first 10 s, then {share:.2} % of a core");
    assert!(share < 2.0, "Files with nobody using it takes {share:.1} % of a core");
}
