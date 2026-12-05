//! The media timing algebra (docs/design/fluid.md section 9.2): eight members and nothing else.
//!
//! begin time, duration, speed, time offset, repeat count, repeat duration, autoreverses, fill mode. A child's time is
//! its parent's local time scaled and offset by the child's own members, which is what makes a paused group (speed 0),
//! a reversed transition (negative speed) and a staggered entrance (begin) the same mechanism.

/// What a timing reports outside its active interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillMode {
    /// nothing before begin and nothing after the end
    #[default]
    None,
    /// hold the end value after the active interval
    Forwards,
    /// hold the start value before begin
    Backwards,
    Both,
}

/// The eight timing members.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    /// when the timing starts, in its parent's time (seconds)
    pub begin: f64,
    /// length of one simple pass (seconds)
    pub duration: f64,
    /// rate of local time against parent time; 0 pauses, negative runs backwards
    pub speed: f64,
    /// where in local time the timing starts (seconds)
    pub time_offset: f64,
    /// number of passes (may be fractional or infinite)
    pub repeat_count: f64,
    /// total active length overriding `repeat_count` when positive (seconds)
    pub repeat_duration: f64,
    /// each pass is followed by its mirror image
    pub autoreverses: bool,
    pub fill_mode: FillMode,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            begin: 0.0,
            duration: 1.0,
            speed: 1.0,
            time_offset: 0.0,
            repeat_count: 1.0,
            repeat_duration: 0.0,
            autoreverses: false,
            fill_mode: FillMode::None,
        }
    }
}

impl Timing {
    pub fn new(duration: f64) -> Self {
        Timing { duration, ..Timing::default() }
    }

    /// This timing's local time at `parent_time`: `(parent_time - begin) * speed + time_offset`.
    pub fn local_time(&self, parent_time: f64) -> f64 {
        (parent_time - self.begin) * self.speed + self.time_offset
    }

    /// Length of one pass including its reverse.
    fn cycle(&self) -> f64 {
        if self.autoreverses {
            2.0 * self.duration
        } else {
            self.duration
        }
    }

    /// Length of the active interval in local time: `repeat_duration` when set, else `repeat_count` passes.
    pub fn active_duration(&self) -> f64 {
        if self.repeat_duration > 0.0 {
            self.repeat_duration
        } else {
            self.cycle() * self.repeat_count
        }
    }

    /// The normalized progress (0 to 1 within one simple pass, mirrored on a reverse pass) at `parent_time`, or None when
    /// the timing is outside its active interval and its fill mode shows nothing there.
    pub fn progress(&self, parent_time: f64) -> Option<f64> {
        let lt = self.local_time(parent_time);
        let active = self.active_duration();
        if self.duration <= 0.0 {
            return None;
        }
        let at = if lt < 0.0 {
            if matches!(self.fill_mode, FillMode::Backwards | FillMode::Both) {
                0.0
            } else {
                return None;
            }
        } else if lt >= active {
            if matches!(self.fill_mode, FillMode::Forwards | FillMode::Both) {
                active
            } else {
                return None;
            }
        } else {
            lt
        };
        Some(self.fold(at, active))
    }

    /// Fold local time `at` (within `[0, active]`) onto a 0..1 progress.
    fn fold(&self, at: f64, active: f64) -> f64 {
        let cycle = self.cycle();
        let mut x = at % cycle;
        // the very end of a whole number of passes is the end of the last pass, not the start of a new one
        if x == 0.0 && at > 0.0 && at >= active {
            x = cycle;
        }
        let frac = x / self.duration;
        if frac > 1.0 {
            2.0 - frac
        } else {
            frac
        }
    }

    /// The child timing's local time for a time in the root: each parent scales and offsets in turn (outermost first).
    pub fn chain_time(parents: &[Timing], root_time: f64) -> f64 {
        parents.iter().fold(root_time, |t, p| p.local_time(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_is_scaled_and_offset_by_its_parent() {
        // parent: speed 2 starting at 0.1 s; child: speed 1
        let parent = Timing { begin: 0.1, speed: 2.0, duration: 10.0, ..Timing::default() };
        let child = Timing { duration: 10.0, ..Timing::default() };
        let child_time = child.local_time(parent.local_time(0.6));
        assert!((child_time - 1.0).abs() < 1e-12, "{child_time}");
        assert!((Timing::chain_time(&[parent, child], 0.6) - 1.0).abs() < 1e-12);
        // a paused parent (speed 0) freezes the child, a negative speed runs it backwards
        let paused = Timing { speed: 0.0, time_offset: 0.5, ..Timing::default() };
        assert_eq!(paused.local_time(3.0), paused.local_time(9.0));
        assert!(Timing { speed: -1.0, ..Timing::default() }.local_time(2.0) < 0.0);
        // time offset starts the timing part-way through
        assert!((Timing { time_offset: 0.25, ..Timing::default() }.progress(0.0).unwrap() - 0.25).abs() < 1e-12);
    }

    #[test]
    fn autoreverse_over_two_repeats_returns_to_the_start_value() {
        let t = Timing { duration: 1.0, repeat_count: 2.0, autoreverses: true, fill_mode: FillMode::Forwards, ..Timing::default() };
        assert_eq!(t.active_duration(), 4.0);
        assert!((t.progress(1.0).unwrap() - 1.0).abs() < 1e-12, "peak after the first forward pass");
        assert!((t.progress(1.5).unwrap() - 0.5).abs() < 1e-12, "halfway back");
        assert!(t.progress(2.0).unwrap().abs() < 1e-12, "back at the start after one there-and-back");
        assert!(t.progress(3.0).unwrap() - 1.0 < 1e-12);
        assert!(t.progress(4.0).unwrap().abs() < 1e-12, "the end of 2 autoreversed repeats is the start value");
        assert!(t.progress(9.0).unwrap().abs() < 1e-12, "and forwards fill holds it");
    }

    #[test]
    fn fill_mode_decides_what_shows_outside_the_active_interval() {
        let base = Timing { begin: 1.0, duration: 2.0, ..Timing::default() };
        let fwd = Timing { fill_mode: FillMode::Forwards, ..base };
        assert_eq!(fwd.progress(10.0), Some(1.0), "forwards holds the end value");
        assert_eq!(fwd.progress(0.0), None);
        let back = Timing { fill_mode: FillMode::Backwards, ..base };
        assert_eq!(back.progress(0.0), Some(0.0));
        assert_eq!(back.progress(10.0), None);
        let both = Timing { fill_mode: FillMode::Both, ..base };
        assert_eq!((both.progress(0.0), both.progress(10.0)), (Some(0.0), Some(1.0)));
        assert_eq!((base.progress(0.0), base.progress(10.0)), (None, None));
        assert_eq!(base.progress(2.0), Some(0.5));
    }

    #[test]
    fn repeat_duration_overrides_the_count_and_fractional_counts_stop_mid_pass() {
        let t = Timing { duration: 1.0, repeat_count: 5.0, repeat_duration: 2.5, fill_mode: FillMode::Forwards, ..Timing::default() };
        assert_eq!(t.active_duration(), 2.5);
        assert!((t.progress(100.0).unwrap() - 0.5).abs() < 1e-12);
        let frac = Timing { repeat_count: 1.5, fill_mode: FillMode::Forwards, ..Timing::default() };
        assert!((frac.progress(7.0).unwrap() - 0.5).abs() < 1e-12);
    }
}
