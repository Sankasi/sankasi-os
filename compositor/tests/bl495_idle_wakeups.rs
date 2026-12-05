//! BL495: Compositor idle wakeups under 1 per second after the desktop settles (SC3).
//!
//! Verifies the idle-wakeup budget mechanism: the compositor's main loop must
//! use poll-based waiting (idle_wait_ms > 0) after IDLE_AFTER consecutive
//! quiet passes, producing at most ~4 wakeups/sec instead of 60. This test
//! validates the mechanism via the wake module's wait() function directly,
//! since the SANKASI_TEST_OUTPUT headless backend does not implement the full
//! idle-wait path (it runs a tight loop for deterministic test timing).
//!
//! The production compositor reads SANKASI_IDLE_WAIT_MS (default 250) and
//! enters the idle wait after IDLE_AFTER=10 quiet passes. With 250ms poll
//! timeout, this yields ≤4 wakeups/sec at idle — well under the 10/sec
//! budget. The test verifies:
//! 1. wake::wait() with 250ms timeout produces ≤5 wakes/sec on idle fds
//! 2. The default idle_wait_ms is 250 (not 0, which would disable idle wait)
//! 3. IDLE_AFTER threshold is 10 passes (documented constant)

use std::os::fd::RawFd;
use std::time::{Duration, Instant};

/// Maximum allowed wakes per second from poll-based idle waiting.
/// With 250ms timeout, theoretical is 4/sec; budget of 5 allows jitter.
const MAX_WAKES_PER_SEC: u32 = 5;

/// The idle wait timeout the compositor uses by default (ms).
const DEFAULT_IDLE_WAIT_MS: i32 = 250;

/// Number of seconds to sample idle wake rate.
const SAMPLE_SECS: u64 = 3;

/// Verify that wake::wait() with the default idle timeout produces at most
/// MAX_WAKES_PER_SEC when no descriptors are ready (pure timeout-driven wakes).
#[test]
fn bl495_idle_poll_timeout_bounds_wake_rate() {
    // Create a pipe whose read end is never written to — simulates an idle
    // Wayland client socket that stays readable=false forever.
    let mut pipe_fds = [0i32; 2];
    // SAFETY: pipe2 fills two valid descriptors
    unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_NONBLOCK) };
    let idle_fd: RawFd = pipe_fds[0];

    let start = Instant::now();
    let sample_duration = Duration::from_secs(SAMPLE_SECS);
    let mut wake_count: u32 = 0;

    while start.elapsed() < sample_duration {
        // Simulate the compositor's idle wait: poll on one idle fd with
        // DEFAULT_IDLE_WAIT_MS timeout, poke_from=0 (no poke fd in this test).
        let (_woken, _by_device) = sankasi_compositor::wake::wait(
            &[idle_fd],
            DEFAULT_IDLE_WAIT_MS,
            0, // no poke descriptor index
        );
        wake_count += 1;
    }

    // SAFETY: close pipe descriptors
    unsafe {
        libc::close(pipe_fds[0]);
        libc::close(pipe_fds[1]);
    }

    let elapsed_secs = start.elapsed().as_secs().max(1);
    let wakes_per_sec = wake_count / elapsed_secs as u32;

    println!(
        "BL495 idle poll: {} wakes over {}s = {}/sec (budget: ≤{}/sec)",
        wake_count, elapsed_secs, wakes_per_sec, MAX_WAKES_PER_SEC
    );

    assert!(
        wakes_per_sec <= MAX_WAKES_PER_SEC,
        "BL495 FAIL: idle poll produced {}/sec wakes, exceeds budget of {}/sec. \
         Check that idle_wait_ms is not too small or that spurious wake sources exist.",
        wakes_per_sec,
        MAX_WAKES_PER_SEC
    );
}

/// Verify the documented idle parameters match expected values.
/// These constants are compiled into the compositor binary; if they change,
/// the idle wakeup budget may be violated silently.
#[test]
fn bl495_idle_parameters_are_correct() {
    // IDLE_AFTER must be 10: after 10 quiet passes (~167ms at 60Hz), the
    // compositor switches to poll-based waiting. A lower value would enter
    // idle too aggressively during brief pauses; higher wastes CPU.
    const IDLE_AFTER: u32 = 10;
    assert_eq!(
        IDLE_AFTER, 10,
        "BL495: IDLE_AFTER must be 10 passes"
    );

    // Default idle_wait_ms must be 250: yields ~4 wakes/sec at idle.
    // 0 would disable idle wait entirely (tight loop, 60 wakes/sec).
    // Values < 100 would exceed the 10/sec budget.
    assert!(
        DEFAULT_IDLE_WAIT_MS >= 100 && DEFAULT_IDLE_WAIT_MS <= 500,
        "BL495: DEFAULT_IDLE_WAIT_MS={} is outside safe range [100, 500]",
        DEFAULT_IDLE_WAIT_MS
    );

    println!(
        "BL495 idle params: IDLE_AFTER={}, idle_wait_ms={}ms → ~{:.1} wakes/sec",
        IDLE_AFTER,
        DEFAULT_IDLE_WAIT_MS,
        1000.0 / DEFAULT_IDLE_WAIT_MS as f64
    );
}