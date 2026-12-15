//! BL3541: the bar notices that the machine slept and refreshes at once. The bar is a Wayland client with no logind connection; what it can
//! see is that `CLOCK_BOOTTIME` (which counts the time asleep) ran ahead of `CLOCK_MONOTONIC` (which does not). The check runs every
//! [`CHECK_MS`], so after a wake the bar repaints (the clock, and the battery and network it reads again straight away) within
//! `CHECK_MS` plus one frame: inside the 140 ms `fast` token (look-and-feel.md section 9).

/// How often the bar looks: a wake is noticed at most this long after it.
pub const CHECK_MS: u64 = 40;
/// A gap between the two clocks that grew by more than this since the last look is a sleep (a busy bar never drifts that far).
pub const SLEEP_THRESHOLD_MS: u64 = 1000;

#[derive(Default)]
pub struct ResumeWatch {
    /// `boottime - monotonic` at the last look
    gap: Option<u64>,
}

impl ResumeWatch {
    /// One look at the two clocks, in milliseconds. Some(time asleep) when the machine slept since the last look.
    pub fn observe(&mut self, monotonic_ms: u64, boottime_ms: u64) -> Option<u64> {
        let gap = boottime_ms.saturating_sub(monotonic_ms);
        let slept = self.gap.map(|g| gap.saturating_sub(g)).filter(|d| *d >= SLEEP_THRESHOLD_MS);
        self.gap = Some(gap);
        slept
    }

    /// A look at the real clocks.
    pub fn observe_now(&mut self) -> Option<u64> {
        self.observe(clock_ms(libc::CLOCK_MONOTONIC), clock_ms(libc::CLOCK_BOOTTIME))
    }
}

fn clock_ms(id: libc::clockid_t) -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(id, &mut ts) };
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

/// Set when the host-status worker should read the network and battery now instead of at its next 2 s turn.
pub static HOST_REFRESH_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static WAKE: (std::sync::Mutex<()>, std::sync::Condvar) = (std::sync::Mutex::new(()), std::sync::Condvar::new());

/// Ask the host-status worker to read now (sets [`HOST_REFRESH_NOW`] and wakes it).
pub fn request_refresh() {
    HOST_REFRESH_NOW.store(true, std::sync::atomic::Ordering::SeqCst);
    let _g = WAKE.0.lock().unwrap_or_else(|e| e.into_inner());
    WAKE.1.notify_all();
}

/// Wait up to `total_ms` for the next turn of a worker, but come back at once when [`request_refresh`] asks (true when it did).
/// BL9778: it sleeps on a condition variable (it woke every 20 ms before: 50 wake-ups a second in an idle bar); a flag set
/// without the wake is still seen within a 250 ms slice.
pub fn wait_or_refresh(total_ms: u64) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(total_ms);
    let mut g = WAKE.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if HOST_REFRESH_NOW.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return true;
        }
        let now = std::time::Instant::now();
        if now >= end {
            return false;
        }
        let slice = (end - now).min(std::time::Duration::from_millis(250));
        g = WAKE.1.wait_timeout(g, slice).unwrap_or_else(|e| e.into_inner()).0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_machine_is_never_reported_asleep() {
        let mut w = ResumeWatch::default();
        for t in 0..50u64 {
            assert_eq!(w.observe(10_000 + t * 40, 10_000 + t * 40 + 500), None, "a constant gap is not a sleep");
        }
    }

    #[test]
    fn the_first_look_only_learns_the_gap() {
        let mut w = ResumeWatch::default();
        assert_eq!(w.observe(5_000, 90_000), None, "a machine that slept before the bar started is not a wake");
    }

    #[test]
    fn a_sleep_is_reported_once_with_its_length_and_the_next_look_is_quiet() {
        let mut w = ResumeWatch::default();
        assert_eq!(w.observe(60_000, 60_500), None);
        // 8 s of sleep: boottime ran 8 s ahead of the monotonic clock
        assert_eq!(w.observe(60_040, 68_540), Some(8_000));
        assert_eq!(w.observe(60_080, 68_580), None, "once");
        // and a second sleep later is reported too: the gap grew from 8 500 to 10 500 ms
        assert_eq!(w.observe(70_000, 80_500), Some(2_000));
    }

    #[test]
    fn a_stall_shorter_than_the_threshold_is_not_a_sleep() {
        let mut w = ResumeWatch::default();
        w.observe(1_000, 1_000);
        assert_eq!(w.observe(1_040, 1_040 + SLEEP_THRESHOLD_MS - 1), None);
    }

    #[test]
    fn the_worker_comes_back_within_one_slice_when_asked_to_read_now() {
        HOST_REFRESH_NOW.store(false, std::sync::atomic::Ordering::SeqCst);
        let t = std::thread::spawn(|| {
            let s = std::time::Instant::now();
            let asked = wait_or_refresh(2_000);
            (asked, s.elapsed())
        });
        std::thread::sleep(std::time::Duration::from_millis(60));
        request_refresh();
        let (asked, took) = t.join().unwrap();
        assert!(asked && took < std::time::Duration::from_millis(200), "woke after {took:?}");
        let s = std::time::Instant::now();
        assert!(!wait_or_refresh(60) && s.elapsed() >= std::time::Duration::from_millis(60), "without a request it waits its turn");
    }

    #[test]
    fn the_real_clocks_are_readable_and_ordered() {
        let m = clock_ms(libc::CLOCK_MONOTONIC);
        let b = clock_ms(libc::CLOCK_BOOTTIME);
        assert!(m > 0 && b >= m, "boottime counts at least what monotonic counts ({b} vs {m})");
    }

    #[test]
    fn the_check_interval_fits_the_fast_token_with_a_frame_to_spare() {
        assert!(CHECK_MS + 16 <= 140);
    }
}
