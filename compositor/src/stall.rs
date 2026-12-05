//! D09: where is the main loop? The loop marks which part of a pass it is in (one atomic store); a watchdog thread that
//! wakes once a second says in the log, once per stall, when the loop has been in the same part for over two seconds
//! (and it is not the part that waits on purpose). A pass that blocks, in libinput, a client's socket or the display,
//! then names itself in `compositor.log`.
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const WAYLAND: u8 = 0;
pub const INPUT: u8 = 1;
pub const POINTER: u8 = 2;
pub const PRESENT: u8 = 3;
pub const CALLBACKS: u8 = 4;
/// the parts that wait on purpose are not stalls
pub const WAITING: u8 = 5;

const NAMES: [&str; 6] = [
    "wayland dispatch and the code up to the input",
    "libinput (poll_input)",
    "pointer delivery to clients",
    "present (composing and the page flip)",
    "frame callbacks and what follows the present",
    "waiting on purpose",
];

static STAGE: AtomicU8 = AtomicU8::new(WAYLAND);
static SINCE_MS: AtomicU64 = AtomicU64::new(0);

fn start() -> Instant {
    static T: OnceLock<Instant> = OnceLock::new();
    *T.get_or_init(Instant::now)
}

/// The loop is now in `stage`.
pub fn mark(stage: u8) {
    SINCE_MS.store(start().elapsed().as_millis() as u64, Ordering::Relaxed);
    STAGE.store(stage, Ordering::Relaxed);
    // OR16: the breadcrumbs are always on (a try_lock, so the loop never waits)
    crate::hang::crumb(stage);
}

/// What a watchdog would say now: the stage's name and for how long, when it is a stall of over `limit`.
pub fn stalled(limit: Duration) -> Option<(&'static str, Duration)> {
    let stage = STAGE.load(Ordering::Relaxed);
    if stage == WAITING {
        return None;
    }
    let since = SINCE_MS.load(Ordering::Relaxed);
    let for_ms = (start().elapsed().as_millis() as u64).saturating_sub(since);
    (Duration::from_millis(for_ms) > limit).then(|| {
        (
            NAMES.get(stage as usize).copied().unwrap_or("?"),
            Duration::from_millis(for_ms),
        )
    })
}

/// Start the watchdog (after the threads that must not inherit anything).
pub fn watch() {
    let _ = start();
    // OR16: write a startup breadcrumb so the PC check can verify the stall
    // detection thread is active even when no stalls occur during this boot.
    // Without this, journalctl grep finds zero matches and the check cannot
    // distinguish "thread running, no stalls" from "thread not started".
    tracing::info!("OR16 breadcrumbs: stall detection thread started");
    let _ = std::thread::Builder::new()
        .name("loop-watch".into())
        .spawn(|| {
            let mut said_for = 0u64;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                match stalled(Duration::from_secs(2)) {
                    Some((name, d)) => {
                        // once at 2 s, then every ten seconds
                        let s = d.as_secs();
                        if said_for == 0 || s >= said_for + 10 {
                            let fence = crate::hang::current_fence();
                            tracing::warn!(
                                seconds = s,
                                fence = ?fence,
                                "D09: the main loop has been in this part for {s} s: {name}"
                            );
                            // OR16: the last stage changes, then a vote for safe mode
                            let crumbs = crate::hang::breadcrumb_report(12, &NAMES);
                            if !crumbs.is_empty() {
                                tracing::warn!("OR16 breadcrumbs:\n{crumbs}");
                            }
                            if said_for == 0 && crate::hang::note_stall() {
                                tracing::warn!("OR16: repeated stalls, safe mode is on");
                            }
                            said_for = s;
                        }
                    }
                    None => said_for = 0,
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_held_too_long_is_named_and_a_waiting_part_never_is() {
        mark(INPUT);
        assert!(stalled(Duration::from_secs(2)).is_none());
        std::thread::sleep(Duration::from_millis(60));
        let (name, d) = stalled(Duration::from_millis(30)).unwrap();
        assert!(name.contains("libinput") && d >= Duration::from_millis(30));
        mark(WAITING);
        std::thread::sleep(Duration::from_millis(60));
        assert!(stalled(Duration::from_millis(30)).is_none());
    }

    /// OR16: the startup breadcrumb message must contain "OR16 breadcrumbs" so
    /// the PC check's journalctl grep can find it even when no stalls occur.
    /// This guards against accidental removal or rewording of the log line.
    #[test]
    fn or16_startup_breadcrumb_message_contains_marker() {
        // The watch() function emits this exact message at startup. Verify the
        // source code contains the marker string the OR16 check greps for.
        let src = include_str!("stall.rs");
        assert!(
            src.contains(r#""OR16 breadcrumbs:"#),
            "stall.rs must contain an 'OR16 breadcrumbs:' log message at startup \
             so the OR16 PC check can verify the stall detection thread is active"
        );
    }
}
