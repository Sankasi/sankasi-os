//! BL9778: a watchdog for the top bar's presentation. On PC5 (14 Dec 4:50-4:56) the bar's clock stood still for five
//! minutes while the compositor spun on another client's commits, and nothing said so until the owner noticed. The bar
//! commits a new picture (its clock, a status change); the watchdog warns once when such a commit has waited more than
//! five seconds for a presented frame while the screen is on, and says when the bar is presented again. The warning goes
//! to the session log under `compositor::bar_watchdog` ("BAR NOT PRESENTED"), which usercheck reports.
use std::time::{Duration, Instant};

/// How long a committed bar picture may wait for the screen.
pub const LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct BarWatchdog {
    /// The bar commit (buffer_seq) the last presented frame carried.
    presented_seq: u64,
    /// Since when a newer bar commit has been waiting for a presented frame.
    waiting_since: Option<Instant>,
    warned: bool,
}

/// What a frame pass tells the log.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Fine,
    /// A bar commit has waited this long: warn (once per stall).
    Stalled(Duration),
    /// Presented again after a warned stall of this long.
    Recovered(Duration),
}

impl BarWatchdog {
    /// One pass of the main loop: `bar_seq` is the newest bar commit (None: no bar), `presented` whether a frame reached
    /// the screen in this pass (carrying the bar's commits drained before it), `screen_on` whether any output is powered.
    pub fn observe(&mut self, bar_seq: Option<u64>, presented: bool, screen_on: bool, now: Instant) -> Verdict {
        let Some(seq) = bar_seq else {
            *self = Self::default();
            return Verdict::Fine;
        };
        if presented {
            let waited = self.waiting_since.map(|s| now.saturating_duration_since(s));
            let was_warned = self.warned;
            self.presented_seq = seq;
            self.waiting_since = None;
            self.warned = false;
            return match (was_warned, waited) {
                (true, Some(d)) => Verdict::Recovered(d),
                _ => Verdict::Fine,
            };
        }
        if !screen_on || seq <= self.presented_seq {
            // a dark screen presents nothing by design; nothing new waits
            self.waiting_since = None;
            self.warned = false;
            return Verdict::Fine;
        }
        let since = *self.waiting_since.get_or_insert(now);
        let waited = now.saturating_duration_since(since);
        if waited > LIMIT && !self.warned {
            self.warned = true;
            return Verdict::Stalled(waited);
        }
        Verdict::Fine
    }
}

/// The newest commit of the visible top bar(s).
pub fn bar_seq(state: &crate::state::CompositorState) -> Option<u64> {
    state
        .shell_surfaces
        .values()
        .filter(|s| s.kind == crate::state::ShellKind::TopBar && s.visible)
        .map(|s| s.buffer_seq)
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl9778_a_bar_commit_waiting_over_5_s_with_the_screen_on_warns_once_then_recovers() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut w = BarWatchdog::default();
        assert_eq!(w.observe(Some(1), true, true, at(0)), Verdict::Fine, "the bar's first picture is on screen");
        // the clock ticks (commit 2) and no frame is presented: 20 Hz of another client's commits, as on PC5
        for ms in (50..=5000).step_by(50) {
            assert_eq!(w.observe(Some(2), false, true, at(ms)), Verdict::Fine, "{ms} ms is within the limit");
        }
        assert_eq!(w.observe(Some(2), false, true, at(5100)), Verdict::Stalled(Duration::from_millis(5050)));
        for ms in (5150..=60000).step_by(50) {
            assert_eq!(w.observe(Some(2), false, true, at(ms)), Verdict::Fine, "one warning per stall, not one per frame");
        }
        assert_eq!(w.observe(Some(2), true, true, at(60050)), Verdict::Recovered(Duration::from_millis(60000)));
        assert_eq!(w.observe(Some(2), false, true, at(70000)), Verdict::Fine, "nothing new waits");
    }

    #[test]
    fn bl9778_an_idle_bar_or_a_dark_screen_is_not_a_stall() {
        let t0 = Instant::now();
        let mut w = BarWatchdog::default();
        w.observe(Some(7), true, true, t0);
        // nothing committed for a minute: an idle desktop presents nothing and that is right
        assert_eq!(w.observe(Some(7), false, true, t0 + Duration::from_secs(60)), Verdict::Fine);
        // a commit while the panel is off (DPMS) waits for the screen to come back, by design
        for s in 0..30 {
            assert_eq!(w.observe(Some(8), false, false, t0 + Duration::from_secs(61 + s)), Verdict::Fine);
        }
        // no bar at all
        assert_eq!(w.observe(None, false, true, t0 + Duration::from_secs(200)), Verdict::Fine);
    }
}
