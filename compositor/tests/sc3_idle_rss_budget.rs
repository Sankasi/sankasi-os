//! SC3 idle RSS budget test (headless).
//!
//! Enforces that the compositor idle RSS stays within the headless budget
//! documented in docs/lt-audit.md. Runs with SANKASI_TEST_OUTPUT=1 (CPU
//! backend) so it can execute in CI without a GPU.
//!
//! Budget: compositor ≤ 50 MiB at idle (no clients, no glass/shadow surfaces).
//! This catches regressions from eager shader compilation, unbounded caches,
//! or leaked GPU state that would inflate RSS on NVIDIA hardware.

use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const BUDGET_MIB: u64 = 50;
const SETTLE_SECS: u64 = 5;
const SAMPLE_SECS: u64 = 10;

fn get_rss_kib(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{}/status", pid)).ok()?;
    for line in status.lines() {
        if line.starts_with("VmRSS:") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                return parts[1].parse::<u64>().ok();
            }
        }
    }
    None
}

#[test]
fn sc3_idle_rss_within_budget() {
    // Skip if not running on Linux (RSS measurement requires /proc)
    if !std::path::Path::new("/proc/self/status").exists() {
        eprintln!("SKIP: /proc not available");
        return;
    }

    let mut child = Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
        .env("SANKASI_TEST_OUTPUT", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to start compositor");

    let pid = child.id();

    // Wait for compositor to settle (shader init, event loop startup)
    thread::sleep(Duration::from_secs(SETTLE_SECS));

    // Sample RSS over SAMPLE_SECS, take the maximum
    let mut max_rss_kib: u64 = 0;
    let samples = SAMPLE_SECS * 2; // sample every 500ms
    for _ in 0..samples {
        if let Some(rss) = get_rss_kib(pid) {
            max_rss_kib = max_rss_kib.max(rss);
        }
        thread::sleep(Duration::from_millis(500));
    }

    // Clean up
    let _ = child.kill();
    let _ = child.wait();

    let rss_mib = max_rss_kib / 1024;
    println!(
        "SC3 headless idle RSS: {} MiB (budget: {} MiB)",
        rss_mib, BUDGET_MIB
    );

    assert!(
        rss_mib <= BUDGET_MIB,
        "SC3 FAIL: compositor idle RSS {} MiB exceeds headless budget of {} MiB. \
         Check for eager shader compilation, unbounded caches, or leaked state.",
        rss_mib,
        BUDGET_MIB
    );
}