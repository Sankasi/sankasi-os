//! BL3439: Touchpad gesture recognition for Dell Latitude 7300 ALPS/Synaptics pad.
//!
//! Two-finger scroll velocity maps linearly to content scroll with 1:1 tracking
//! at ≤100 px/s pointer speed. Three-finger swipe left/right triggers workspace
//! switch with `base` duration (220 ms per look-and-feel.md §9). Palm rejection
//! suppresses accidental input when typing within 300 ms of last keystroke.
//! Tap-to-click latency ≤50 ms.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Workspace switch settle animation: base 220 ms per look-and-feel.md §9.
pub const WORKSPACE_SWITCH_MS: u64 = 220;

/// Scroll content update animation: instant 80 ms per look-and-feel.md §9.
pub const SCROLL_UPDATE_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — gesture thresholds
// ---------------------------------------------------------------------------

/// Maximum pointer speed (px/s) for 1:1 scroll tracking.
pub const MAX_1TO1_SPEED_PX_S: f64 = 100.0;

/// Palm rejection window after last keystroke (ms).
pub const PALM_REJECT_MS: u64 = 300;

/// Maximum tap-to-click latency (ms).
pub const TAP_TO_CLICK_MAX_LATENCY_MS: u64 = 50;

/// Minimum horizontal travel (touchpad units) before deciding workspace swipe.
pub const SWIPE_DECIDE_PX: f64 = 12.0;

/// Fraction of output width at lift that commits workspace switch (>30%).
pub const COMMIT_FRACTION: f64 = 0.30;

/// Finger count for two-finger scroll.
pub const TWO_FINGER_SCROLL: u32 = 2;

/// Finger count for three-finger workspace swipe.
pub const THREE_FINGER_SWIPE: u32 = 3;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Gesture feedback indicator colour token.
pub const GESTURE_FEEDBACK_COLOUR_TOKEN: &str = "accent";

// ---------------------------------------------------------------------------
// Palm rejection
// ---------------------------------------------------------------------------

/// Tracks keystroke timing for palm rejection.
#[derive(Clone, Debug)]
pub struct PalmRejector {
    /// When the last keystroke occurred.
    pub last_keystroke: Option<Instant>,
}

impl PalmRejector {
    pub fn new() -> Self {
        Self {
            last_keystroke: None,
        }
    }

    /// Record a keystroke at the given time.
    pub fn record_keystroke(&mut self, now: Instant) {
        self.last_keystroke = Some(now);
    }

    /// Whether touchpad input should be suppressed due to recent typing.
    pub fn should_reject(&self, now: Instant) -> bool {
        self.last_keystroke
            .map(|t| now.saturating_duration_since(t).as_millis() as u64 <= PALM_REJECT_MS)
            .unwrap_or(false)
    }

    /// Milliseconds remaining in the palm rejection window (0 if expired or no keystroke).
    pub fn rejection_remaining_ms(&self, now: Instant) -> u64 {
        self.last_keystroke
            .map(|t| {
                let elapsed = now.saturating_duration_since(t).as_millis() as u64;
                PALM_REJECT_MS.saturating_sub(elapsed)
            })
            .unwrap_or(0)
    }
}

impl Default for PalmRejector {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Two-finger scroll
// ---------------------------------------------------------------------------

/// State of a two-finger scroll gesture.
#[derive(Clone, Debug)]
pub struct TwoFingerScroll {
    /// Accumulated vertical delta (positive = scroll down).
    pub delta_y: f64,
    /// Accumulated horizontal delta (positive = scroll right).
    pub delta_x: f64,
    /// Whether the scroll is active.
    pub active: bool,
    /// When the scroll began.
    pub started_at: Option<Instant>,
}

impl TwoFingerScroll {
    pub fn new() -> Self {
        Self {
            delta_y: 0.0,
            delta_x: 0.0,
            active: false,
            started_at: None,
        }
    }

    /// Begin a two-finger scroll.
    pub fn begin(&mut self, now: Instant) {
        self.delta_y = 0.0;
        self.delta_x = 0.0;
        self.active = true;
        self.started_at = Some(now);
    }

    /// Update with new delta from libinput.
    pub fn update(&mut self, dx: f64, dy: f64) {
        if self.active {
            self.delta_x += dx;
            self.delta_y += dy;
        }
    }

    /// End the scroll gesture.
    pub fn end(&mut self) {
        self.active = false;
    }

    /// Compute the effective scroll amount with 1:1 tracking at ≤100 px/s.
    /// Returns (scroll_x, scroll_y) in logical pixels.
    pub fn scroll_output(&self, elapsed: Duration) -> (f64, f64) {
        if !self.active || elapsed.is_zero() {
            return (0.0, 0.0);
        }
        let speed = (self.delta_y.abs() + self.delta_x.abs()) / elapsed.as_secs_f64();
        if speed <= MAX_1TO1_SPEED_PX_S {
            // 1:1 tracking
            (self.delta_x, self.delta_y)
        } else {
            // Scale proportionally above threshold
            let scale = MAX_1TO1_SPEED_PX_S / speed;
            (self.delta_x * scale, self.delta_y * scale)
        }
    }
}

impl Default for TwoFingerScroll {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Three-finger workspace swipe
// ---------------------------------------------------------------------------

/// Phase of a three-finger workspace swipe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwipePhase {
    /// Fingers are tracking on the touchpad.
    Tracking,
    /// Lifted; animating to final position.
    Settling { at: Instant, from: f64, to: f64 },
}

/// A three-finger horizontal workspace swipe gesture.
#[derive(Clone, Debug)]
pub struct WorkspaceSwipe {
    /// Direction: +1 = next workspace (from right), -1 = previous (from left).
    pub dir: i32,
    /// Origin workspace index.
    pub origin: usize,
    /// Target workspace index.
    pub target: usize,
    /// Output width in logical pixels.
    pub width: f64,
    /// Progress 0.0 to 1.0.
    pub progress: f64,
    /// Current phase.
    pub phase: SwipePhase,
}

impl WorkspaceSwipe {
    /// Create a new workspace swipe.
    pub fn new(dir: i32, origin: usize, target: usize, width: f64) -> Self {
        Self {
            dir,
            origin,
            target,
            width,
            progress: 0.0,
            phase: SwipePhase::Tracking,
        }
    }

    /// Update progress during tracking.
    pub fn update_tracking(&mut self, total_dx: f64) {
        if self.phase == SwipePhase::Tracking {
            let travel = if self.dir > 0 { -total_dx } else { total_dx };
            self.progress = (travel / self.width.max(1.0)).clamp(0.0, 1.0);
        }
    }

    /// Commit or cancel the swipe at lift. Returns true if committed.
    pub fn settle(&mut self, now: Instant) -> bool {
        if self.phase != SwipePhase::Tracking {
            return false;
        }
        let commit = self.progress > COMMIT_FRACTION;
        let to = if commit { 1.0 } else { 0.0 };
        self.phase = SwipePhase::Settling {
            at: now,
            from: self.progress,
            to,
        };
        commit
    }

    /// Current visual progress at the given time (includes settling animation).
    pub fn current_progress(&self, now: Instant) -> f64 {
        match self.phase {
            SwipePhase::Tracking => self.progress,
            SwipePhase::Settling { at, from, to } => {
                let elapsed = now.saturating_duration_since(at).as_secs_f64();
                let t = (elapsed / (WORKSPACE_SWITCH_MS as f64 / 1000.0)).clamp(0.0, 1.0);
                // Standard ease curve
                let eased = t * t * (3.0 - 2.0 * t);
                from + (to - from) * eased
            }
        }
    }

    /// Whether the settling animation has completed.
    pub fn settled(&self, now: Instant) -> bool {
        matches!(self.phase, SwipePhase::Settling { at, .. }
            if now.saturating_duration_since(at) >= Duration::from_millis(WORKSPACE_SWITCH_MS))
    }

    /// The incoming workspace's offset fraction for the renderer.
    pub fn offset_frac(&self, now: Instant) -> f64 {
        self.dir as f64 * (1.0 - self.current_progress(now))
    }
}

// ---------------------------------------------------------------------------
// Tap-to-click
// ---------------------------------------------------------------------------

/// Tap-to-click state tracker.
#[derive(Clone, Debug)]
pub struct TapToClick {
    /// When the tap began (finger down).
    pub tap_started: Option<Instant>,
    /// Whether a tap is in progress.
    pub tapping: bool,
}

impl TapToClick {
    pub fn new() -> Self {
        Self {
            tap_started: None,
            tapping: false,
        }
    }

    /// Record finger down for potential tap.
    pub fn finger_down(&mut self, now: Instant) {
        self.tap_started = Some(now);
        self.tapping = true;
    }

    /// Record finger up; returns true if this was a valid tap within latency budget.
    pub fn finger_up(&mut self, now: Instant) -> bool {
        if !self.tapping {
            return false;
        }
        self.tapping = false;
        let valid = self
            .tap_started
            .map(|t| now.saturating_duration_since(t).as_millis() as u64 <= TAP_TO_CLICK_MAX_LATENCY_MS)
            .unwrap_or(false);
        self.tap_started = None;
        valid
    }

    /// Cancel an in-progress tap (e.g., finger moved too far).
    pub fn cancel(&mut self) {
        self.tapping = false;
        self.tap_started = None;
    }
}

impl Default for TapToClick {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3439_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3439_workspace_switch_is_base_220ms() {
        assert_eq!(
            WORKSPACE_SWITCH_MS, 220,
            "BL3439: workspace switch must use base (220 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3439_scroll_update_is_instant_80ms() {
        assert_eq!(SCROLL_UPDATE_MS, 80);
    }

    #[test]
    fn bl3439_max_1to1_speed_is_100_px_s() {
        assert_eq!(MAX_1TO1_SPEED_PX_S, 100.0);
    }

    #[test]
    fn bl3439_palm_reject_is_300ms() {
        assert_eq!(PALM_REJECT_MS, 300);
    }

    #[test]
    fn bl3439_tap_to_click_max_latency_is_50ms() {
        assert_eq!(TAP_TO_CLICK_MAX_LATENCY_MS, 50);
    }

    #[test]
    fn bl3439_commit_fraction_is_30_percent() {
        assert_eq!(COMMIT_FRACTION, 0.30);
    }

    #[test]
    fn bl3439_gesture_feedback_colour_is_accent() {
        assert_eq!(GESTURE_FEEDBACK_COLOUR_TOKEN, "accent");
    }

    // -- Palm rejection ---------------------------------------------------

    #[test]
    fn bl3439_palm_reject_no_keystroke_allows_input() {
        let pr = PalmRejector::new();
        assert!(!pr.should_reject(Instant::now()));
    }

    #[test]
    fn bl3439_palm_reject_within_window_suppresses() {
        let mut pr = PalmRejector::new();
        let t0 = Instant::now();
        pr.record_keystroke(t0);
        assert!(pr.should_reject(t0));
        assert!(pr.should_reject(t0 + Duration::from_millis(299)));
        assert!(!pr.should_reject(t0 + Duration::from_millis(301)));
    }

    #[test]
    fn bl3439_palm_reject_boundary_at_300ms() {
        let mut pr = PalmRejector::new();
        let t0 = Instant::now();
        pr.record_keystroke(t0);
        assert!(pr.should_reject(t0 + Duration::from_millis(300)));
    }

    #[test]
    fn bl3439_palm_reject_remaining_ms() {
        let mut pr = PalmRejector::new();
        let t0 = Instant::now();
        pr.record_keystroke(t0);
        assert_eq!(pr.rejection_remaining_ms(t0), 300);
        assert_eq!(pr.rejection_remaining_ms(t0 + Duration::from_millis(100)), 200);
        assert_eq!(pr.rejection_remaining_ms(t0 + Duration::from_millis(300)), 0);
        assert_eq!(pr.rejection_remaining_ms(t0 + Duration::from_millis(500)), 0);
    }

    // -- Two-finger scroll ------------------------------------------------

    #[test]
    fn bl3439_two_finger_scroll_begin_end() {
        let mut s = TwoFingerScroll::new();
        assert!(!s.active);
        s.begin(Instant::now());
        assert!(s.active);
        s.end();
        assert!(!s.active);
    }

    #[test]
    fn bl3439_two_finger_scroll_accumulates_delta() {
        let mut s = TwoFingerScroll::new();
        s.begin(Instant::now());
        s.update(0.0, 10.0);
        s.update(0.0, 15.0);
        assert_eq!(s.delta_y, 25.0);
    }

    #[test]
    fn bl3439_two_finger_scroll_1to1_tracking_at_low_speed() {
        let mut s = TwoFingerScroll::new();
        s.begin(Instant::now());
        s.update(0.0, 50.0); // 50 px over 1 second = 50 px/s < 100
        let (sx, sy) = s.scroll_output(Duration::from_secs(1));
        assert_eq!(sx, 0.0);
        assert_eq!(sy, 50.0);
    }

    #[test]
    fn bl3439_two_finger_scroll_scaled_above_threshold() {
        let mut s = TwoFingerScroll::new();
        s.begin(Instant::now());
        s.update(0.0, 200.0); // 200 px over 1 second = 200 px/s > 100
        let (_, sy) = s.scroll_output(Duration::from_secs(1));
        // Scaled: 200 * (100/200) = 100
        assert!((sy - 100.0).abs() < 0.01, "expected ~100, got {}", sy);
    }

    #[test]
    fn bl3439_two_finger_scroll_inactive_returns_zero() {
        let s = TwoFingerScroll::new();
        let (sx, sy) = s.scroll_output(Duration::from_secs(1));
        assert_eq!(sx, 0.0);
        assert_eq!(sy, 0.0);
    }

    // -- Three-finger workspace swipe -------------------------------------

    #[test]
    fn bl3439_workspace_swipe_tracking() {
        let mut ws = WorkspaceSwipe::new(1, 0, 1, 1920.0);
        assert_eq!(ws.phase, SwipePhase::Tracking);
        ws.update_tracking(-500.0); // moving left → next workspace
        assert!(ws.progress > 0.0);
    }

    #[test]
    fn bl3439_workspace_swipe_commit_above_threshold() {
        let mut ws = WorkspaceSwipe::new(1, 0, 1, 1920.0);
        ws.progress = 0.5; // > 30%
        let committed = ws.settle(Instant::now());
        assert!(committed, "BL3439: swipe above 30% must commit");
    }

    #[test]
    fn bl3439_workspace_swipe_cancel_below_threshold() {
        let mut ws = WorkspaceSwipe::new(1, 0, 1, 1920.0);
        ws.progress = 0.2; // < 30%
        let committed = ws.settle(Instant::now());
        assert!(!committed, "BL3439: swipe below 30% must cancel");
    }

    #[test]
    fn bl3439_workspace_swipe_settling_animation() {
        let mut ws = WorkspaceSwipe::new(1, 0, 1, 1920.0);
        ws.progress = 0.5;
        let t0 = Instant::now();
        ws.settle(t0);

        // At start of settle: progress should be near from value.
        let p0 = ws.current_progress(t0);
        assert!((p0 - 0.5).abs() < 0.01);

        // At end of settle: progress should be at target (1.0 for commit).
        let p_end = ws.current_progress(t0 + Duration::from_millis(220));
        assert!((p_end - 1.0).abs() < 0.01, "expected ~1.0, got {}", p_end);

        // Settled after full duration.
        assert!(ws.settled(t0 + Duration::from_millis(220)));
        assert!(!ws.settled(t0 + Duration::from_millis(100)));
    }

    #[test]
    fn bl3439_workspace_swipe_offset_frac() {
        let mut ws = WorkspaceSwipe::new(1, 0, 1, 1920.0);
        ws.progress = 0.5;
        // dir=1, progress=0.5 → offset = 1 * (1 - 0.5) = 0.5
        let off = ws.offset_frac(Instant::now());
        assert!((off - 0.5).abs() < 0.01);
    }

    // -- Tap-to-click -----------------------------------------------------

    #[test]
    fn bl3439_tap_to_click_valid_within_latency() {
        let mut tap = TapToClick::new();
        let t0 = Instant::now();
        tap.finger_down(t0);
        assert!(tap.tapping);
        let valid = tap.finger_up(t0 + Duration::from_millis(30));
        assert!(valid, "BL3439: tap within 50 ms must register as click");
        assert!(!tap.tapping);
    }

    #[test]
    fn bl3439_tap_to_click_invalid_exceeds_latency() {
        let mut tap = TapToClick::new();
        let t0 = Instant::now();
        tap.finger_down(t0);
        let valid = tap.finger_up(t0 + Duration::from_millis(60));
        assert!(!valid, "BL3439: tap exceeding 50 ms must not register");
    }

    #[test]
    fn bl3439_tap_to_click_boundary_at_50ms() {
        let mut tap = TapToClick::new();
        let t0 = Instant::now();
        tap.finger_down(t0);
        let valid = tap.finger_up(t0 + Duration::from_millis(50));
        assert!(valid, "BL3439: tap at exactly 50 ms must register");
    }

    #[test]
    fn bl3439_tap_to_click_cancel() {
        let mut tap = TapToClick::new();
        tap.finger_down(Instant::now());
        tap.cancel();
        assert!(!tap.tapping);
        let valid = tap.finger_up(Instant::now());
        assert!(!valid);
    }

    #[test]
    fn bl3439_tap_to_click_no_tap_in_progress() {
        let mut tap = TapToClick::new();
        let valid = tap.finger_up(Instant::now());
        assert!(!valid);
    }

    // -- Full workflow: two-finger scroll with palm rejection -------------

    #[test]
    fn bl3439_full_workflow_scroll_with_palm_rejection() {
        let mut pr = PalmRejector::new();
        let mut scroll = TwoFingerScroll::new();
        let t0 = Instant::now();

        // Type a key → palm rejection active.
        pr.record_keystroke(t0);
        assert!(pr.should_reject(t0 + Duration::from_millis(100)));

        // After 300 ms, palm rejection expires → scroll allowed.
        let t_scroll = t0 + Duration::from_millis(301);
        assert!(!pr.should_reject(t_scroll));

        scroll.begin(t_scroll);
        scroll.update(0.0, 50.0);
        let (_, sy) = scroll.scroll_output(Duration::from_secs(1));
        assert_eq!(sy, 50.0, "BL3439: scroll must work after palm rejection expires");
    }

    // -- Full workflow: three-finger swipe commits workspace switch -------

    #[test]
    fn bl3439_full_workflow_three_finger_swipe_commits() {
        let t0 = Instant::now();
        let mut ws = WorkspaceSwipe::new(-1, 1, 0, 1920.0);

        // Simulate tracking: swipe right (previous workspace).
        ws.update_tracking(800.0); // 800/1920 ≈ 0.42 > 0.30
        assert!(ws.progress > COMMIT_FRACTION);

        // Lift → commit.
        let committed = ws.settle(t0);
        assert!(committed);

        // Animation completes within base duration.
        assert!(!ws.settled(t0 + Duration::from_millis(100)));
        assert!(ws.settled(t0 + Duration::from_millis(220)));
    }

    // -- Full workflow: tap-to-click within latency -----------------------

    #[test]
    fn bl3439_full_workflow_tap_registers_as_click() {
        let mut tap = TapToClick::new();
        let t0 = Instant::now();

        tap.finger_down(t0);
        let clicked = tap.finger_up(t0 + Duration::from_millis(25));

        assert!(clicked, "BL3439: tap within 50 ms must produce a click event");
    }
}