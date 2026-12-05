//! One sheaf at a time (desktop-sheaf.md 8.3).
//!
//! Unfurling a second sheaf gathers the first in the same call, so both
//! transitions start at the same instant; the 190 ms gather always ends before
//! the 260 ms unfurl.

use super::state::{Intent, SheafMachine, SheafState};

pub type SheafId = u32;

#[derive(Clone, Debug, Default)]
pub struct SheafDesktop {
    sheaves: Vec<(SheafId, SheafMachine)>,
}

impl SheafDesktop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a gathered sheaf (no-op if already present).
    pub fn add(&mut self, id: SheafId) {
        if !self.sheaves.iter().any(|(i, _)| *i == id) {
            self.sheaves.push((id, SheafMachine::new()));
        }
    }

    /// Drop a sheaf (its tile goes back to a plain folder).
    pub fn remove(&mut self, id: SheafId) {
        self.sheaves.retain(|(i, _)| *i != id);
    }

    pub fn state(&self, id: SheafId) -> Option<SheafState> {
        self.sheaves.iter().find(|(i, _)| *i == id).map(|(_, m)| m.state())
    }

    pub fn machine(&self, id: SheafId) -> Option<&SheafMachine> {
        self.sheaves.iter().find(|(i, _)| *i == id).map(|(_, m)| m)
    }

    /// Toggle one sheaf. If that leaves it heading for unfurled, every other
    /// sheaf heading for unfurled is asked to gather in the same call.
    pub fn toggle(&mut self, id: SheafId) {
        let Some(idx) = self.sheaves.iter().position(|(i, _)| *i == id) else {
            return;
        };
        self.sheaves[idx].1.toggle();
        if self.sheaves[idx].1.effective_target() == Intent::Unfurl {
            for (i, m) in self.sheaves.iter_mut() {
                if *i != id && m.effective_target() == Intent::Unfurl {
                    m.request(Intent::Gather);
                }
            }
        }
    }

    pub fn tick(&mut self, dt_ms: u32) {
        for (_, m) in self.sheaves.iter_mut() {
            m.tick(dt_ms);
        }
    }

    /// Number of sheaves currently in the stable `Unfurled` state.
    pub fn unfurled_at_rest(&self) -> usize {
        self.sheaves.iter().filter(|(_, m)| m.state() == SheafState::Unfurled).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheaf::state::{GATHER_MS, UNFURL_MS};

    const FRAME: u32 = 10;

    #[test]
    fn second_unfurl_gathers_first_in_the_same_frame() {
        let mut d = SheafDesktop::new();
        d.add(1);
        d.add(2);
        d.toggle(1);
        for _ in 0..(UNFURL_MS / FRAME) {
            d.tick(FRAME);
        }
        assert_eq!(d.state(1), Some(SheafState::Unfurled));

        // Frame 0: one call, both transitions begin.
        d.toggle(2);
        assert_eq!(d.state(1), Some(SheafState::Gathering));
        assert_eq!(d.state(2), Some(SheafState::Unfurling));
        assert_eq!(d.machine(1).unwrap().progress(), 0.0);
        assert_eq!(d.machine(2).unwrap().progress(), 0.0);

        let mut t = 0;
        let mut first_gathered_at = None;
        let mut second_unfurled_at = None;
        while t < 400 {
            d.tick(FRAME);
            t += FRAME;
            assert!(d.unfurled_at_rest() <= 1, "two sheaves unfurled at t={t}");
            if first_gathered_at.is_none() && d.state(1) == Some(SheafState::Gathered) {
                first_gathered_at = Some(t);
                // Fully gathered at 190 ms while the second is still unfurling.
                assert_eq!(d.state(2), Some(SheafState::Unfurling));
            }
            if second_unfurled_at.is_none() && d.state(2) == Some(SheafState::Unfurled) {
                second_unfurled_at = Some(t);
            }
        }
        assert_eq!(first_gathered_at, Some(GATHER_MS));
        assert_eq!(second_unfurled_at, Some(UNFURL_MS));
        assert!(first_gathered_at < second_unfurled_at);
        assert_eq!(d.state(1), Some(SheafState::Gathered));
        assert_eq!(d.state(2), Some(SheafState::Unfurled));
    }

    #[test]
    fn rapid_unfurls_never_leave_two_unfurled_at_rest() {
        let mut d = SheafDesktop::new();
        for id in 1..=3 {
            d.add(id);
        }
        d.toggle(1);
        d.tick(100);
        d.toggle(2);
        d.tick(30);
        d.toggle(3);
        for _ in 0..100 {
            d.tick(FRAME);
            assert!(d.unfurled_at_rest() <= 1);
        }
        assert_eq!(d.state(3), Some(SheafState::Unfurled));
        assert_eq!(d.state(1), Some(SheafState::Gathered));
        assert_eq!(d.state(2), Some(SheafState::Gathered));
    }
}
