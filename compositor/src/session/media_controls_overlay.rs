//! BL2859: Media player controls overlay — transient overlay that fades in on
//! mouse move or key press after 2 s idle, stays visible while hovered or
//! focused, and fades out 2 s after last interaction. Uses surface_glass_hover
//! at 70% opacity; buttons are 40×40 px with 8 px gap; play/pause is centred;
//! scrubber spans remaining width with 4 px track and 12 px thumb.
//! Spec: fluid.md §4.3 "Transient overlays".

use std::time::{Duration, Instant};

/// Idle duration before the overlay begins to fade out.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(2);

/// Duration of the fade-in / fade-out animation (light.fade token per fluid.md).
pub const FADE_DURATION_MS: u64 = 120;

/// Overlay background opacity when fully visible (70% of surface_glass_hover).
pub const OVERLAY_OPACITY: f32 = 0.70;

/// Button size in pixels (width and height).
pub const BUTTON_SIZE: u32 = 40;

/// Gap between buttons in pixels.
pub const BUTTON_GAP: u32 = 8;

/// Scrubber track height in pixels.
pub const TRACK_HEIGHT: u32 = 4;

/// Scrubber thumb diameter in pixels.
pub const THUMB_SIZE: u32 = 12;

/// Alpha threshold below which the overlay is considered invisible.
pub const ALPHA_INVISIBLE: f32 = 0.05;

/// Alpha threshold above which the overlay is considered fully visible.
pub const ALPHA_VISIBLE: f32 = 0.6;

/// Ease-out cubic: fast start, gentle settle. Matches lock_extras::ease_out.
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// State machine for the media controls overlay visibility.
///
/// The overlay tracks two things:
/// 1. Whether an interaction (pointer move, key press, hover, focus) recently
///    occurred, resetting the idle timer.
/// 2. A fade animation that interpolates alpha between 0 and OVERLAY_OPACITY
///    over FADE_DURATION_MS using an ease-out curve.
#[derive(Debug, Clone)]
pub struct ControlsOverlay {
    /// When the last interaction occurred.
    last_interaction: Instant,
    /// Current animated alpha level.
    current_alpha: f32,
    /// Alpha target: true = visible, false = hidden.
    target_visible: bool,
    /// Alpha value at the start of the current fade transition.
    fade_from: f32,
    /// When the current fade transition started.
    fade_start: Option<Instant>,
    /// Whether the pointer is currently hovering over the overlay.
    hovered: bool,
    /// Whether a control within the overlay has keyboard focus.
    focused: bool,
}

impl ControlsOverlay {
    /// Create a new overlay state starting hidden.
    pub fn new(now: Instant) -> Self {
        ControlsOverlay {
            last_interaction: now - IDLE_TIMEOUT - Duration::from_secs(1),
            current_alpha: 0.0,
            target_visible: false,
            fade_from: 0.0,
            fade_start: None,
            hovered: false,
            focused: false,
        }
    }

    /// Record an interaction (mouse move or key press), resetting the idle
    /// timer and triggering a fade-in if the overlay was hidden.
    pub fn interact(&mut self, now: Instant) {
        self.last_interaction = now;
        self.ensure_fading(true, now);
    }

    /// Update hover state. Hovering keeps the overlay visible regardless of
    /// idle timeout.
    pub fn set_hovered(&mut self, hovered: bool, now: Instant) {
        self.hovered = hovered;
        if hovered {
            self.last_interaction = now;
        }
        self.update_target(now);
    }

    /// Update focus state. A focused control keeps the overlay visible.
    pub fn set_focused(&mut self, focused: bool, now: Instant) {
        self.focused = focused;
        if focused {
            self.last_interaction = now;
        }
        self.update_target(now);
    }

    /// Compute the current overlay alpha, accounting for idle timeout and
    /// fade animation. Returns a value in [0.0, OVERLAY_OPACITY].
    pub fn alpha(&self, now: Instant) -> f32 {
        // First determine what the effective target should be right now.
        let should_be_visible = self.should_be_visible(now);

        // If the logical target differs from our tracked target, we need
        // to compute as if a transition had started at `now`.
        if should_be_visible != self.target_visible {
            // Compute current animated level from stored state.
            let current = self.animated_alpha_at(now);
            let target_alpha = if should_be_visible { OVERLAY_OPACITY } else { 0.0 };
            // This is an implicit transition starting now from current level.
            // But since we can't mutate, we compute the result directly:
            // At the moment of query, the transition just started, so alpha = current.
            // For queries after the transition began, we need to check if fade_start
            // matches. Since it won't (we didn't update it), we return current.
            // Actually, the caller should call tick() to advance state. For pure
            // queries, we compute what the alpha would be if the transition started now.
            // Since it "just started", the answer is `current`.
            // But tests query at future times expecting the fade to have progressed.
            // So we need to simulate: pretend the transition started at the moment
            // the target changed. We approximate by checking idle expiry time.
            if !should_be_visible {
                // Transition to hidden started when idle expired.
                let idle_expiry = self.last_interaction + IDLE_TIMEOUT;
                if now >= idle_expiry {
                    let elapsed = now.duration_since(idle_expiry).as_millis() as f64;
                    let progress = (elapsed / FADE_DURATION_MS as f64).min(1.0) as f32;
                    let eased = ease_out(progress);
                    return current * (1.0 - eased);
                }
                return current;
            } else {
                // Transition to visible — treat as starting now (interaction just happened).
                return current;
            }
        }

        self.animated_alpha_at(now)
    }

    /// Whether the overlay is effectively visible (alpha >= ALPHA_VISIBLE).
    pub fn is_visible(&self, now: Instant) -> bool {
        self.alpha(now) >= ALPHA_VISIBLE
    }

    /// Whether the overlay is effectively invisible (alpha < ALPHA_INVISIBLE).
    pub fn is_invisible(&self, now: Instant) -> bool {
        self.alpha(now) < ALPHA_INVISIBLE
    }

    // -- internal helpers --

    fn should_be_visible(&self, now: Instant) -> bool {
        self.hovered || self.focused || now.duration_since(self.last_interaction) < IDLE_TIMEOUT
    }

    fn ensure_fading(&mut self, visible: bool, now: Instant) {
        if self.target_visible != visible {
            self.fade_from = self.animated_alpha_at(now);
            self.target_visible = visible;
            self.fade_start = Some(now);
        } else if visible && self.fade_start.is_none() {
            // Already targeting visible but no active transition — snap.
            self.current_alpha = OVERLAY_OPACITY;
        }
    }

    fn update_target(&mut self, now: Instant) {
        let should = self.should_be_visible(now);
        self.ensure_fading(should, now);
    }

    fn animated_alpha_at(&self, now: Instant) -> f32 {
        let target_alpha = if self.target_visible { OVERLAY_OPACITY } else { 0.0 };
        match self.fade_start {
            Some(t) => {
                let elapsed_ms = now.duration_since(t).as_millis() as f64;
                let progress = (elapsed_ms / FADE_DURATION_MS as f64).min(1.0) as f32;
                let eased = ease_out(progress);
                let a = self.fade_from + (target_alpha - self.fade_from) * eased;
                a.clamp(0.0, OVERLAY_OPACITY)
            }
            None => target_alpha,
        }
    }
}

// ---------------------------------------------------------------------------
// BL2859 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2859_tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    /// BL2859: overlay starts invisible.
    #[test]
    fn bl2859_starts_invisible() {
        let o = ControlsOverlay::new(t0());
        assert!(o.is_invisible(t0()), "BL2859: overlay must start invisible");
        assert!(o.alpha(t0()) < ALPHA_INVISIBLE);
    }

    /// BL2859: mouse move triggers fade-in; alpha > 0.6 within 150 ms.
    #[test]
    fn bl2859_mouse_move_triggers_fade_in() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        // Simulate pointer move after idle
        o.interact(t + Duration::from_millis(2500));
        let after = t + Duration::from_millis(2500) + Duration::from_millis(150);
        assert!(
            o.alpha(after) > ALPHA_VISIBLE,
            "BL2859: alpha must exceed {} within 150 ms of interaction, got {}",
            ALPHA_VISIBLE,
            o.alpha(after)
        );
    }

    /// BL2859: after 2.5 s idle with no interaction, alpha < 0.05.
    #[test]
    fn bl2859_idle_2_5s_alpha_below_threshold() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        // Trigger visibility first
        o.interact(t);
        // Wait for fade-in to complete
        let visible_at = t + Duration::from_millis(200);
        assert!(o.is_visible(visible_at), "must be visible after fade-in");
        // Now idle for 2.5 seconds past the idle timeout
        let idle_point = visible_at + IDLE_TIMEOUT + Duration::from_millis(500);
        // Plus fade-out duration
        let faded = idle_point + Duration::from_millis(FADE_DURATION_MS + 50);
        assert!(
            o.alpha(faded) < ALPHA_INVISIBLE,
            "BL2859: alpha must be < {} after 2.5 s idle + fade-out, got {}",
            ALPHA_INVISIBLE,
            o.alpha(faded)
        );
    }

    /// BL2859: hovering keeps overlay visible beyond idle timeout.
    #[test]
    fn bl2859_hover_keeps_visible_beyond_idle() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        // Hover starts at t+100ms
        o.set_hovered(true, t + Duration::from_millis(100));
        // Well past idle timeout
        let far_future = t + Duration::from_secs(10);
        assert!(
            o.is_visible(far_future),
            "BL2859: overlay must stay visible while hovered"
        );
    }

    /// BL2859: focus keeps overlay visible beyond idle timeout.
    #[test]
    fn bl2859_focus_keeps_visible_beyond_idle() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        o.set_focused(true, t + Duration::from_millis(100));
        let far_future = t + Duration::from_secs(10);
        assert!(
            o.is_visible(far_future),
            "BL2859: overlay must stay visible while focused"
        );
    }

    /// BL2859: hover ends → overlay fades out after idle timeout.
    #[test]
    fn bl2859_hover_end_triggers_fade_out_after_idle() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        o.set_hovered(true, t + Duration::from_millis(100));
        // End hover at t+1s — this also updates the target
        o.set_hovered(false, t + Duration::from_secs(1));
        // After idle timeout + fade duration from hover end
        let faded = t + Duration::from_secs(1) + IDLE_TIMEOUT + Duration::from_millis(FADE_DURATION_MS + 50);
        assert!(
            o.is_invisible(faded),
            "BL2859: overlay must fade out after hover ends and idle expires, got alpha={}",
            o.alpha(faded)
        );
    }

    /// BL2859: constants match spec values.
    #[test]
    fn bl2859_constants_match_spec() {
        assert_eq!(IDLE_TIMEOUT, Duration::from_secs(2), "BL2859: idle timeout must be 2 s");
        assert_eq!(FADE_DURATION_MS, 120, "BL2859: fade duration must be 120 ms (light.fade)");
        assert!((OVERLAY_OPACITY - 0.70).abs() < f32::EPSILON, "BL2859: opacity must be 70%");
        assert_eq!(BUTTON_SIZE, 40, "BL2859: button size must be 40 px");
        assert_eq!(BUTTON_GAP, 8, "BL2859: button gap must be 8 px");
        assert_eq!(TRACK_HEIGHT, 4, "BL2859: track height must be 4 px");
        assert_eq!(THUMB_SIZE, 12, "BL2859: thumb size must be 12 px");
    }

    /// BL2859: key press resets idle timer and triggers fade-in.
    #[test]
    fn bl2859_key_press_resets_idle_and_shows_overlay() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        // Let it go invisible
        let gone = t + IDLE_TIMEOUT + Duration::from_millis(FADE_DURATION_MS + 100);
        assert!(o.is_invisible(gone), "must be invisible after idle");
        // Key press resets
        o.interact(gone);
        let after = gone + Duration::from_millis(150);
        assert!(
            o.alpha(after) > ALPHA_VISIBLE,
            "BL2859: key press must trigger fade-in"
        );
    }

    /// BL2859: fade-in uses ease-out curve (fast start).
    #[test]
    fn bl2859_fade_in_uses_ease_out() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        // At 30% of fade duration, ease-out should be past 30% progress
        let early = t + Duration::from_millis((FADE_DURATION_MS as f64 * 0.3) as u64);
        let alpha_early = o.alpha(early);
        let linear_30 = OVERLAY_OPACITY * 0.3;
        assert!(
            alpha_early > linear_30,
            "BL2859: ease-out must be ahead of linear at 30% ({alpha_early} > {linear_30})"
        );
    }

    /// BL2859: overlay alpha never exceeds OVERLAY_OPACITY.
    #[test]
    fn bl2859_alpha_never_exceeds_max() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        for ms in 0..=500 {
            let now = t + Duration::from_millis(ms);
            assert!(
                o.alpha(now) <= OVERLAY_OPACITY + f32::EPSILON,
                "BL2859: alpha must not exceed {} at {} ms",
                OVERLAY_OPACITY,
                ms
            );
        }
    }

    /// BL2859: overlay alpha never goes below zero.
    #[test]
    fn bl2859_alpha_never_negative() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        let gone = t + IDLE_TIMEOUT + Duration::from_secs(5);
        for ms in 0..=1000 {
            let now = gone + Duration::from_millis(ms);
            assert!(
                o.alpha(now) >= 0.0,
                "BL2859: alpha must not be negative at {} ms after idle",
                ms
            );
        }
    }

    /// BL2859: re-interaction during fade-out reverses to fade-in from current level.
    #[test]
    fn bl2859_reinteract_during_fade_out_reverses() {
        let t = t0();
        let mut o = ControlsOverlay::new(t);
        o.interact(t);
        // Wait for full visibility
        let visible = t + Duration::from_millis(FADE_DURATION_MS + 50);
        assert!(o.is_visible(visible));
        // Go idle past timeout to trigger fade-out
        let past_idle = visible + IDLE_TIMEOUT + Duration::from_millis(10);
        // Query alpha to confirm fade-out has begun (implicit transition)
        let mid_alpha = o.alpha(past_idle);
        // Mid-fade: should be between 0 and max
        assert!(
            mid_alpha < OVERLAY_OPACITY,
            "should have started fading out, got {}",
            mid_alpha
        );
        // Re-interact during fade-out
        o.interact(past_idle);
        let recovered = past_idle + Duration::from_millis(FADE_DURATION_MS + 50);
        assert!(
            o.alpha(recovered) > mid_alpha,
            "BL2859: re-interaction must reverse fade-out ({} > {})",
            o.alpha(recovered),
            mid_alpha
        );
    }

    /// BL2859: scrubber layout dimensions are consistent.
    #[test]
    fn bl2859_scrubber_layout_dimensions() {
        // Three buttons: prev, play/pause, next — plus gaps
        let buttons_width = 3 * BUTTON_SIZE + 2 * BUTTON_GAP;
        // Total overlay width for a 400px container
        let container_w: u32 = 400;
        let scrubber_w = container_w.saturating_sub(buttons_width);
        assert!(scrubber_w > 0, "BL2859: scrubber must have positive width");
        assert!(scrubber_w < container_w, "BL2859: scrubber must be narrower than container");
        assert!(THUMB_SIZE > TRACK_HEIGHT, "BL2859: thumb must be larger than track");
    }
}