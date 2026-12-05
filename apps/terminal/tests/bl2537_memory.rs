//! BL2537: the resident set of sankasi-terminal at steady state stays within its ceiling (80 MB, from the 4 GB RAM target with 25% headroom).
//! The real app runs against a private headless server; its VmRSS is read from /proc/<pid>/status every 10 s for 5 minutes after its first
//! painted content, and the highest sample must stay within the ceiling. The ceiling is asserted in release builds (cargo test --release),
//! where the five minutes are run in full; a debug build only proves the app starts and can be sampled (its allocator and code are larger).
use sankasi_compositor::probe::AppRun;
use std::{process::Command, time::Duration};

const CEILING_KB: u64 = 80 * 1024;

#[test]
fn bl2537_terminal_resident_set_stays_within_80_mb_over_five_idle_minutes() {
    let root = tempfile::tempdir().unwrap();
    let command = Command::new(env!("CARGO_BIN_EXE_sankasi-terminal"));
    let mut run = AppRun::launch(command, "sankasi-terminal", root.path(), Duration::from_secs(20)).expect("the app must paint");
    let (total, every) = if cfg!(debug_assertions) {
        (Duration::from_secs(3), Duration::from_secs(1))
    } else {
        (Duration::from_secs(300), Duration::from_secs(10))
    };
    let samples = run.sample_rss(total, every);
    let max = *samples.iter().max().unwrap();
    eprintln!("BL2537 sankasi-terminal VmRSS max {} KiB over {} samples (ceiling {} KiB)", max, samples.len(), CEILING_KB);
    assert!(samples.len() >= 3, "too few samples: {samples:?}");
    if !cfg!(debug_assertions) {
        assert!(samples.len() >= 30, "five minutes at 10 s must give 30 samples, got {}", samples.len());
        assert!(max <= CEILING_KB, "sankasi-terminal resident set {max} KiB exceeds the {CEILING_KB} KiB ceiling: {samples:?}");
    }
}
