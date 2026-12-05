//! The transition state machine (MO5): a transition is a pure function of time, so the compositor samples it at the
//! predicted presentation time of every frame, and a new input starts from the pose on screen, never from an old endpoint.
//!
//! A [`Pose`] is a rectangle and an opacity: the only things the compositor animates (transform, opacity, clip). The curve
//! is evaluated in closed form at the frame's time, so a frame that is late never changes where the window ends up and the
//! motion is the same at 60, 120 and 144 Hz.

use crate::{Curve, Mode, Plan};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub alpha: f64,
}

impl Pose {
    pub fn new(x: f64, y: f64, w: f64, h: f64, alpha: f64) -> Pose {
        Pose { x, y, w, h, alpha }
    }

    pub fn lerp(a: Pose, b: Pose, p: f64) -> Pose {
        let l = |u: f64, v: f64| u + (v - u) * p;
        Pose {
            x: l(a.x, b.x),
            y: l(a.y, b.y),
            w: l(a.w, b.w),
            h: l(a.h, b.h),
            alpha: l(a.alpha, b.alpha),
        }
    }

    /// The rect scaled about its centre and moved down by `dy`.
    pub fn scaled(self, k: f64, dy: f64) -> Pose {
        Pose {
            x: self.x + self.w * (1.0 - k) / 2.0,
            y: self.y + self.h * (1.0 - k) / 2.0 + dy,
            w: self.w * k,
            h: self.h * k,
            alpha: self.alpha,
        }
    }

    pub fn with_alpha(self, alpha: f64) -> Pose {
        Pose { alpha, ..self }
    }

    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn near(&self, o: &Pose, eps: f64) -> bool {
        (self.x - o.x).abs() <= eps
            && (self.y - o.y).abs() <= eps
            && (self.w - o.w).abs() <= eps
            && (self.h - o.h).abs() <= eps
            && (self.alpha - o.alpha).abs() <= eps
    }
}

/// One running transition. Times are milliseconds on the compositor's monotonic clock.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub start_ms: f64,
    pub duration_ms: f64,
    pub curve: Curve,
    pub mode: Mode,
    pub from: Pose,
    pub to: Pose,
    /// the stable layout geometry: what a fade (and the Minimal preset) shows instead of travelling
    pub stable: Pose,
    /// a curved path: the sideways bump at mid-travel, as a fraction of the straight distance (minimise, restore)
    pub arc: f64,
}

impl Transition {
    /// Start a transition under a plan. `stable` is the geometry shown while a fade plays.
    pub fn new(start_ms: f64, plan: &Plan, from: Pose, to: Pose, stable: Pose) -> Transition {
        Transition {
            start_ms,
            duration_ms: plan.duration_ms.max(0.0),
            curve: plan.curve,
            mode: plan.mode,
            from,
            to,
            stable,
            arc: 0.0,
        }
    }

    pub fn with_arc(mut self, arc: f64) -> Transition {
        self.arc = arc;
        self
    }

    /// Linear progress 0..1 at `now_ms`.
    pub fn progress(&self, now_ms: f64) -> f64 {
        if self.duration_ms <= 0.0 {
            return 1.0;
        }
        ((now_ms - self.start_ms) / self.duration_ms).clamp(0.0, 1.0)
    }

    pub fn finished(&self, now_ms: f64) -> bool {
        match self.mode {
            Mode::Instant | Mode::Static => true,
            _ => self.progress(now_ms) >= 1.0,
        }
    }

    /// The pose to draw at `now_ms`.
    pub fn sample(&self, now_ms: f64) -> Pose {
        if self.finished(now_ms) {
            return self.end_pose();
        }
        let p = self.curve.eval(self.progress(now_ms));
        match self.mode {
            Mode::Full => {
                let mut pose = Pose::lerp(self.from, self.to, p);
                if self.arc != 0.0 {
                    // a gentle curved path: bump perpendicular to the travel, zero at both ends
                    let (fx, fy) = self.from.centre();
                    let (tx, ty) = self.to.centre();
                    let (dx, dy) = (tx - fx, ty - fy);
                    let bump = (std::f64::consts::PI * p.clamp(0.0, 1.0)).sin() * self.arc;
                    pose.x += -dy * bump;
                    pose.y += dx * bump;
                }
                pose
            }
            // a fade: the layout does not move; only the opacity goes from where it was to where it ends
            Mode::Fade => Pose::lerp(
                self.stable.with_alpha(self.from.alpha),
                self.stable.with_alpha(self.to.alpha),
                p,
            ),
            Mode::Instant | Mode::Static => self.end_pose(),
        }
    }

    /// The pose it ends on (a fade ends on the stable geometry).
    pub fn end_pose(&self) -> Pose {
        match self.mode {
            Mode::Fade => self.stable.with_alpha(self.to.alpha),
            _ => self.to,
        }
    }

    /// Start again from the pose on screen towards a new end. The old endpoint is forgotten.
    pub fn retarget(&self, now_ms: f64, plan: &Plan, to: Pose, stable: Pose) -> Transition {
        Transition::new(now_ms, plan, self.sample(now_ms), to, stable)
    }

    /// Go back where it came from, from the pose on screen, taking as long as it had been going (a reverse at 30 % takes
    /// 30 % of the duration), so the window retraces its path instead of finishing the trip and coming back.
    pub fn reverse(&self, now_ms: f64) -> Transition {
        let done = self.progress(now_ms);
        Transition {
            start_ms: now_ms,
            duration_ms: self.duration_ms * done,
            curve: self.curve,
            mode: self.mode,
            from: self.sample(now_ms),
            to: self.from,
            stable: self.stable,
            arc: self.arc,
        }
    }
}

/// The windows (or any keyed things) in motion.
#[derive(Debug, Default)]
pub struct Animator<K: Hash + Eq + Clone> {
    active: HashMap<K, Transition>,
}

impl<K: Hash + Eq + Clone> Animator<K> {
    pub fn new() -> Self {
        Animator {
            active: HashMap::new(),
        }
    }

    /// Start a transition for `key`. If one is in flight it is interrupted: the new one starts from the pose on screen
    /// (continuity), whatever `from` says. Returns true when something was interrupted.
    pub fn start(
        &mut self,
        key: K,
        now_ms: f64,
        plan: &Plan,
        from: Pose,
        to: Pose,
        stable: Pose,
    ) -> bool {
        let (from, interrupted) = match self.active.get(&key) {
            Some(t) if !t.finished(now_ms) => (t.sample(now_ms), true),
            _ => (from, false),
        };
        self.active
            .insert(key, Transition::new(now_ms, plan, from, to, stable));
        interrupted
    }

    pub fn get(&self, key: &K) -> Option<&Transition> {
        self.active.get(key)
    }

    pub fn sample(&self, key: &K, now_ms: f64) -> Option<Pose> {
        self.active.get(key).map(|t| t.sample(now_ms))
    }

    /// Reverse the key's transition; false if nothing was in flight.
    pub fn reverse(&mut self, key: &K, now_ms: f64) -> bool {
        match self.active.get(key) {
            Some(t) if !t.finished(now_ms) => {
                let r = t.reverse(now_ms);
                self.active.insert(key.clone(), r);
                true
            }
            _ => false,
        }
    }

    /// Cancel: the motion is dropped and the caller draws the stable layout; returns the pose it had reached.
    pub fn cancel(&mut self, key: &K, now_ms: f64) -> Option<Pose> {
        self.active.remove(key).map(|t| t.sample(now_ms))
    }

    /// Once a frame: every pose at `now_ms`, with whether it is the last one. Finished transitions are removed after
    /// they have reported their final pose once.
    pub fn tick(&mut self, now_ms: f64) -> Vec<(K, Pose, bool)> {
        let out: Vec<(K, Pose, bool)> = self
            .active
            .iter()
            .map(|(k, t)| (k.clone(), t.sample(now_ms), t.finished(now_ms)))
            .collect();
        self.active.retain(|_, t| !t.finished(now_ms));
        out
    }

    pub fn is_animating(&self) -> bool {
        !self.active.is_empty()
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }
}

/// A simulated display clock for tests and for the frame-pacing check (MO44): frame `n` is presented at
/// `t0 + n * 1000 / hz` milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct FrameClock {
    pub hz: u32,
    pub t0_ms: f64,
}

impl FrameClock {
    pub fn new(hz: u32, t0_ms: f64) -> FrameClock {
        FrameClock { hz, t0_ms }
    }
    pub fn interval_ms(&self) -> f64 {
        1000.0 / self.hz as f64
    }
    pub fn present_ms(&self, n: u32) -> f64 {
        self.t0_ms + n as f64 * self.interval_ms()
    }
    /// How many frames it takes to show `duration_ms` (the frame that lands on or after the end counts).
    pub fn frames_for(&self, duration_ms: f64) -> u32 {
        (duration_ms / self.interval_ms()).ceil() as u32 + 1
    }
}
