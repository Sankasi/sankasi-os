//! Sheaf state machine and the depth-one intent queue (desktop-sheaf.md 8.1-8.2).
//!
//! Pure model: time is advanced by [`SheafMachine::tick`] in whole milliseconds.

/// Unfurl transition duration (section 5.1 / 15.2).
pub const UNFURL_MS: u32 = 260;
/// Gather transition duration (section 5.1 / 15.2).
pub const GATHER_MS: u32 = 190;

/// The four states of section 8.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheafState {
    /// The tablet, no cards.
    Gathered,
    /// A transition to unfurled is running.
    Unfurling,
    /// The arc, stable.
    Unfurled,
    /// A transition to gathered is running.
    Gathering,
}

/// What the user wants the sheaf to end up as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Unfurl,
    Gather,
}

impl Intent {
    pub fn opposite(self) -> Intent {
        match self {
            Intent::Unfurl => Intent::Gather,
            Intent::Gather => Intent::Unfurl,
        }
    }
}

/// What happened to a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestOutcome {
    /// The transition started now.
    Started,
    /// A transition is running; the intent was queued (replacing any earlier one).
    Queued,
    /// Already at (or heading to) the wanted state with nothing queued.
    Noop,
}

/// Result of advancing time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// States reached at completion of a transition during this tick, in order.
    pub completed: [Option<SheafState>; 2],
    /// True when a queued intent started a new transition during this tick.
    pub started_queued: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheafMachine {
    state: SheafState,
    queued: Option<Intent>,
    elapsed_ms: u32,
    /// Cards on the arc: each transition runs for its base duration plus the stagger of the last card (section 5.1).
    cards: usize,
    /// Reduce motion: every transition is the 140 ms cross-fade, no stagger (section 5.5).
    reduced: bool,
}

impl Default for SheafMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl SheafMachine {
    pub fn new() -> Self {
        Self { state: SheafState::Gathered, queued: None, elapsed_ms: 0, cards: 0, reduced: false }
    }

    /// Set how many cards the arc has, so the running transition lasts base + the capped stagger of the last card
    /// (unfurl 260 ms + min(7 ms x (n - 1), 70 ms), gather 190 ms + min(5 ms x (n - 1), 50 ms)).
    pub fn set_cards(&mut self, n: usize) {
        self.cards = n;
    }

    /// Reduce motion: transitions become a 140 ms cross-fade with no stagger.
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.reduced = on;
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced
    }

    pub fn cards(&self) -> usize {
        self.cards
    }

    /// Full length of a transition for this many cards, ms.
    pub fn transition_ms(&self, dir: Intent) -> u32 {
        if self.reduced {
            return sankasi_motion::sheaf::reduced_total_ms().round() as u32;
        }
        let d = match dir {
            Intent::Unfurl => sankasi_motion::sheaf::Direction::Unfurl,
            Intent::Gather => sankasi_motion::sheaf::Direction::Gather,
        };
        sankasi_motion::sheaf::total_ms(d, self.cards).round() as u32
    }

    pub fn state(&self) -> SheafState {
        self.state
    }

    pub fn queued(&self) -> Option<Intent> {
        self.queued
    }

    pub fn is_transitioning(&self) -> bool {
        matches!(self.state, SheafState::Unfurling | SheafState::Gathering)
    }

    /// The state this machine is at, or is heading to, ignoring the queue.
    pub fn target(&self) -> Intent {
        match self.state {
            SheafState::Gathered | SheafState::Gathering => Intent::Gather,
            SheafState::Unfurled | SheafState::Unfurling => Intent::Unfurl,
        }
    }

    /// What the machine will rest at once everything queued has run.
    pub fn effective_target(&self) -> Intent {
        self.queued.unwrap_or_else(|| self.target())
    }

    /// Milliseconds into the running transition (0 when stable).
    pub fn elapsed_ms(&self) -> u32 {
        self.elapsed_ms
    }

    /// Progress of the running transition, 0.0..=1.0 (0 when stable).
    pub fn progress(&self) -> f32 {
        match self.duration() {
            Some(d) => (self.elapsed_ms as f32 / d as f32).min(1.0),
            None => 0.0,
        }
    }

    fn duration(&self) -> Option<u32> {
        match self.state {
            SheafState::Unfurling => Some(self.transition_ms(Intent::Unfurl)),
            SheafState::Gathering => Some(self.transition_ms(Intent::Gather)),
            _ => None,
        }
    }

    /// A toggle: flips whatever the machine is currently headed for (queue included).
    pub fn toggle(&mut self) -> RequestOutcome {
        let want = self.effective_target().opposite();
        self.request(want)
    }

    /// Ask for an explicit end state.
    pub fn request(&mut self, want: Intent) -> RequestOutcome {
        if self.is_transitioning() {
            // Depth-one queue: the newest intent replaces the queued one.
            self.queued = Some(want);
            return RequestOutcome::Queued;
        }
        if want == self.target() {
            return RequestOutcome::Noop;
        }
        self.begin(want);
        RequestOutcome::Started
    }

    fn begin(&mut self, want: Intent) {
        self.state = match want {
            Intent::Unfurl => SheafState::Unfurling,
            Intent::Gather => SheafState::Gathering,
        };
        self.elapsed_ms = 0;
    }

    /// Advance time. Leftover time after a completion carries into a queued transition.
    pub fn tick(&mut self, mut dt_ms: u32) -> Tick {
        let mut out = Tick::default();
        let mut n = 0;
        while let Some(dur) = self.duration() {
            let left = dur - self.elapsed_ms;
            if dt_ms < left {
                self.elapsed_ms += dt_ms;
                break;
            }
            dt_ms -= left;
            self.state = match self.state {
                SheafState::Unfurling => SheafState::Unfurled,
                _ => SheafState::Gathered,
            };
            self.elapsed_ms = 0;
            if n < 2 {
                out.completed[n] = Some(self.state);
                n += 1;
            }
            if let Some(q) = self.queued.take() {
                if q != self.target() {
                    self.begin(q);
                    out.started_queued = true;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_toggle_never_drops() {
        let mut m = SheafMachine::new();
        assert_eq!(m.toggle(), RequestOutcome::Started);
        assert_eq!(m.state(), SheafState::Unfurling);
        m.tick(UNFURL_MS);
        assert_eq!(m.state(), SheafState::Unfurled);
        assert_eq!(m.toggle(), RequestOutcome::Started);
        assert_eq!(m.state(), SheafState::Gathering);
        m.tick(GATHER_MS);
        assert_eq!(m.state(), SheafState::Gathered);
    }

    #[test]
    fn toggle_at_unfurling_queues_gather_and_runs_at_completion() {
        let mut m = SheafMachine::new();
        m.toggle();
        assert_eq!(m.toggle(), RequestOutcome::Queued);
        assert_eq!(m.queued(), Some(Intent::Gather));
        assert_eq!(m.state(), SheafState::Unfurling);
        let t = m.tick(UNFURL_MS - 1);
        assert_eq!(t.completed, [None, None]);
        assert_eq!(m.state(), SheafState::Unfurling);
        let t = m.tick(1);
        assert_eq!(t.completed[0], Some(SheafState::Unfurled));
        assert!(t.started_queued);
        assert_eq!(m.state(), SheafState::Gathering);
        assert_eq!(m.queued(), None);
        m.tick(GATHER_MS);
        assert_eq!(m.state(), SheafState::Gathered);
    }

    #[test]
    fn two_toggles_in_one_transition_leave_only_the_last() {
        let mut m = SheafMachine::new();
        m.toggle(); // Unfurling
        m.toggle(); // queue Gather
        m.toggle(); // replaces with Unfurl
        assert_eq!(m.queued(), Some(Intent::Unfurl));
        let t = m.tick(UNFURL_MS);
        assert!(!t.started_queued);
        assert_eq!(m.state(), SheafState::Unfurled);
        assert_eq!(m.queued(), None);
    }

    #[test]
    fn explicit_requests_replace_queue_newest_wins() {
        let mut m = SheafMachine::new();
        m.toggle(); // Unfurling
        m.request(Intent::Gather);
        m.request(Intent::Unfurl);
        assert_eq!(m.queued(), Some(Intent::Unfurl));
        m.request(Intent::Gather);
        assert_eq!(m.queued(), Some(Intent::Gather));
        m.tick(UNFURL_MS);
        assert_eq!(m.state(), SheafState::Gathering);
    }

    #[test]
    fn toggle_at_gathering_queues_unfurl() {
        let mut m = SheafMachine::new();
        m.toggle();
        m.tick(UNFURL_MS);
        m.toggle(); // Gathering
        assert_eq!(m.toggle(), RequestOutcome::Queued);
        assert_eq!(m.queued(), Some(Intent::Unfurl));
        m.tick(GATHER_MS);
        assert_eq!(m.state(), SheafState::Unfurling);
    }

    #[test]
    fn leftover_time_carries_into_queued_transition() {
        let mut m = SheafMachine::new();
        m.toggle();
        m.toggle();
        m.tick(UNFURL_MS + 50);
        assert_eq!(m.state(), SheafState::Gathering);
        assert!((m.progress() - 50.0 / GATHER_MS as f32).abs() < 1e-6);
    }

    #[test]
    fn redundant_request_at_rest_is_noop() {
        let mut m = SheafMachine::new();
        assert_eq!(m.request(Intent::Gather), RequestOutcome::Noop);
        assert_eq!(m.state(), SheafState::Gathered);
    }
}
