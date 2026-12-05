//! BL1642: spring-loading (docs/design/fluid.md section 13 rule 4). During a drag, hovering a container target opens it after
//! a dwell; the dwell is a token (`spring_loading` in crates/motion/data/motion.json), shorter and motion-free under Reduce
//! motion. The timer restarts when the pointer leaves and returns, fires once per hover, and never touches the drag itself.

use std::time::{Duration, Instant};

/// A container target a drag can hover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// a workspace thumbnail in the overview
    Workspace(usize),
    /// a folder tile (Files, the desktop, the launcher), by the id its surface gave it
    Folder(u64),
}

/// The dwell timer of the drag in progress.
#[derive(Debug, Default, Clone, Copy)]
pub struct SpringLoad {
    hovering: Option<(Target, Instant)>,
    fired: bool,
}

/// The dwell for the current motion setting, from the token file.
pub fn dwell(reduced_motion: bool) -> Duration {
    Duration::from_secs_f64(sankasi_motion::spring_loading_dwell_ms(reduced_motion) / 1000.0)
}

impl SpringLoad {
    /// The drag is over a container `target` (or over none) at `now`. Returns the target when its dwell has just run out;
    /// each hover fires once, and leaving a target (or moving to another) restarts the timer.
    pub fn update(&mut self, target: Option<Target>, now: Instant, dwell: Duration) -> Option<Target> {
        let Some(t) = target else {
            self.hovering = None;
            self.fired = false;
            return None;
        };
        match self.hovering {
            Some((cur, _)) if cur == t => {}
            _ => {
                self.hovering = Some((t, now));
                self.fired = false;
            }
        }
        let since = self.hovering.map(|h| h.1)?;
        if !self.fired && now.saturating_duration_since(since) >= dwell {
            self.fired = true;
            return Some(t);
        }
        None
    }

    /// A target is being hovered and has not fired yet (the frame loop keeps ticking to finish the dwell).
    pub fn pending(&self) -> bool {
        self.hovering.is_some() && !self.fired
    }

    /// The drag ended.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_at_the_dwell_and_restarts_after_leaving() {
        let t0 = Instant::now();
        let d = Duration::from_millis(500);
        let mut s = SpringLoad::default();
        let t = Some(Target::Workspace(1));
        assert_eq!(s.update(t, t0, d), None);
        assert_eq!(s.update(t, t0 + Duration::from_millis(499), d), None);
        assert_eq!(s.update(t, t0 + Duration::from_millis(500), d), Some(Target::Workspace(1)));
        assert_eq!(s.update(t, t0 + Duration::from_millis(900), d), None, "once per hover");
        // leaving at half dwell and coming back starts the timer again
        let mut s = SpringLoad::default();
        assert_eq!(s.update(t, t0, d), None);
        assert_eq!(s.update(None, t0 + Duration::from_millis(250), d), None);
        assert_eq!(s.update(t, t0 + Duration::from_millis(300), d), None);
        assert_eq!(s.update(t, t0 + Duration::from_millis(799), d), None);
        assert_eq!(s.update(t, t0 + Duration::from_millis(800), d), Some(Target::Workspace(1)));
    }

    #[test]
    fn the_dwell_comes_from_the_token_file_and_is_shorter_under_reduce_motion() {
        assert_eq!(dwell(false), Duration::from_millis(500));
        assert_eq!(dwell(true), Duration::from_millis(200));
    }

    /// BL2127: spring-loading for folder targets uses the same dwell token
    /// as workspace thumbnails. A drag hovering a folder row opens it at
    /// exactly the dwell time on the injected clock; leaving at 80 % of
    /// the dwell cancels and the target highlight clears.
    #[test]
    fn bl2127_folder_target_opens_at_dwell_and_cancels_when_leaving_early() {
        let t0 = Instant::now();
        let d = dwell(false); // 500 ms from motion.json
        let folder_id = 42u64;
        let target = Some(Target::Folder(folder_id));

        // --- Hovering the full dwell: folder opens at exactly 500 ms ---
        let mut s = SpringLoad::default();
        assert_eq!(s.update(target, t0, d), None, "not yet at t=0");
        assert_eq!(s.update(target, t0 + Duration::from_millis(499), d), None, "not yet at 499 ms");
        assert_eq!(
            s.update(target, t0 + Duration::from_millis(500), d),
            Some(Target::Folder(folder_id)),
            "BL2127: folder opens at exactly the dwell token (500 ms)"
        );
        // Fires only once per hover.
        assert_eq!(s.update(target, t0 + Duration::from_millis(900), d), None, "fires once per hover");

        // --- Leaving at 80 % of dwell (400 ms): nothing opens, timer resets ---
        let mut s2 = SpringLoad::default();
        assert_eq!(s2.update(target, t0, d), None);
        assert_eq!(s2.update(target, t0 + Duration::from_millis(400), d), None, "80 % dwell: not yet");
        // Pointer leaves the folder row before the dwell completes.
        assert_eq!(s2.update(None, t0 + Duration::from_millis(401), d), None, "leaving cancels");
        assert!(!s2.pending(), "BL2127: target highlight clears after leaving before dwell");
        // Returning restarts the timer from scratch (new start = t0+500ms).
        assert_eq!(s2.update(target, t0 + Duration::from_millis(500), d), None, "timer restarted");
        assert_eq!(s2.update(target, t0 + Duration::from_millis(999), d), None, "not yet at 499ms after restart");
        assert_eq!(
            s2.update(target, t0 + Duration::from_millis(1000), d),
            Some(Target::Folder(folder_id)),
            "BL2127: re-hovering after cancel fires at the new dwell boundary (500ms after restart)"
        );
    }
}
