//! BL9865: how much processor time the index may use. A burst at the launch (a home that has not changed is checked within it), then a
//! small share of one core, however much there is to index: Files in the background is an idle app, not a busy one.
use std::time::{Duration, Instant};

/// Processor time this thread has used.
pub fn thread_cpu() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: t is a valid timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// Processor time of the child processes that ended (the extractors).
pub fn children_cpu() -> Duration {
    // SAFETY: r is a valid rusage.
    let r = unsafe {
        let mut r: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_CHILDREN, &mut r);
        r
    };
    let d = |t: libc::timeval| Duration::new(t.tv_sec as u64, t.tv_usec as u32 * 1000);
    d(r.ru_utime) + d(r.ru_stime)
}

/// The budget of the thread that made it: what it uses is taken off, `share` of the time that passes is added, up to `cap`.
pub struct CpuBudget {
    credit: f64,
    share: f64,
    cap: f64,
    at: Instant,
    used: Duration,
}

impl CpuBudget {
    pub fn new(launch: Duration, share: f64, cap: Duration) -> Self {
        CpuBudget { credit: launch.as_secs_f64(), share, cap: cap.as_secs_f64(), at: Instant::now(), used: thread_cpu() }
    }

    /// Whether more work may start now. One piece of work can overdraw it; it is then paid back by waiting.
    pub fn left(&mut self) -> bool {
        let (now, used) = (Instant::now(), thread_cpu());
        self.settle(now - self.at, used.saturating_sub(self.used));
        (self.at, self.used) = (now, used);
        self.credit > 0.0
    }

    /// Work done for this thread elsewhere (a child process).
    pub fn charge(&mut self, spent: Duration) {
        self.credit -= spent.as_secs_f64();
    }

    fn settle(&mut self, passed: Duration, spent: Duration) {
        if self.credit < self.cap {
            self.credit = (self.credit + passed.as_secs_f64() * self.share).min(self.cap);
        }
        self.credit -= spent.as_secs_f64();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9865_after_the_launch_only_the_share_is_spent() {
        let mut b = CpuBudget::new(Duration::from_secs(1), 0.01, Duration::from_millis(50));
        let ms = Duration::from_millis;
        b.settle(ms(1000), ms(1000));
        assert!(b.credit <= 0.0, "the launch burst is spent once");
        // an endless backlog in pieces of 5 ms, looked at every 100 ms for 100 s
        let mut spent = 0;
        for _ in 0..1000 {
            b.settle(ms(100), ms(0));
            while b.credit > 0.0 {
                b.settle(ms(5), ms(5));
                spent += 5;
            }
        }
        assert!((900..=1100).contains(&spent), "{spent} ms in 100 s");
        // an idle hour does not save up for a long burst
        b.settle(Duration::from_secs(3600), ms(0));
        assert!(b.credit <= 0.05);
    }
}
