//! BL3274: the three-finger horizontal workspace swipe with direct tracking. While the fingers move, the incoming workspace follows them one to
//! one (the touchpad's units are about logical pixels, as for every swipe here), lying over the picture of the one being left (the renderer's
//! `workspace_slide`). On lift, more than 30 % of the output's width commits the switch and less snaps back; either way the rest of the way
//! takes the fast token (140 ms, look-and-feel section 9, the standard ease). Reduce Motion: no animation, the switch (or the snap back) is
//! done at the lift. The motion is the `direct.track` class of fluid.md Appendix B while the fingers are down, then a timed settle.
//! Libinput's own gesture events feed it (`InputSeat::swipe_event`); the synthetic ones the tests send are the same events. Needs real
//! hardware: the feel of the 1:1 ratio on a real touchpad (units per millimetre) and the frame pacing of the slide on a real display.
use crate::state::CompositorState;
use std::time::{Duration, Instant};

/// More than this fraction of the width at the lift commits the switch.
pub const COMMIT_FRACTION: f64 = 0.30;
/// The settle after the lift: the fast token.
pub const SETTLE_MS: u64 = 140;
/// Horizontal travel (touchpad units) before the swipe decides it is a workspace swipe and not a vertical one.
pub const DECIDE_PX: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// the fingers are down
    Tracking,
    /// lifted: `from` to `to` (0 = back where it was, 1 = the new workspace in place) from `at`
    Settling { at: Instant, from: f64, to: f64 },
}

#[derive(Debug, Clone)]
pub struct WsSwipe {
    /// +1: the next workspace comes in from the right; -1: the previous one from the left
    pub dir: i32,
    pub origin: usize,
    pub target: usize,
    /// the width the travel is measured against, logical px
    pub width: f64,
    /// how far the new workspace has come in, 0 to 1 of the width
    pub progress: f64,
    pub phase: Phase,
}

impl WsSwipe {
    /// The incoming workspace's offset as the renderer wants it: the fraction of the width it still has to travel, on the side it comes from.
    pub fn offset_frac(&self, now: Instant) -> f64 {
        self.dir as f64 * (1.0 - self.current(now))
    }

    /// How far in the new workspace is at `now`.
    pub fn current(&self, now: Instant) -> f64 {
        match self.phase {
            Phase::Tracking => self.progress,
            Phase::Settling { at, from, to } => {
                let t = (now.saturating_duration_since(at).as_secs_f64() / (SETTLE_MS as f64 / 1000.0)).clamp(0.0, 1.0);
                from + (to - from) * crate::windows::motion::standard(t)
            }
        }
    }

    fn settled(&self, now: Instant) -> bool {
        matches!(self.phase, Phase::Settling { at, .. } if now.saturating_duration_since(at) >= Duration::from_millis(SETTLE_MS))
    }
}

/// BL9700: the workspace a three-finger swipe left/right lands on. With a window in its full screen Space the strip is the
/// two of them: the desktop and that Space. From the desktop the swipe to the Space's side goes there whatever the strip
/// order (the Space sits at the end of it); from the Space the swipe to the desktop's side goes back to the desktop. So
/// the swipe moves between desktop and full screen app as the maintainers asked, and at the ends it rubber-bands (None).
pub fn swipe_target(state: &CompositorState, origin: usize, dir: i32) -> Option<usize> {
    let count = state.pane.workspaces().len();
    let (space, home) = match crate::windows::fullscreen_space_indices(state) {
        Some(pair) => pair,
        None => {
            let t = if dir > 0 { origin + 1 } else { origin.wrapping_sub(1) };
            return (t < count).then_some(t);
        }
    };
    if origin == space {
        // from the Space, the swipe toward the desktop goes back to it
        return (home < count && space > home && dir < 0).then_some(home);
    }
    // from the desktop, the swipe toward the Space goes there (the Space is always after the desktop)
    (space < count && space > origin && dir > 0).then_some(space)
}

/// The fingers moved (`tx`, `ty` the swipe's total so far). Starts tracking when the travel is clearly horizontal and there is a workspace on
/// that side; follows the fingers while it is.
pub fn update(state: &mut CompositorState, tx: f64, ty: f64) {
    // a new swipe while the last one is still settling: the last one is finished at once
    if let Some(Phase::Settling { to, .. }) = state.ws_swipe.as_ref().map(|s| s.phase) {
        finish(state, to >= 1.0);
    }
    if let Some(s) = state.ws_swipe.as_mut() {
        if s.phase == Phase::Tracking {
            let travel = if s.dir > 0 { -tx } else { tx };
            s.progress = (travel / s.width.max(1.0)).clamp(0.0, 1.0);
            state.wayland_dirty = true;
        }
        return;
    }
    if tx.abs() < DECIDE_PX || tx.abs() < ty.abs() * 1.5 {
        return;
    }
    let dir = if tx < 0.0 { 1 } else { -1 };
    let origin = state.pane.active_workspace();
    let target = match swipe_target(state, origin, dir) {
        Some(t) => t,
        None => return,
    };
    if state.workspace_transit.is_some() || state.overview.is_some() {
        return;
    }
    if !state.pane.switch_workspace(target) {
        return;
    }
    // the picture being left, taken once; the pane moves to the new workspace underneath it (no timed transit: the fingers drive it)
    let (w, h) = state.output.physical_size;
    state.workspace_from = crate::shell::capture_screenshot(state).map(|px| std::sync::Arc::new((px, w, h))).ok();
    state.pane.switch_workspace(target);
    state.output_workspaces.clear();
    let width = state.output.logical_size().0 as f64;
    let travel = if dir > 0 { -tx } else { tx };
    state.ws_swipe = Some(WsSwipe { dir, origin, target, width, progress: (travel / width.max(1.0)).clamp(0.0, 1.0), phase: Phase::Tracking });
    state.wayland_dirty = true;
}

/// The fingers lifted (or the swipe was cancelled). Returns the direction of a committed switch (+1 next, -1 previous), None for a snap back
/// or when no workspace swipe was tracking.
pub fn end(state: &mut CompositorState, cancelled: bool) -> Option<i32> {
    let reduced = crate::windows::motion::reduced(state);
    let now = crate::windows::motion::now();
    let s = state.ws_swipe.as_mut()?;
    if s.phase != Phase::Tracking {
        return None;
    }
    let commit = !cancelled && s.progress > COMMIT_FRACTION;
    let to = if commit { 1.0 } else { 0.0 };
    let dir = s.dir;
    if reduced {
        finish(state, commit);
    } else {
        s.phase = Phase::Settling { at: now, from: s.progress, to };
    }
    state.wayland_dirty = true;
    commit.then_some(dir)
}

/// Every tick: a settle that has run its 140 ms is finished.
pub fn tick(state: &mut CompositorState) {
    let now = crate::windows::motion::now();
    let Some(s) = state.ws_swipe.as_ref() else { return };
    if s.settled(now) {
        let commit = matches!(s.phase, Phase::Settling { to, .. } if to >= 1.0);
        finish(state, commit);
    } else {
        state.wayland_dirty = true;
    }
}

/// The slide is over: a commit leaves the new workspace in place, a snap back puts the pane back on the one it left.
fn finish(state: &mut CompositorState, commit: bool) {
    if let Some(s) = state.ws_swipe.take() {
        if !commit {
            state.pane.switch_workspace(s.origin);
            state.output_workspaces.clear();
        }
        state.workspace_from = None;
        state.wayland_dirty = true;
    }
}

/// For the renderer (`windows::motion::workspace_slide`): the offset and the outgoing picture while a swipe is on screen.
pub fn slide(state: &CompositorState) -> Option<(f64, std::sync::Arc<(Vec<u8>, u32, u32)>)> {
    let s = state.ws_swipe.as_ref()?;
    let from = state.workspace_from.clone()?;
    Some((s.offset_frac(crate::windows::motion::now()), from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};
    use crate::state::Rect;

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { physical_size: (1000, 600), ..Default::default() });
        crate::windows::add_workspace(&mut s);
        crate::windows::add_workspace(&mut s);
        s
    }

    #[test]
    fn the_new_workspace_follows_the_fingers_one_to_one() {
        let mut s = desk();
        update(&mut s, -50.0, 2.0);
        let sw = s.ws_swipe.as_ref().expect("tracking");
        assert_eq!((sw.dir, sw.origin, sw.target), (1, 0, 1));
        assert_eq!(s.pane.active_workspace(), 1, "the new workspace is under the picture being left");
        let now = crate::windows::motion::now();
        for tx in [-100.0, -250.0, -400.0] {
            update(&mut s, tx, 5.0);
            let off = s.ws_swipe.as_ref().unwrap().offset_frac(now);
            assert!((off - (1.0 - (-tx) / 1000.0)).abs() < 1e-9, "tx {tx}: still {off} of the width to go");
        }
    }

    #[test]
    fn a_vertical_or_short_move_does_not_start_one_and_there_is_no_workspace_beyond_the_ends() {
        let mut s = desk();
        update(&mut s, -8.0, 0.0);
        assert!(s.ws_swipe.is_none(), "too short");
        update(&mut s, -40.0, -60.0);
        assert!(s.ws_swipe.is_none(), "vertical wins");
        update(&mut s, 60.0, 0.0);
        assert!(s.ws_swipe.is_none(), "no workspace before the first");
        assert_eq!(s.pane.active_workspace(), 0);
    }

    #[test]
    fn a_release_past_30_percent_commits_and_settles_inside_140_ms() {
        let mut s = desk();
        update(&mut s, -500.0, 0.0);
        assert_eq!(end(&mut s, false), Some(1), "50 percent commits");
        let sw = s.ws_swipe.as_ref().unwrap();
        let Phase::Settling { at: t0, from, to } = sw.phase else { panic!("settling") };
        assert_eq!((from, to), (0.5, 1.0));
        assert!(sw.current(t0 + Duration::from_millis(70)) > 0.5 && sw.current(t0 + Duration::from_millis(70)) < 1.0);
        assert_eq!(sw.current(t0 + Duration::from_millis(SETTLE_MS)), 1.0);
        assert!(sw.offset_frac(t0 + Duration::from_millis(SETTLE_MS)).abs() < 1e-9);
        assert!(!sw.settled(t0 + Duration::from_millis(139)) && sw.settled(t0 + Duration::from_millis(140)));
        finish(&mut s, true);
        assert!(s.ws_swipe.is_none() && s.workspace_from.is_none());
        assert_eq!(s.pane.active_workspace(), 1);
    }

    #[test]
    fn a_release_under_30_percent_snaps_back_to_the_workspace_it_left() {
        let mut s = desk();
        update(&mut s, -200.0, 0.0);
        assert_eq!(end(&mut s, false), None);
        let sw = s.ws_swipe.as_ref().unwrap();
        assert!(matches!(sw.phase, Phase::Settling { to, .. } if to == 0.0));
        finish(&mut s, false);
        assert_eq!(s.pane.active_workspace(), 0, "back where it was");
        assert!(s.ws_swipe.is_none());
        // exactly 30 percent is not past it
        let mut s = desk();
        update(&mut s, -300.0, 0.0);
        assert_eq!(end(&mut s, false), None);
    }

    #[test]
    fn a_cancelled_swipe_snaps_back_even_past_the_threshold() {
        let mut s = desk();
        update(&mut s, -600.0, 0.0);
        assert_eq!(end(&mut s, true), None);
        assert!(matches!(s.ws_swipe.as_ref().unwrap().phase, Phase::Settling { to, .. } if to == 0.0));
    }

    #[test]
    fn with_reduce_motion_the_switch_is_instant_at_the_lift_and_nothing_animates() {
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        update(&mut s, -500.0, 0.0);
        assert_eq!(end(&mut s, false), Some(1));
        assert!(s.ws_swipe.is_none(), "no settle");
        assert_eq!(s.pane.active_workspace(), 1);
        assert!(crate::windows::motion::workspace_slide(&s).is_none());
        // a snap back is instant too
        update(&mut s, 100.0, 0.0);
        assert_eq!(end(&mut s, false), None);
        assert!(s.ws_swipe.is_none());
        assert_eq!(s.pane.active_workspace(), 1);
    }

    #[test]
    fn the_tick_finishes_a_settle_after_its_140_ms() {
        let mut s = desk();
        update(&mut s, -500.0, 0.0);
        end(&mut s, false);
        tick(&mut s);
        assert!(s.ws_swipe.is_some(), "just started");
        if let Some(sw) = s.ws_swipe.as_mut() {
            sw.phase = Phase::Settling { at: Instant::now() - Duration::from_millis(150), from: 0.5, to: 1.0 };
        }
        tick(&mut s);
        assert!(s.ws_swipe.is_none());
        assert_eq!(s.pane.active_workspace(), 1);
    }

    /// The synthetic libinput gesture events (begin, updates, end) through the seat, as the real device sends them.
    #[test]
    fn synthetic_gesture_events_drive_it_end_to_end() {
        use crate::input::{InputSeat, SwipeAction, SwipePhase as P};
        let mut s = desk();
        let mut seat = InputSeat::new_test(1000, 600);
        seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, &mut s);
        for _ in 0..10 {
            seat.swipe_event(P::Update, 3, -50.0, 1.0, false, &mut s);
        }
        let now = crate::windows::motion::now();
        assert!((s.ws_swipe.as_ref().unwrap().offset_frac(now) - 0.5).abs() < 1e-9, "halfway, one to one");
        assert_eq!(seat.swipe_event(P::End, 3, 0.0, 0.0, false, &mut s), Some(SwipeAction::NextWorkspace));
        // a short one snaps back and reports nothing
        let mut s = desk();
        seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, &mut s);
        for _ in 0..10 {
            seat.swipe_event(P::Update, 3, -10.0, 0.0, false, &mut s);
        }
        assert_eq!(seat.swipe_event(P::End, 3, 0.0, 0.0, false, &mut s), None);
        assert!(matches!(s.ws_swipe.as_ref().unwrap().phase, Phase::Settling { to, .. } if to == 0.0));
        // a cancelled one (the fingers left the pad mid-gesture) too
        let mut s = desk();
        seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, &mut s);
        seat.swipe_event(P::Update, 3, -700.0, 0.0, false, &mut s);
        seat.swipe_event(P::End, 3, 0.0, 0.0, true, &mut s);
        assert!(matches!(s.ws_swipe.as_ref().unwrap().phase, Phase::Settling { to, .. } if to == 0.0));
    }

    /// BL4375: a tracked workspace swipe must never hang. The seat drops its own
    /// tracking when the finger count changes or a delta is broken; each of those
    /// paths has to snap the swipe back instead of leaving it stuck on screen.
    #[test]
    fn bl4375_a_finger_count_change_mid_gesture_snaps_the_swipe_back() {
        let mut s = desk();
        update(&mut s, -50.0, 0.0);
        assert!(s.ws_swipe.is_some(), "tracking");
        end(&mut s, true);
        assert!(matches!(s.ws_swipe.as_ref().unwrap().phase, Phase::Settling { to, .. } if to == 0.0));
        finish(&mut s, false);
        assert!(s.ws_swipe.is_none() && s.workspace_from.is_none());
        assert_eq!(s.pane.active_workspace(), 0);
    }

    /// BL4375: through the shipped seat path, a malformed gesture (count change or
    /// count mismatch on end) leaves no workspace swipe stuck tracking.
    #[test]
    fn bl4375_malformed_gestures_through_the_seat_leave_no_swipe_stuck() {
        use crate::input::{InputSeat, SwipePhase as P};
        let mut s = desk();
        let mut seat = InputSeat::new_test(1000, 600);
        seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, &mut s);
        seat.swipe_event(P::Update, 3, -50.0, 0.0, false, &mut s);
        assert!(s.ws_swipe.is_some());
        seat.swipe_event(P::Update, 4, -50.0, 0.0, false, &mut s);
        assert!(s.ws_swipe.as_ref().map_or(true, |w| matches!(w.phase, Phase::Settling { to, .. } if to == 0.0)),
            "the tracked swipe snapped back, not stuck tracking");
        finish(&mut s, false);
        assert!(s.ws_swipe.is_none());

        let mut s = desk();
        seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, &mut s);
        seat.swipe_event(P::Update, 3, -50.0, 0.0, false, &mut s);
        seat.swipe_event(P::End, 4, 0.0, 0.0, false, &mut s);
        assert!(s.ws_swipe.as_ref().map_or(true, |w| matches!(w.phase, Phase::Settling { to, .. } if to == 0.0)));
        finish(&mut s, false);
        assert!(s.ws_swipe.is_none());
        assert_eq!(s.pane.active_workspace(), 0);
    }


    /// BL9700: the desktop and the full screen Space's workspace, as the green button leaves them.
    fn desk_with_fullscreen_space() -> (CompositorState, crate::state::WindowId, usize, usize) {
        let mut s = desk();
        s.pane.add_workspace().unwrap();
        let id = crate::state::WindowId(41);
        crate::windows::add_window(&mut s, id, "Settings".into(), Rect { x: 10, y: 10, width: 200, height: 100 }, String::new());
        s.windows.get_mut(&id).unwrap().geometry = Rect { x: 10, y: 10, width: 200, height: 100 };
        let home = s.pane.window_workspace(id.0);
        crate::windows::enter_fullscreen_space(&mut s, id).unwrap();
        let space = s.pane.window_workspace(id.0);
        (s, id, home, space)
    }


    #[test]
    fn bl9700_three_finger_swipe_moves_between_the_desktop_and_the_full_screen_app() {
        let (mut s, id, home, space) = desk_with_fullscreen_space();
        assert_ne!(space, home, "the full screen window is on a Space of its own");
        s.pane.switch_workspace(home);
        // from the desktop toward the Space: it is reached whatever side of the strip the Space is on (here, the end)
        let (to_space, to_home) = if space >= home { (1, -1) } else { (-1, 1) };
        assert_eq!(swipe_target(&s, home, to_space), Some(space), "the swipe toward the full screen app");
        assert_eq!(swipe_target(&s, home, -to_space), None, "the other side of the desktop is the end of the strip");
        // the fingers drive it; the settle's 140 ms is read on the motion clock, which a test on a loaded build holds still
        crate::windows::motion::with_clock_held(|| {
            update(&mut s, if to_space > 0 { -400.0 } else { 400.0 }, 0.0);
            let sw = s.ws_swipe.as_ref().expect("tracking");
            assert_eq!((sw.dir, sw.origin, sw.target), (to_space, home, space));
            assert_eq!(end(&mut s, false), Some(to_space));
            finish(&mut s, true);
        });
        assert_eq!(s.pane.active_workspace(), space);
        assert!(crate::windows::is_window_visible(&s, id), "the full screen app is there");
        // from the app: the swipe back lands on the desktop
        assert_eq!(swipe_target(&s, space, to_home), Some(home));
        update(&mut s, if to_space > 0 { 300.0 } else { -300.0 }, 0.0);
        let sw = s.ws_swipe.as_ref().expect("tracking");
        assert_eq!((sw.dir, sw.origin, sw.target), (to_home, space, home));
        end(&mut s, false);
        finish(&mut s, true);
        assert_eq!(s.pane.active_workspace(), home);
        assert!(!crate::windows::is_window_visible(&s, id), "the app waits on its Space");
    }

    #[test]
    fn bl9700_without_a_full_screen_app_the_swipe_is_the_strip_as_before() {
        let mut s = desk();
        assert_eq!(swipe_target(&s, 0, 1), Some(1));
        assert_eq!(swipe_target(&s, 1, -1), Some(0));
        assert_eq!(swipe_target(&s, 1, 1), Some(2));
        assert_eq!(swipe_target(&s, 2, -1), Some(1));
    }

}
