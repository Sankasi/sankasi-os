//! Display changes keep physical speed (docs/design/fluid.md, BL1629).
//!
//! A transition driven frame by frame knows how many frames it has played, not how many milliseconds. When the output's
//! refresh rate changes in the middle of it (a mode switch, a window dragged to a faster display), the frame duration
//! changes and a frame counter would speed the motion up or slow it down. [`PacedTransition`] counts frames, but each
//! frame advances its clock by the frame duration in force, and [`PacedTransition::rebase`] re-anchors the clock to the
//! physical time of the switch so the rest of the motion follows the same curve in real time.

use crate::transition::{Pose, Transition};
use std::collections::HashMap;
use std::hash::Hash;

/// A transition stepped one presented frame at a time.
#[derive(Debug, Clone, PartialEq)]
pub struct PacedTransition {
    transition: Transition,
    /// frame duration in force, milliseconds
    frame_ms: f64,
    /// elapsed physical time (since `transition.start_ms`) at the last rebase or creation
    base_elapsed_ms: f64,
    /// frames presented since then
    frames: u32,
}

impl PacedTransition {
    /// Start `transition`, presented at `frame_ms` per frame. Frame 0 is the start.
    pub fn new(transition: Transition, frame_ms: f64) -> PacedTransition {
        PacedTransition { transition, frame_ms: frame_ms.max(0.001), base_elapsed_ms: 0.0, frames: 0 }
    }

    pub fn frame_ms(&self) -> f64 {
        self.frame_ms
    }

    /// Physical time the next presented frame stands for, milliseconds since the transition began.
    pub fn elapsed_ms(&self) -> f64 {
        self.base_elapsed_ms + self.frames as f64 * self.frame_ms
    }

    /// Present the next frame: the clock advances by one frame duration. Returns the pose and whether it is the last.
    pub fn step(&mut self) -> (Pose, bool) {
        self.frames += 1;
        let at = self.transition.start_ms + self.elapsed_ms();
        (self.transition.sample(at), self.transition.finished(at))
    }

    /// The pose at the current clock without advancing.
    pub fn pose(&self) -> Pose {
        self.transition.sample(self.transition.start_ms + self.elapsed_ms())
    }

    pub fn finished(&self) -> bool {
        self.transition.finished(self.transition.start_ms + self.elapsed_ms())
    }

    /// The display's refresh changed at `switch_ms` (the compositor's monotonic milliseconds): from now on a frame is
    /// `new_frame_ms` long, and the clock is the physical time of the switch, so no progress is gained or lost.
    pub fn rebase(&mut self, switch_ms: f64, new_frame_ms: f64) {
        let elapsed = (switch_ms - self.transition.start_ms).clamp(0.0, self.transition.duration_ms.max(0.0));
        self.base_elapsed_ms = elapsed;
        self.frames = 0;
        self.frame_ms = new_frame_ms.max(0.001);
    }

    /// When the last frame will be presented (physical, compositor milliseconds): the first frame on or after the end.
    pub fn end_ms(&self) -> f64 {
        let remaining = (self.transition.duration_ms - self.elapsed_ms()).max(0.0);
        let more = (remaining / self.frame_ms - 1e-9).ceil().max(0.0);
        self.transition.start_ms + self.elapsed_ms() + more * self.frame_ms
    }
}

/// Every running paced transition, rebased together when the display changes.
#[derive(Debug, Default)]
pub struct PacedSet<K: Hash + Eq + Clone> {
    active: HashMap<K, PacedTransition>,
}

impl<K: Hash + Eq + Clone> PacedSet<K> {
    pub fn new() -> Self {
        PacedSet { active: HashMap::new() }
    }

    pub fn start(&mut self, key: K, transition: Transition, frame_ms: f64) {
        self.active.insert(key, PacedTransition::new(transition, frame_ms));
    }

    pub fn get(&self, key: &K) -> Option<&PacedTransition> {
        self.active.get(key)
    }

    /// One presented frame for every transition; finished ones are dropped after reporting their last pose.
    pub fn step_all(&mut self) -> Vec<(K, Pose, bool)> {
        let out: Vec<_> = self.active.iter_mut().map(|(k, t)| {
            let (pose, last) = t.step();
            (k.clone(), pose, last)
        }).collect();
        self.active.retain(|_, t| !t.finished());
        out
    }

    /// The refresh changed: re-anchor every running transition. Returns how many were rebased.
    pub fn rebase_all(&mut self, switch_ms: f64, new_frame_ms: f64) -> usize {
        for t in self.active.values_mut() {
            t.rebase(switch_ms, new_frame_ms);
        }
        self.active.len()
    }

    /// Like [`PacedSet::rebase_all`] for the transitions whose key `matches` (those on the display that changed).
    pub fn rebase_matching(&mut self, switch_ms: f64, new_frame_ms: f64, matches: impl Fn(&K) -> bool) -> usize {
        let mut n = 0;
        for (k, t) in self.active.iter_mut() {
            if matches(k) {
                t.rebase(switch_ms, new_frame_ms);
                n += 1;
            }
        }
        n
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{registry, Mode, Plan};

    fn slide() -> Transition {
        let plan = Plan { event: "window.open".into(), mode: Mode::Full, duration_ms: 360.0, curve: registry().curve("standard") };
        let at = Pose::new(0.0, 0.0, 100.0, 100.0, 1.0);
        let to = Pose::new(1000.0, 0.0, 100.0, 100.0, 1.0);
        Transition::new(0.0, &plan, at, to, to)
    }

    /// Run the slide on a 60 Hz output switched to 144 Hz at 120 ms; returns (presented_ms, x) per frame and the end.
    fn run(rebase: bool) -> Vec<(f64, f64)> {
        let mut p = PacedTransition::new(slide(), 1000.0 / 60.0);
        let mut presented = Vec::new();
        let mut now = 0.0;
        let mut switched = false;
        loop {
            let next_old = now + p.frame_ms();
            if !switched && next_old > 120.0 {
                // the mode switch lands between two frames
                if rebase {
                    p.rebase(120.0, 1000.0 / 144.0);
                } else {
                    p.frame_ms = 1000.0 / 144.0;
                }
                now = 120.0;
                switched = true;
                continue;
            }
            now = next_old;
            let (pose, last) = p.step();
            presented.push((now, pose.x));
            if last || presented.len() > 200 {
                break;
            }
        }
        presented
    }

    #[test]
    fn bl1629_slide_keeps_the_sixty_hz_curve_across_a_switch_to_144_hz() {
        let reference = slide();
        let frames = run(true);
        assert!(frames.iter().any(|(t, _)| *t > 120.0 && *t < 360.0), "frames after the switch were presented");
        for (t, x) in &frames {
            let want = reference.sample(*t).x;
            assert!((x - want).abs() <= 0.5, "at {t:.2} ms the slide is {x:.2} px but the 60 Hz curve says {want:.2} px");
        }
        let end = frames.last().unwrap().0;
        assert!(end >= 360.0 - 1e-6 && end - 360.0 < 1000.0 / 144.0 + 1e-6, "ends at {end} ms, within one frame of 360 ms");
        assert_eq!(frames.last().unwrap().1, 1000.0, "ends on the target");
    }

    #[test]
    fn bl1629_without_a_rebase_the_frame_clock_breaks_the_curve() {
        // the negative control: leaving the clock at the old frame count while the frame length changes drifts
        let reference = slide();
        let frames = run(false);
        let worst = frames.iter().map(|(t, x)| (x - reference.sample(*t).x).abs()).fold(0.0, f64::max);
        assert!(worst > 0.5, "an un-rebased switch must be visible to the test (worst {worst} px)");
    }

    #[test]
    fn bl1629_end_time_is_the_first_frame_on_or_after_the_end() {
        let mut p = PacedTransition::new(slide(), 1000.0 / 60.0);
        p.rebase(120.0, 1000.0 / 144.0);
        let end = p.end_ms();
        assert!(end >= 360.0 && end - 360.0 < 1000.0 / 144.0 + 1e-9);
    }

    #[test]
    fn bl1629_a_set_rebases_every_running_transition() {
        let mut set: PacedSet<&str> = PacedSet::new();
        set.start("a", slide(), 1000.0 / 60.0);
        set.start("b", slide(), 1000.0 / 60.0);
        assert_eq!(set.rebase_all(50.0, 1000.0 / 144.0), 2);
        assert!((set.get(&"a").unwrap().frame_ms() - 1000.0 / 144.0).abs() < 1e-9);
        assert!((set.get(&"b").unwrap().elapsed_ms() - 50.0).abs() < 1e-9);
    }
}
