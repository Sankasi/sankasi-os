//! The unfurl cost budget (desktop-sheaf.md section 11): main-thread cost of an unfurl after the layout pass under 3ms,
//! interpolation on the compositor (no per-frame client work), the spatial index rebuilt once per transition, and the
//! desktop relaid out exactly twice per transition: at its start and at its end, never per frame.
//!
//! [`SheafDriver`] is the thin loop the desktop client runs. It owns the hit model, counts what the budget limits, and
//! tells the client when it must commit a new picture ([`Frame::client_commit`]): only at the start and the end of a
//! transition, because in between the compositor interpolates the cards it was given.

use super::hit::{CardFrame, SheafHit};
use super::state::Intent;
#[cfg(test)]
use super::arc::Rect;

/// Section 11: the main-thread budget for one unfurl after layout, nanoseconds.
pub const UNFURL_BUDGET_NS: u64 = 3_000_000;

/// What the budget limits, counted since the driver was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Desktop relayouts: one at each transition start and one at each end.
    pub relayouts: u32,
    /// Client surface commits asked for (start and end only).
    pub client_commits: u32,
    /// Animation frames driven.
    pub frames: u32,
}

/// One driven frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Where each card is drawn this frame (None: not on screen). The compositor interpolates from these.
    pub cards: Vec<Option<CardFrame>>,
    /// The client must commit a new picture: true on the frames that start or end a transition, false in between.
    pub client_commit: bool,
}

pub struct SheafDriver {
    hit: SheafHit,
    counters: Counters,
}

impl SheafDriver {
    pub fn new(hit: SheafHit) -> Self {
        SheafDriver { hit, counters: Counters::default() }
    }

    pub fn hit(&self) -> &SheafHit {
        &self.hit
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// How many times the spatial index has been rebuilt (once per started transition).
    pub fn index_rebuilds(&self) -> u32 {
        self.hit.grid_rebuilds()
    }

    /// Ask for a transition; if it starts now, that is the start relayout. Returns the frame to commit.
    pub fn request(&mut self, want: Intent) -> Option<Frame> {
        let was = self.hit.machine().is_transitioning();
        self.hit.request(want);
        if !was && self.hit.machine().is_transitioning() {
            self.counters.relayouts += 1;
            self.counters.client_commits += 1;
            return Some(self.frame(true));
        }
        None
    }

    /// One animation frame of `dt_ms`. A frame that ends a transition is the end relayout and a client commit.
    pub fn tick(&mut self, dt_ms: u32) -> Frame {
        let was = self.hit.machine().is_transitioning();
        self.hit.tick(dt_ms);
        self.counters.frames += 1;
        let ended = was && !self.hit.machine().is_transitioning();
        if ended {
            self.counters.relayouts += 1;
            self.counters.client_commits += 1;
        }
        self.frame(ended)
    }

    fn frame(&self, client_commit: bool) -> Frame {
        Frame { cards: (0..self.hit.n_cards()).map(|i| self.hit.card_frame(i)).collect(), client_commit }
    }
}

/// CPU time of the calling thread, nanoseconds.
pub fn thread_cpu_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes into the local timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheaf::state::SheafState;

    fn desktop() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }

    fn driver(n: usize) -> SheafDriver {
        SheafDriver::new(SheafHit::new(Rect::new(900.0, 600.0, 88.0, 88.0), desktop(), 96.0, n))
    }

    #[test]
    fn bl1654_unfurl_of_12_items_stays_inside_the_budget_and_the_counters() {
        let mut d = driver(12);
        // The main-thread work of an unfurl after the layout pass: start the transition (which rebuilds the spatial index
        // once) and produce the first frame. The compositor interpolates the rest; its per-frame sampling is bounded below.
        let before = thread_cpu_ns();
        let first = d.request(Intent::Unfurl).expect("the transition starts at once");
        let cost = thread_cpu_ns() - before;
        assert!(cost < UNFURL_BUDGET_NS, "main-thread CPU time {cost} ns to start the unfurl, budget {UNFURL_BUDGET_NS} ns");
        assert!(first.client_commit);
        let mut mid_commits = 0;
        let mut frames = 0;
        let mut worst = 0u64;
        // 60 Hz frames until the transition ends
        loop {
            let t = thread_cpu_ns();
            let f = d.tick(16);
            worst = worst.max(thread_cpu_ns() - t);
            frames += 1;
            if d.hit().state() == SheafState::Unfurled {
                assert!(f.client_commit, "the last frame is the end relayout");
                break;
            }
            if f.client_commit {
                mid_commits += 1;
            }
            assert!(frames < 100);
        }
        let c = d.counters();
        assert!(worst < UNFURL_BUDGET_NS, "the slowest animation frame took {worst} ns, over the {UNFURL_BUDGET_NS} ns budget");
        assert_eq!(d.index_rebuilds(), 1, "the spatial index is rebuilt once per transition");
        assert_eq!(c.relayouts, 2, "relayout at start and at end only");
        assert_eq!(mid_commits, 0, "no client commit during the animation frames");
        assert_eq!(c.client_commits, 2, "only the start and the end commit");
        assert!(c.frames >= 16, "the animation really ran: {} frames", c.frames);
    }

    #[test]
    fn bl1654_a_gather_after_it_costs_another_two_relayouts_and_one_rebuild() {
        let mut d = driver(12);
        d.request(Intent::Unfurl);
        for _ in 0..40 {
            d.tick(16);
        }
        assert_eq!(d.hit().state(), SheafState::Unfurled);
        d.request(Intent::Gather);
        for _ in 0..40 {
            d.tick(16);
        }
        assert_eq!(d.hit().state(), SheafState::Gathered);
        assert_eq!(d.counters().relayouts, 4);
        assert_eq!(d.index_rebuilds(), 2);
    }

    #[test]
    fn bl1654_thread_cpu_time_advances_with_work_and_not_with_sleep() {
        let a = thread_cpu_ns();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let slept = thread_cpu_ns() - a;
        assert!(slept < 5_000_000, "sleeping is not CPU time ({slept} ns)");
        let b = thread_cpu_ns();
        let mut x = 0u64;
        for i in 0..3_000_000u64 {
            x = x.wrapping_add(i * i);
        }
        std::hint::black_box(x);
        assert!(thread_cpu_ns() - b > 100_000, "busy work is");
    }
}
