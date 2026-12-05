//! Direct manipulation (docs/design/fluid.md section 13): a dragged object follows the pointer at ratio 1.0 until its
//! limit, then resists with a monotonically decaying ratio (`direct.rubber`); under Reduce motion it clamps at the limit.

use crate::fluid::{self, Kind};

/// Edge resistance over `[min, max]`. Inside the range the object moves exactly with the pointer; past an edge the
/// movement ratio is `e^(-over / decay_px)`, so the displacement is `edge + decay_px * (1 - e^(-over / decay_px))`: it never
/// reaches the pointer and never stops rising (the object still answers, ever less).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rubber {
    pub min: f64,
    pub max: f64,
    /// the decay constant, pixels (recorded in motion.json under `direct.rubber`)
    pub decay_px: f64,
}

impl Rubber {
    pub fn new(min: f64, max: f64, decay_px: f64) -> Self {
        assert!(min <= max && decay_px > 0.0, "rubber needs min <= max and a positive decay");
        Rubber { min, max, decay_px }
    }

    /// With the decay constant of the `direct.rubber` token.
    pub fn from_token(min: f64, max: f64) -> Self {
        let decay = match fluid::token("direct.rubber").map(|t| &t.kind) {
            Some(Kind::Rubber { decay_px }) => *decay_px,
            _ => panic!("motion.json has no direct.rubber token"),
        };
        Rubber::new(min, max, decay)
    }

    /// Where the object is for a pointer at `pointer` (both measured from the drag origin).
    pub fn displacement(&self, pointer: f64) -> f64 {
        if pointer > self.max {
            let over = pointer - self.max;
            self.max + self.decay_px * (1.0 - (-over / self.decay_px).exp())
        } else if pointer < self.min {
            let over = self.min - pointer;
            self.min - self.decay_px * (1.0 - (-over / self.decay_px).exp())
        } else {
            pointer
        }
    }

    /// The movement ratio at `pointer`: 1.0 inside the range, strictly decreasing and below 1 beyond an edge.
    pub fn ratio(&self, pointer: f64) -> f64 {
        let over = if pointer > self.max {
            pointer - self.max
        } else if pointer < self.min {
            self.min - pointer
        } else {
            return 1.0;
        };
        (-over / self.decay_px).exp()
    }

    /// Reduce motion: clamp at the limit.
    pub fn clamped(&self, pointer: f64) -> f64 {
        pointer.clamp(self.min, self.max)
    }

    /// The displacement under the given setting.
    pub fn displacement_for(&self, pointer: f64, reduce_motion: bool) -> f64 {
        if reduce_motion {
            self.clamped(pointer)
        } else {
            self.displacement(pointer)
        }
    }
}

// ---- release and cancel (BL1540, section 13 rules 3 and 5) ---------------------------------------------------------

use crate::spring::{Spring, SpringState};

/// How far back the release velocity looks, seconds: the last samples, not the whole drag.
pub const VELOCITY_WINDOW: f64 = 0.1;

/// Pointer samples `(time s, position)` of one drag.
#[derive(Debug, Clone, Default)]
pub struct PointerTracker {
    samples: Vec<(f64, f64)>,
}

impl PointerTracker {
    pub fn new() -> Self {
        PointerTracker::default()
    }

    pub fn push(&mut self, t: f64, position: f64) {
        self.samples.push((t, position));
    }

    pub fn last_position(&self) -> Option<f64> {
        self.samples.last().map(|s| s.1)
    }

    /// The pointer velocity at time `t` (units per second): the least-squares slope of the samples in the last
    /// [`VELOCITY_WINDOW`]. A pointer that has been still for the whole window has velocity 0.
    pub fn velocity_at(&self, t: f64) -> f64 {
        let recent: Vec<&(f64, f64)> = self.samples.iter().filter(|s| s.0 <= t && s.0 >= t - VELOCITY_WINDOW).collect();
        if recent.len() < 2 {
            return 0.0;
        }
        let n = recent.len() as f64;
        let (mt, mx) = (recent.iter().map(|s| s.0).sum::<f64>() / n, recent.iter().map(|s| s.1).sum::<f64>() / n);
        let num: f64 = recent.iter().map(|s| (s.0 - mt) * (s.1 - mx)).sum();
        let den: f64 = recent.iter().map(|s| (s.0 - mt) * (s.0 - mt)).sum();
        if den <= 0.0 {
            0.0
        } else {
            num / den
        }
    }
}

/// The `direct.track` spring (response 0.15, damping 0.86) from the data.
pub fn track_spring() -> Spring {
    fluid::token("direct.track").and_then(|t| t.spring()).expect("motion.json has the direct.track spring token")
}

/// A spring released from a drag: start state, target and spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Release {
    pub spring: Spring,
    pub start: SpringState,
    pub target: f64,
}

impl Release {
    /// The state `t` seconds after the release.
    pub fn state_at(&self, t: f64) -> SpringState {
        self.spring.state_at(self.start, self.target, t)
    }

    /// The computed time until it is within the settle band of the target.
    pub fn settling_time(&self) -> f64 {
        let band = (self.start.position - self.target).abs().max(1.0) * crate::spring::SETTLE_BAND;
        self.spring.settling_time_from(self.start, self.target, band)
    }
}

/// Release at time `t` at `position`, heading for `target`: the `direct.track` spring starts from the pointer's own
/// velocity (rule 3), so the object leaves the finger at the speed it had on it.
pub fn release(tracker: &PointerTracker, t: f64, position: f64, target: f64) -> Release {
    Release { spring: track_spring(), start: SpringState::new(position, tracker.velocity_at(t)), target }
}

/// An escaped drag (rule 5): back to the origin on the same spring family, from rest at `offset` (the object stopped
/// following the pointer, so nothing carries into the spring).
pub fn cancel(offset: f64, origin: f64) -> Release {
    Release { spring: track_spring(), start: SpringState::at_rest(offset), target: origin }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_follows_one_to_one_then_resists() {
        let r = Rubber::from_token(0.0, 200.0);
        let mut prev_ratio = f64::INFINITY;
        let mut prev_disp = f64::NEG_INFINITY;
        for px in 0..=300 {
            let p = px as f64;
            let d = r.displacement(p);
            if px <= 200 {
                assert_eq!(d, p, "inside the limit the object is under the pointer");
                assert_eq!(r.ratio(p), 1.0);
            } else {
                let ratio = r.ratio(p);
                assert!(ratio < 1.0 && ratio > 0.0, "ratio {ratio} at {px}");
                assert!(ratio < prev_ratio || px == 201 && prev_ratio == 1.0, "ratio must decrease at {px}");
                // the frame-to-frame movement ratio matches the reported ratio (to the step's curvature)
                let step = (d - r.displacement(p - 1.0)) / 1.0;
                assert!(step < 1.0 && step > 0.0 && (step - ratio).abs() < 0.01, "step {step} vs ratio {ratio}");
                assert!(d < p, "displacement stays under the pointer");
            }
            assert!(d <= 300.0 && d >= prev_disp, "displacement {d} at {px}");
            prev_ratio = r.ratio(p);
            prev_disp = d;
        }
        assert!(r.displacement(300.0) <= 300.0);
    }

    #[test]
    fn the_far_side_resists_the_same_way_and_reduce_motion_clamps() {
        let r = Rubber::from_token(0.0, 200.0);
        assert!(r.displacement(-100.0) < 0.0 && r.displacement(-100.0) > -100.0);
        assert!((r.displacement(-100.0) + (r.displacement(300.0) - 200.0)).abs() < 1e-12, "symmetric");
        assert_eq!(r.displacement_for(300.0, true), 200.0);
        assert_eq!(r.displacement_for(-5.0, true), 0.0);
        assert_eq!(r.displacement_for(120.0, true), 120.0);
        assert_eq!(r.displacement_for(300.0, false), r.displacement(300.0));
    }


    #[test]
    fn release_starts_from_the_pointer_velocity() {
        let mut tr = PointerTracker::new();
        // 800 px/s sampled at 125 Hz with a deterministic half-pixel jitter, released at t = 1 s
        for i in 0..=125 {
            let t = i as f64 / 125.0;
            let jitter = if i % 2 == 0 { 0.5 } else { -0.5 };
            tr.push(t, 800.0 * t + jitter);
        }
        let rel = release(&tr, 1.0, 800.0, 1000.0);
        assert!((rel.start.velocity - 800.0).abs() <= 0.02 * 800.0, "initial velocity {}", rel.start.velocity);
        assert_eq!(rel.start.position, 800.0);
        assert_eq!(rel.spring, track_spring());
        // the spring's own velocity at t = 0 is that velocity (nothing lost at the handoff)
        assert!((rel.spring.velocity_at(rel.start, rel.target, 0.0) - rel.start.velocity).abs() < 1e-9);
        // a pointer that stopped before the release hands off zero
        assert_eq!(tr.velocity_at(1.5), 0.0);
        assert_eq!(PointerTracker::new().velocity_at(1.0), 0.0);
    }

    #[test]
    fn escape_cancel_returns_to_the_origin_without_overshoot() {
        let c = cancel(120.0, 0.0);
        let settle = c.settling_time();
        assert!(settle > 0.0 && settle < 1.0, "settle {settle}");
        let mut prev = 120.0;
        for i in 0..=1200 {
            let t = i as f64 * 0.001;
            let p = c.state_at(t).position;
            assert!(p >= 0.0, "overshot the origin at {t}: {p}");
            assert!(p <= prev + 1e-12, "moved away from the origin at {t}");
            prev = p;
        }
        assert!(c.state_at(settle).position.abs() <= 0.005 * 120.0 + 1e-9, "at the settling time: {}", c.state_at(settle).position);
        assert_eq!(c.state_at(settle + 1.0), SpringState::at_rest(0.0));
        // it is on the direct.track family
        assert_eq!(c.spring, track_spring());
    }
}
