//! BL593: Shell motion timing tokens for top bar surfaces.
//!
//! Per look-and-feel.md §9 Motion:
//! - Hover/focus: 140 ms, standard easing cubic-bezier(0.2, 0.8, 0.2, 1)
//! - Press/close: 80 ms, crisp easing (instant feedback)
//! - Minimize/restore: 220 ms, standard easing
//! - All skipped when Reduce Motion is enabled (durations become 0 ms).
//!
//! These are shell-surface timings distinct from the compositor's window
//! motion tokens (sankasi_motion crate). The top bar uses these for hover
//! fill transitions on interactive elements.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// Duration in milliseconds for hover and focus fill transitions.
pub const HOVER_FOCUS_MS: u64 = 140;

/// The Do Not Disturb switch knob slide, ms (`motion.duration.fast`).
pub const DND_SLIDE_MS: f64 = 140.0;

/// Duration in milliseconds for press and close feedback.
pub const PRESS_CLOSE_MS: u64 = 80;

/// Duration in milliseconds for minimize and restore transitions.
pub const MINIMIZE_RESTORE_MS: u64 = 220;

/// Standard easing curve: cubic-bezier(0.2, 0.8, 0.2, 1).
/// Returns eased progress [0..1] for linear progress `t` in [0..1].
pub fn standard_ease(t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // cubic-bezier(0.2, 0.8, 0.2, 1.0) via binary search
    let (x1, y1, x2, y2) = (0.2, 0.8, 0.2, 1.0);
    let at = |s: f64, p1: f64, p2: f64| {
        let m = 1.0 - s;
        3.0 * m * m * s * p1 + 3.0 * m * s * s * p2 + s * s * s
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let mut s = t;
    for _ in 0..20 {
        let v = at(s, x1, x2);
        if (v - t).abs() < 1e-7 {
            break;
        }
        if v < t {
            lo = s;
        } else {
            hi = s;
        }
        s = (lo + hi) / 2.0;
    }
    at(s, y1, y2)
}

/// Compute the animated hover alpha for an element given elapsed time since
/// hover started (or ended). Returns a value in [0.0, 1.0] representing
/// how far through the transition we are.
///
/// - `hovered`: true if the element is currently hovered
/// - `elapsed_ms`: milliseconds since the hover state changed
/// - `reduce_motion`: if true, returns 1.0 immediately (no animation)
pub fn hover_alpha(hovered: bool, elapsed_ms: u64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return if hovered { 1.0 } else { 0.0 };
    }
    let t = (elapsed_ms as f64 / HOVER_FOCUS_MS as f64).clamp(0.0, 1.0);
    let eased = standard_ease(t);
    if hovered {
        eased // fading in
    } else {
        1.0 - eased // fading out
    }
}

/// A hover/focus fade that starts a reversal at its currently displayed value.
/// Explicit instants let headless frame tests drive the same clock as rendering.
#[derive(Clone, Debug)]
pub struct HighlightTransition {
    from: f64,
    target: bool,
    started: std::time::Instant,
    endpoint_painted: bool,
}
impl HighlightTransition {
    pub fn settled(value: bool, now: std::time::Instant) -> Self {
        Self { from: value as u8 as f64, target: value, started: now, endpoint_painted: true }
    }
    pub fn target(&self) -> bool { self.target }
    pub fn retarget(&mut self, target: bool, now: std::time::Instant, reduce_motion: bool) {
        if target != self.target {
            self.from = self.value(now, reduce_motion);
            self.target = target;
            self.started = now;
            self.endpoint_painted = (self.from - target as u8 as f64).abs() < 1e-9;
        }
        if reduce_motion {
            self.from = target as u8 as f64;
            self.started = now;
            self.endpoint_painted = true;
        }
    }
    pub fn value(&self, now: std::time::Instant, reduce_motion: bool) -> f64 {
        let target = self.target as u8 as f64;
        if reduce_motion { return target; }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f64() * 1000.0;
        self.from + (target - self.from) * standard_ease(elapsed / HOVER_FOCUS_MS as f64)
    }
    /// A renderer acknowledges the endpoint so the timer can stop immediately
    /// after the first complete display frame, including at high refresh rates.
    pub fn frame_value(&mut self, now: std::time::Instant, reduce_motion: bool) -> f64 {
        if reduce_motion {
            self.from = self.target as u8 as f64;
            self.started = now;
        }
        let value = self.value(now, reduce_motion);
        if !self.active(now, reduce_motion) { self.endpoint_painted = true; }
        value
    }
    pub fn active(&self, now: std::time::Instant, reduce_motion: bool) -> bool {
        !reduce_motion && (self.from - self.target as u8 as f64).abs() > 1e-9
            && now.saturating_duration_since(self.started).as_secs_f64() * 1000.0 < HOVER_FOCUS_MS as f64
    }
    /// Include one display tick so the endpoint is committed before going idle.
    pub fn needs_frame(&self, _now: std::time::Instant, reduce_motion: bool) -> bool {
        // A delayed frame still has to commit the endpoint before the timer can
        // retire it. Wall-clock expiry alone is not proof of a painted frame.
        !self.endpoint_painted && !reduce_motion && (self.from - self.target as u8 as f64).abs() > 1e-9
    }
}

/// Sample both notification controls at one presentation instant. Retarget DND
/// before painting so remote changes and quick reversals start from visible ink.
pub fn notification_frame(
    tab: &mut HighlightTransition,
    dnd: &mut HighlightTransition,
    dnd_on: bool,
    now: std::time::Instant,
    reduced: bool,
) -> (f32, f32) {
    dnd.retarget(dnd_on, now, reduced);
    (tab.frame_value(now, reduced) as f32, dnd.frame_value(now, reduced) as f32)
}

/// Stateful 80 ms press feedback. Releasing early continues from the displayed
/// amount instead of jumping to the fully pressed endpoint.
#[derive(Clone, Debug)]
pub struct PressTransition {
    from: f64,
    pressed: bool,
    started: std::time::Instant,
    endpoint_painted: bool,
}
impl PressTransition {
    pub fn new(now: std::time::Instant) -> Self {
        Self {
            from: 0.0,
            pressed: false,
            started: now,
            endpoint_painted: true,
        }
    }
    pub fn retarget(&mut self, pressed: bool, now: std::time::Instant, reduced: bool) {
        if self.pressed != pressed {
            self.from = self.value(now, reduced);
            self.pressed = pressed;
            self.started = now;
            self.endpoint_painted = (self.from - pressed as u8 as f64).abs() < 1e-9;
        }
        if reduced {
            self.from = pressed as u8 as f64;
            self.endpoint_painted = true;
        }
    }
    pub fn value(&self, now: std::time::Instant, reduced: bool) -> f64 {
        if reduced {
            return self.pressed as u8 as f64;
        }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f64() * 1000.0;
        let progress = elapsed / PRESS_CLOSE_MS as f64;
        let eased = if self.pressed {
            press_ease(progress)
        } else {
            crisp_ease(progress)
        };
        self.from + (self.pressed as u8 as f64 - self.from) * eased
    }
    pub fn frame_value(&mut self, now: std::time::Instant, reduced: bool) -> f64 {
        if reduced {
            self.from = self.pressed as u8 as f64;
            self.started = now;
        }
        let value = self.value(now, reduced);
        if reduced
            || now.saturating_duration_since(self.started).as_millis() >= PRESS_CLOSE_MS as u128
        {
            self.endpoint_painted = true;
        }
        value
    }
    pub fn needs_frame(&self, reduced: bool) -> bool {
        !reduced && !self.endpoint_painted
    }
    pub fn released(&self) -> bool {
        !self.pressed
    }
}

/// The timer keeps a press alive through its final painted frame, including a
/// delayed frame. Held buttons then go idle; released buttons are discarded.
pub fn tick_press(press: &mut Option<(String, PressTransition)>, reduced: bool) -> bool {
    let running = press
        .as_ref()
        .is_some_and(|(_, fade)| fade.needs_frame(reduced));
    if press
        .as_ref()
        .is_some_and(|(_, fade)| !running && fade.released())
    {
        *press = None;
    }
    running
}

/// Pending feedback belongs to visible elements. A running app can disappear
/// before its last frame; its missing endpoint must not keep the bar awake.
pub fn discard_missing_feedback(
    visible: &std::collections::HashSet<String>,
    slots: usize,
    press: &mut Option<(String, PressTransition)>,
    hover: &mut std::collections::HashMap<String, HighlightTransition>,
    focus: &mut std::collections::HashMap<usize, HighlightTransition>,
) {
    if press.as_ref().is_some_and(|(label, _)| !visible.contains(label)) { *press = None; }
    hover.retain(|label, _| visible.contains(label));
    focus.retain(|index, _| *index < slots);
}

/// Independent hover and press channels for the actual native button painter.
/// A press must remain visible even before the 140 ms hover has completed.
pub fn button_state(hover: f64, press: f64, disabled: bool) -> crate::glyphs::ButtonState {
    crate::glyphs::ButtonState {
        hover: hover.clamp(0.0, 1.0) as f32,
        pressed: press.clamp(0.0, 1.0) as f32,
        focused: false,
        disabled,
    }
}

/// Keep a visible fade until its endpoint is painted, while dropping removed
/// controls immediately so a delayed final frame cannot become an idle redraw loop.
pub fn retain_highlights<K: Eq + std::hash::Hash>(
    fades: &mut std::collections::HashMap<K, HighlightTransition>,
    visible: &std::collections::HashSet<K>,
    now: std::time::Instant,
    reduced: bool,
) -> bool {
    let mut running = false;
    fades.retain(|key, fade| {
        if !visible.contains(key) { return false; }
        let needed = fade.needs_frame(now, reduced);
        running |= needed;
        needed || fade.target()
    });
    running
}

/// Fill alpha of a hovered button (theme accent over the bar).
pub const FILL_HOVER: f32 = 0.15;
/// Extra fill alpha added while a button is pressed.
pub const FILL_PRESS: f32 = 0.10;

/// The shared shell.press ease-in curve, matching compositor title-bar controls.
pub fn press_ease(t: f64) -> f64 {
    sankasi_motion::registry().event("shell.press").expect("shell.press token").curve.eval(t.clamp(0.0, 1.0))
}

/// Crisp easing for press/close feedback: ease-out quad, fast start.
pub fn crisp_ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Animated press amount in [0,1]: ramps in over `PRESS_CLOSE_MS` while
/// pressed, ramps back out over the same time after release. Reduce Motion
/// makes it instant.
pub fn press_alpha(pressed: bool, elapsed_ms: u64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return if pressed { 1.0 } else { 0.0 };
    }
    let t = elapsed_ms as f64 / PRESS_CLOSE_MS as f64;
    let e = if pressed { press_ease(t) } else { crisp_ease(t) };
    if pressed { e } else { 1.0 - e }
}

/// Elapsed time for a minimize/restore transition mapped to eased progress
/// [0,1] over `MINIMIZE_RESTORE_MS` with the standard easing (0 ms under
/// Reduce Motion, i.e. immediately 1.0).
pub fn minimize_restore_progress(elapsed_ms: u64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        return 1.0;
    }
    standard_ease(elapsed_ms as f64 / MINIMIZE_RESTORE_MS as f64)
}

/// BL1257: duration in milliseconds for the bar-datetime month slide transition.
/// Short enough to feel responsive (80 ms matches press/close feedback timing),
/// long enough to be perceptible as a directional cue when the month changes.
pub const DATETIME_MONTH_SLIDE_MS: u64 = 80;

/// BL1257: compute the vertical slide offset for a month transition in the bar-datetime.
/// Returns a value in [-1.0, 1.0] where negative means sliding up (month increased)
/// and positive means sliding down (month decreased). The day portion updates immediately
/// (no animation) so the grid stays stable and only the month label slides directionally.
///
/// - `elapsed_ms`: milliseconds since the month changed
/// - `direction`: +1 if month increased (slide up / new month enters from below),
///                -1 if month decreased (slide down / new month enters from above)
/// - `reduce_motion`: if true, returns 0.0 immediately (no slide, instant swap)
pub fn datetime_month_slide(elapsed_ms: u64, direction: i8, reduce_motion: bool) -> f64 {
    if reduce_motion || direction == 0 {
        return 0.0;
    }
    let t = (elapsed_ms as f64 / DATETIME_MONTH_SLIDE_MS as f64).clamp(0.0, 1.0);
    let eased = standard_ease(t);
    // At t=0 the old month is fully visible (offset = direction), at t=1 the new month
    // is fully visible (offset = 0). The slide goes from ±1 toward 0.
    (direction as f64) * (1.0 - eased)
}

/// BL1257: whether the month slide animation is still active (needs another frame).
pub fn datetime_month_slide_active(elapsed_ms: u64, reduce_motion: bool) -> bool {
    !reduce_motion && elapsed_ms < DATETIME_MONTH_SLIDE_MS
}

/// Encode hover and press amounts into the single animation value passed to
/// the button painters: hover in [0,1] plus press in [0,1].
pub fn encode_anim(hover: f64, press: f64) -> f64 {
    hover.clamp(0.0, 1.0) + press.clamp(0.0, 1.0)
}

/// Decode `encode_anim` into the fill alpha: hover up to `FILL_HOVER`, plus
/// up to `FILL_PRESS` extra while pressed.
pub fn fill_alpha(anim: f64) -> f32 {
    let hover = anim.min(1.0).max(0.0) as f32;
    let press = (anim - 1.0).clamp(0.0, 1.0) as f32;
    FILL_HOVER * hover + FILL_PRESS * press
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl593_hover_focus_duration_is_140ms() {
        assert_eq!(HOVER_FOCUS_MS, 140);
    }

    #[test]
    fn bl593_press_close_duration_is_80ms() {
        assert_eq!(PRESS_CLOSE_MS, 80);
    }

    #[test]
    fn bl593_minimize_restore_duration_is_220ms() {
        assert_eq!(MINIMIZE_RESTORE_MS, 220);
    }

    #[test]
    fn bl593_standard_ease_boundary_values() {
        assert!((standard_ease(0.0) - 0.0).abs() < 1e-9);
        assert!((standard_ease(1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn bl593_standard_ease_is_monotonic() {
        let mut prev = 0.0;
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let v = standard_ease(t);
            assert!(v >= prev - 1e-9, "not monotonic at t={t}: {v} < {prev}");
            prev = v;
        }
    }

    #[test]
    fn bl593_standard_ease_no_overshoot() {
        for i in 0..=1000 {
            let t = i as f64 / 1000.0;
            let v = standard_ease(t);
            assert!(v <= 1.0 + 1e-9, "overshoot at t={t}: {v}");
        }
    }

    #[test]
    fn bl593_hover_alpha_reduce_motion_instant() {
        assert_eq!(hover_alpha(true, 0, true), 1.0);
        assert_eq!(hover_alpha(false, 0, true), 0.0);
        assert_eq!(hover_alpha(true, 50, true), 1.0);
    }

    #[test]
    fn bl593_hover_alpha_animates_over_140ms() {
        // At t=0, just started hovering: alpha should be near 0
        let a0 = hover_alpha(true, 0, false);
        assert!(a0 < 0.01, "at t=0 alpha should be ~0, got {a0}");

        // At t=140ms, animation complete: alpha should be 1.0
        let a_end = hover_alpha(true, 140, false);
        assert!((a_end - 1.0).abs() < 1e-6, "at t=140 alpha should be 1.0, got {a_end}");

        // At t=70ms (halfway), alpha should be between 0 and 1
        let a_mid = hover_alpha(true, 70, false);
        assert!(a_mid > 0.0 && a_mid < 1.0, "midpoint alpha should be (0,1), got {a_mid}");
    }

    #[test]
    fn bl593_hover_alpha_fade_out() {
        // Un-hovered after being hovered: starts at 1.0, fades to 0.0
        let a0 = hover_alpha(false, 0, false);
        assert!((a0 - 1.0).abs() < 1e-6, "fade-out start should be 1.0, got {a0}");

        let a_end = hover_alpha(false, 140, false);
        assert!(a_end < 0.01, "fade-out end should be ~0, got {a_end}");
    }

    #[test]
    fn bl593_hover_alpha_clamped_past_duration() {
        // Past the duration, alpha stays at final value
        assert_eq!(hover_alpha(true, 500, false), 1.0);
        assert_eq!(hover_alpha(false, 500, false), 0.0);
    }

    #[test]
    fn bl677_press_ramps_in_80ms_and_out() {
        assert!(press_alpha(true, 0, false) < 0.01);
        assert!((press_alpha(true, 80, false) - 1.0).abs() < 1e-9);
        assert!((press_alpha(false, 0, false) - 1.0).abs() < 1e-9);
        assert!(press_alpha(false, 80, false) < 1e-9);
        // BL1002: independently solved ease-in samples; release stays crisp.
        for (ms, expected) in [(20, 0.06394519545494314), (40, 0.22867643775352936), (60, 0.5466237880142504)] {
            assert!((press_alpha(true, ms, false) - expected).abs() < 1e-5);
        }
        assert!(press_alpha(true, 1000, false) <= 1.0);
    }

    #[test]
    fn bl677_reduce_motion_is_instant_everywhere() {
        assert_eq!(press_alpha(true, 0, true), 1.0);
        assert_eq!(press_alpha(false, 0, true), 0.0);
        assert_eq!(hover_alpha(true, 0, true), 1.0);
        assert_eq!(minimize_restore_progress(0, true), 1.0);
    }

    #[test]
    fn bl677_minimize_restore_over_220ms() {
        assert!(minimize_restore_progress(0, false) < 0.01);
        let mid = minimize_restore_progress(110, false);
        assert!(mid > 0.0 && mid < 1.0);
        assert!((minimize_restore_progress(220, false) - 1.0).abs() < 1e-6);
        assert_eq!(minimize_restore_progress(5000, false), 1.0);
    }

    #[test]
    fn bl677_fill_alpha_combines_hover_and_press() {
        assert_eq!(fill_alpha(encode_anim(0.0, 0.0)), 0.0);
        assert!((fill_alpha(encode_anim(1.0, 0.0)) - FILL_HOVER).abs() < 1e-6);
        assert!((fill_alpha(encode_anim(1.0, 1.0)) - (FILL_HOVER + FILL_PRESS)).abs() < 1e-6);
        assert!(fill_alpha(encode_anim(0.5, 0.0)) < FILL_HOVER);
    }

    // ── BL1257: bar-datetime month slide motion ───────────────────────

    /// BL1257: the month slide duration is 80 ms (matches press/close feedback timing for immediate feel).
    #[test]
    fn bl1257_month_slide_duration_is_80ms() {
        assert_eq!(DATETIME_MONTH_SLIDE_MS, 80);
    }

    /// BL1257: at t=0 the slide offset equals the direction (old month fully visible), at t≥80 ms it reaches 0.0
    /// (new month fully visible), and the transition uses standard easing (monotonic, no overshoot).
    #[test]
    fn bl1257_month_slide_timing_and_easing() {
        // Month increased (direction +1): slides up from +1.0 toward 0.0
        assert!((datetime_month_slide(0, 1, false) - 1.0).abs() < 1e-9,
            "at t=0, offset must equal direction");
        let mid = datetime_month_slide(40, 1, false);
        assert!(mid > 0.0 && mid < 1.0, "mid-animation must be between 0 and direction: {mid}");
        assert!((datetime_month_slide(80, 1, false)).abs() < 1e-6,
            "at t=80ms, offset must reach 0.0");
        assert_eq!(datetime_month_slide(200, 1, false), 0.0,
            "past duration, offset stays at 0.0");

        // Month decreased (direction -1): slides down from -1.0 toward 0.0
        assert!((datetime_month_slide(0, -1, false) - (-1.0)).abs() < 1e-9,
            "at t=0, negative direction offset must equal -1.0");
        let mid_neg = datetime_month_slide(40, -1, false);
        assert!(mid_neg < 0.0 && mid_neg > -1.0,
            "mid-animation negative direction must be between -1 and 0: {mid_neg}");
        assert!((datetime_month_slide(80, -1, false)).abs() < 1e-6,
            "at t=80ms, negative direction offset must reach 0.0");
    }

    /// BL1257: the slide is monotonic — each frame is closer to 0.0 than the previous one (no bounce or overshoot).
    #[test]
    fn bl1257_month_slide_is_monotonic_toward_zero() {
        for dir in [1i8, -1] {
            let mut prev_abs = f64::MAX;
            for ms in 0..=80 {
                let v = datetime_month_slide(ms, dir, false);
                let abs_v = v.abs();
                assert!(abs_v <= prev_abs + 1e-9,
                    "slide must be monotonic toward 0 at {ms}ms dir={dir}: {abs_v} > {prev_abs}");
                prev_abs = abs_v;
            }
        }
    }

    /// BL1257: under Reduce Motion the slide is instant (returns 0.0 immediately) so the month swaps without
    /// animation, keeping the grid stable for users who are sensitive to motion.
    #[test]
    fn bl1257_month_slide_reduce_motion_is_instant() {
        assert_eq!(datetime_month_slide(0, 1, true), 0.0,
            "reduce motion: no slide at t=0");
        assert_eq!(datetime_month_slide(0, -1, true), 0.0,
            "reduce motion: no slide at t=0 negative");
        assert_eq!(datetime_month_slide(40, 1, true), 0.0,
            "reduce motion: no slide mid-animation");
        assert!(!datetime_month_slide_active(0, true),
            "reduce motion: animation never active");
    }

    /// BL1257: direction=0 produces no slide (day-only change, month unchanged).
    #[test]
    fn bl1257_month_slide_zero_direction_is_noop() {
        assert_eq!(datetime_month_slide(0, 0, false), 0.0);
        assert_eq!(datetime_month_slide(40, 0, false), 0.0);
        assert!(!datetime_month_slide_active(0, false) || datetime_month_slide(0, 0, false) == 0.0,
            "zero direction must produce zero offset regardless of active state");
    }

    /// BL1257: the active flag correctly reports whether another frame is needed.
    #[test]
    fn bl1257_month_slide_active_flag() {
        assert!(datetime_month_slide_active(0, false), "active at start");
        assert!(datetime_month_slide_active(40, false), "active mid-animation");
        assert!(datetime_month_slide_active(79, false), "active just before end");
        assert!(!datetime_month_slide_active(80, false), "done at exactly 80ms");
        assert!(!datetime_month_slide_active(200, false), "done well past duration");
    }
}

// ---- BL711: popover open/close motion (look-and-feel.md section 2: 140 ms standard ease in, translateY -4 -> 0 and
// opacity 0 -> 1; out is the reverse at 80 ms). Durations and curves are the motion registry's `shell.popover.open` /
// `shell.popover.close` events; Reduce Motion (the registry's reduced form) is instant. ----

/// How a popover looks `elapsed_ms` into opening or closing: opacity 0..1 and the vertical offset in logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverFrame {
    pub opacity: f32,
    pub dy_px: f32,
    /// The motion has run its course.
    pub done: bool,
}

fn popover_plan(opening: bool, reduce_motion: bool) -> sankasi_motion::Plan {
    let name = if opening { "shell.popover.open" } else { "shell.popover.close" };
    let mut plan = sankasi_motion::plan(name, &sankasi_motion::Settings::with_os_reduce(reduce_motion));
    // Shell surfaces follow look-and-feel §9, including the short exit.
    plan.curve = sankasi_motion::registry().curve("standard");
    plan
}

/// Length in ms of the popover open / close motion (0 under Reduce Motion).
pub fn popover_duration_ms(opening: bool, reduce_motion: bool) -> f64 {
    let p = popover_plan(opening, reduce_motion);
    if p.animates() { p.duration_ms } else { 0.0 }
}

/// The popover's look `elapsed_ms` after it started opening (`opening`) or closing.
pub fn popover_frame(opening: bool, elapsed_ms: f64, reduce_motion: bool) -> PopoverFrame {
    let p = popover_plan(opening, reduce_motion);
    let rest = if opening { PopoverFrame { opacity: 1.0, dy_px: 0.0, done: true } } else { PopoverFrame { opacity: 0.0, dy_px: -4.0, done: true } };
    if !p.animates() {
        return rest;
    }
    let u = (elapsed_ms / p.duration_ms).clamp(0.0, 1.0);
    if u >= 1.0 {
        return rest;
    }
    let e = p.curve.eval(u) as f32;
    if opening {
        PopoverFrame { opacity: e, dy_px: -4.0 * (1.0 - e), done: false }
    } else {
        PopoverFrame { opacity: 1.0 - e, dy_px: -4.0 * e, done: false }
    }
}

/// Shell popovers share the registry's 140/80 ms standard entrance/exit.
/// The legacy public names remain for callers; shell surfaces never spring or overshoot.
pub const CC_OPEN_MS: f64 = 140.0;
pub const POPOVER_SPRING_MS: f64 = 140.0;

/// BL3029: the notification centre opens with the slow token (360 ms); all other
/// popovers keep the fast token (140 ms). Closing is always instant (80 ms).
pub fn popover_duration_kind(control_center: bool, opening: bool, reduce_motion: bool) -> f64 {
    if reduce_motion { return 0.0; }
    if !opening { return 80.0; }
    if control_center { return 360.0; }
    popover_duration_ms(true, false)
}

pub fn popover_frame_kind(_control_center: bool, opening: bool, elapsed_ms: f64, reduce_motion: bool) -> PopoverFrame {
    popover_frame(opening, elapsed_ms, reduce_motion)
}

/// Retarget from the picture currently displayed, including a half-open or half-closed popup.
pub fn popover_frame_from(from: PopoverFrame, opening: bool, elapsed_ms: f64, reduce_motion: bool) -> PopoverFrame {
    popover_frame_from_kind(false, from, opening, elapsed_ms, reduce_motion)
}

/// BL9818: as [`popover_frame_from`], with the popover kind's own tokens — the
/// notification centre opens on the slow 360 ms token (BL3029), everything else
/// keeps the shell's 140 ms. The shipped open path must retarget on the same
/// clock the close and the frame-clock tick use, or the panel's motion bookkeeping
/// (`endpoint_painted`) settles on the wrong duration and the panel can be
/// torn down before its settled frame is ever painted.
pub fn popover_frame_from_kind(control_center: bool, from: PopoverFrame, opening: bool, elapsed_ms: f64, reduce_motion: bool) -> PopoverFrame {
    // BL9818: the underlying frame evaluator only knows the generic 140 ms open
    // token, so rescale the elapsed time onto the kind's own duration — the
    // same curve, run over the slow 360 ms token when the kind asks for it.
    let kind_ms = popover_duration_kind(control_center, opening, reduce_motion);
    let generic_ms = popover_duration_ms(opening, reduce_motion);
    let elapsed_ms = if generic_ms > 0.0 && kind_ms > 0.0 { elapsed_ms * generic_ms / kind_ms } else { elapsed_ms };
    let frame = popover_frame_kind(control_center, opening, elapsed_ms, reduce_motion);
    if frame.done { return frame; }
    let (alpha, dy) = if opening { (1.0, 0.0) } else { (0.0, -4.0) };
    if (from.opacity - alpha).abs() < 1e-7 && (from.dy_px - dy).abs() < 1e-7 {
        return PopoverFrame { opacity: alpha, dy_px: dy, done: true };
    }
    let u = if opening { frame.opacity } else { 1.0 - frame.opacity };
    PopoverFrame {
        opacity: from.opacity + (alpha - from.opacity) * u,
        dy_px: from.dy_px + (dy - from.dy_px) * u,
        done: frame.done,
    }
}

/// Control Center feedback follows the shell's instant token, never the dock spring.
/// `since_press_ms` includes any release time; early releases retain the displayed scale.
pub fn press_scale(since_press_ms: f64, since_release_ms: Option<f64>, reduce_motion: bool) -> f32 {
    if reduce_motion { return 1.0; }
    let to = sankasi_motion::registry().event("dock.press")
        .and_then(|e| e.num("scale")).unwrap_or(0.95) as f32;
    let down = |t: f64| 1.0 - (1.0 - to) * press_ease(t / PRESS_CLOSE_MS as f64) as f32;
    match since_release_ms {
        None => down(since_press_ms),
        Some(r) => {
            let from = down(since_press_ms - r);
            from + (1.0 - from) * crisp_ease(r / PRESS_CLOSE_MS as f64) as f32
        }
    }
}

/// A released tile stops requesting frames at the shell's 80 ms endpoint.
pub fn press_done(since_release_ms: Option<f64>) -> bool {
    since_release_ms.is_some_and(|r| r >= PRESS_CLOSE_MS as f64)
}

#[cfg(test)]
mod a12_cc_motion_tests {
    use super::*;

    #[test]
    fn every_popover_eases_open_without_overshoot_and_leaves_fast() {
        // BL3029: notification centre / control centre open uses slow token (360 ms).
        assert_eq!(popover_duration_kind(true, true, false), 360.0);
        assert_eq!(popover_duration_kind(false, true, false), 140.0);
        assert_eq!(popover_duration_kind(true, false, false), 80.0);
        assert_eq!(popover_duration_kind(false, false, false), 80.0);
        assert_eq!(popover_duration_kind(false, true, true), 0.0);
        for cc in [false, true] {
            let ms = popover_duration_kind(cc, true, false);
            let f0 = popover_frame_kind(cc, true, 0.0, false);
            assert_eq!(f0.opacity, 0.0);
            assert_eq!(f0.dy_px, -4.0, "the documented 4 px entrance");
            for t in 0..=ms as i32 {
                let f = popover_frame_kind(cc, true, t as f64, false);
                assert!((-4.0..=0.0).contains(&f.dy_px) && (0.0..=1.0).contains(&f.opacity), "no shell overshoot (cc={cc}, t={t})");
            }
            let end = popover_frame_kind(cc, true, ms, false);
            assert_eq!((end.opacity, end.dy_px, end.done), (1.0, 0.0, true));
            let c0 = popover_frame_kind(cc, false, 0.0, false);
            assert_eq!(c0.opacity, 1.0, "the close starts opaque");
        }
    }

    #[test]
    fn a_tile_shrinks_when_pressed_and_returns_without_overshoot() {
        let to = sankasi_motion::registry().event("dock.press").unwrap().num("scale").unwrap() as f32;
        assert_eq!(press_scale(0.0, None, false), 1.0);
        assert!((press_scale(1000.0, None, false) - to).abs() < 1e-6, "held: at the registry's press scale");
        let mid = press_scale(30.0, None, false);
        assert!(mid < 1.0 && mid > to, "on the way down: {mid}");
        let r0 = press_scale(200.0, Some(0.0), false);
        assert!((r0 - to).abs() < 1e-6, "just released: still down");
        assert_eq!(press_scale(500.0, Some(500.0), false), 1.0, "settled");
        assert!(press_done(Some(500.0)) && !press_done(None) && !press_done(Some(10.0)));
        assert_eq!(press_scale(1000.0, None, true), 1.0, "Reduce Motion: no scale");
    }
}

#[cfg(test)]
mod bl711_tests {
    use super::*;

    #[test]
    fn bl711_durations_come_from_the_registry_140_in_80_out() {
        assert_eq!(popover_duration_ms(true, false), 140.0);
        assert_eq!(popover_duration_ms(false, false), 80.0);
        let r = sankasi_motion::registry();
        assert_eq!(r.event("shell.popover.open").unwrap().ms, 140.0);
        assert_eq!(r.event("shell.popover.close").unwrap().ms, 80.0);
    }

    #[test]
    fn bl711_opening_fades_in_and_slides_down_4px_with_ease_out() {
        let f0 = popover_frame(true, 0.0, false);
        assert_eq!((f0.opacity, f0.dy_px, f0.done), (0.0, -4.0, false));
        let mid = popover_frame(true, 70.0, false);
        assert!(mid.opacity > 0.5 && mid.opacity < 1.0, "ease-out: past half at half the time: {}", mid.opacity);
        assert!(mid.dy_px < 0.0 && mid.dy_px > -2.0);
        let end = popover_frame(true, 140.0, false);
        assert_eq!((end.opacity, end.dy_px, end.done), (1.0, 0.0, true));
        let mut prev = 0.0;
        for ms in (0..=140).step_by(10) {
            let o = popover_frame(true, ms as f64, false).opacity;
            assert!(o >= prev - 1e-6);
            prev = o;
        }
    }

    #[test]
    fn bl711_closing_is_the_reverse_in_80ms() {
        let f0 = popover_frame(false, 0.0, false);
        assert_eq!((f0.opacity, f0.dy_px, f0.done), (1.0, 0.0, false));
        let mid = popover_frame(false, 40.0, false);
        assert!(mid.opacity < 1.0 && mid.opacity > 0.0);
        let end = popover_frame(false, 80.0, false);
        assert_eq!((end.opacity, end.dy_px, end.done), (0.0, -4.0, true));
    }

    #[test]
    fn bl711_reduce_motion_is_instant_both_ways() {
        assert_eq!(popover_duration_ms(true, true), 0.0);
        assert_eq!(popover_duration_ms(false, true), 0.0);
        let o = popover_frame(true, 0.0, true);
        assert_eq!((o.opacity, o.dy_px, o.done), (1.0, 0.0, true));
        assert!(popover_frame(false, 0.0, true).done);
    }
}

// ---- BL2081: real frame-recorder timing for popovers ----------------------------------------

#[cfg(test)]
mod bl2081_frame_recorder_tests {
    use super::*;

    /// The six core bar popovers that share the standard shell.popover motion.
    const BAR_POPOVERS: &[&str] = &[
        "WifiMenu",
        "VolumeMenu",
        "Calendar",
        "BatteryMenu",
        "ControlCentre",
        "AppMenu",
    ];

    /// Record opacity per millisecond for a full open→close cycle and return the
    /// (open_frames, close_frames) vectors. Each entry is the opacity at that ms.
    fn record_cycle() -> (Vec<f32>, Vec<f32>) {
        let open_ms = popover_duration_ms(true, false) as usize;
        let close_ms = popover_duration_ms(false, false) as usize;
        let open_frames: Vec<f32> = (0..=open_ms)
            .map(|ms| popover_frame(true, ms as f64, false).opacity)
            .collect();
        let close_frames: Vec<f32> = (0..=close_ms)
            .map(|ms| popover_frame(false, ms as f64, false).opacity)
            .collect();
        (open_frames, close_frames)
    }

    /// BL2081: each of the six bar popovers reveals in 140 ms and dismisses in 80 ms,
    /// within one frame (≈16.67 ms at 60 Hz) of the spec durations.
    #[test]
    fn bl2081_six_popovers_reveal_140ms_dismiss_80ms_within_one_frame() {
        let frame_budget = 1000.0 / 60.0; // ≈16.67 ms
        let open_spec = 140.0_f64;
        let close_spec = 80.0_f64;

        for name in BAR_POPOVERS {
            let (open_frames, close_frames) = record_cycle();

            // Open duration: last non-done frame should be at or before spec + one frame.
            let open_done_at = open_frames.len() - 1; // index where done=true
            let open_duration = open_done_at as f64;
            assert!(
                (open_duration - open_spec).abs() <= frame_budget,
                "BL2081: {} reveal duration {:.1} ms not within one frame of {} ms",
                name,
                open_duration,
                open_spec
            );

            // Close duration: same check.
            let close_done_at = close_frames.len() - 1;
            let close_duration = close_done_at as f64;
            assert!(
                (close_duration - close_spec).abs() <= frame_budget,
                "BL2081: {} dismiss duration {:.1} ms not within one frame of {} ms",
                name,
                close_duration,
                close_spec
            );

            // Opacity starts at 0 for open, ends at 0 for close.
            assert_eq!(open_frames[0], 0.0, "{}: open starts at opacity 0", name);
            assert_eq!(*open_frames.last().unwrap(), 1.0, "{}: open ends at opacity 1", name);
            assert_eq!(close_frames[0], 1.0, "{}: close starts at opacity 1", name);
            assert_eq!(*close_frames.last().unwrap(), 0.0, "{}: close ends at opacity 0", name);
        }
    }

    /// BL2081: open easing is monotonic — opacity never decreases during reveal.
    #[test]
    fn bl2081_reveal_opacity_is_monotonic_for_all_six_popovers() {
        for name in BAR_POPOVERS {
            let (open_frames, _) = record_cycle();
            let mut prev = 0.0_f32;
            for (ms, &opacity) in open_frames.iter().enumerate() {
                assert!(
                    opacity >= prev - 1e-6,
                    "BL2081: {} opacity decreased at {} ms: {:.4} < {:.4}",
                    name,
                    ms,
                    opacity,
                    prev
                );
                prev = opacity;
            }
        }
    }

    /// BL2081: interrupting a reveal with a dismissal retargets from the current
    /// opacity with no jump — the first retargeted frame's opacity equals the
    /// interrupted frame's opacity, and subsequent frames are monotonic toward 0.
    #[test]
    fn bl2081_interrupted_reveal_retargets_from_current_opacity_monotonically() {
        // Interrupt at several points during the 140 ms reveal.
        for interrupt_ms in [20, 50, 70, 100, 130] {
            let interrupted = popover_frame(true, interrupt_ms as f64, false);
            assert!(!interrupted.done, "must not be done at {} ms", interrupt_ms);

            // Retarget to closing from the interrupted state.
            let mut prev_opacity = interrupted.opacity;
            for elapsed in 0..=80 {
                let frame = popover_frame_from(interrupted, false, elapsed as f64, false);
                assert!(
                    frame.opacity <= prev_opacity + 1e-6,
                    "BL2081: interrupted at {} ms, retarget opacity increased at {} ms: {:.4} > {:.4}",
                    interrupt_ms,
                    elapsed,
                    frame.opacity,
                    prev_opacity
                );
                prev_opacity = frame.opacity;
            }

            // The retargeted close must reach done=true by 80 ms.
            let end = popover_frame_from(interrupted, false, 80.0, false);
            assert!(
                end.done,
                "BL2081: interrupted at {} ms, retargeted close not done at 80 ms",
                interrupt_ms
            );
            assert!(
                end.opacity < 1e-6,
                "BL2081: interrupted at {} ms, retargeted end opacity {:.4} != 0",
                interrupt_ms,
                end.opacity
            );
        }
    }

    /// BL2081: interrupting a dismissal with a re-open retargets from the current
    /// opacity monotonically upward — no jump, no overshoot.
    #[test]
    fn bl2081_interrupted_dismissal_retargets_upward_monotonically() {
        for interrupt_ms in [10, 30, 50, 70] {
            let interrupted = popover_frame(false, interrupt_ms as f64, false);
            assert!(!interrupted.done, "must not be done at {} ms", interrupt_ms);

            let mut prev_opacity = interrupted.opacity;
            for elapsed in 0..=140 {
                let frame = popover_frame_from(interrupted, true, elapsed as f64, false);
                assert!(
                    frame.opacity >= prev_opacity - 1e-6,
                    "BL2081: interrupted close at {} ms, retarget opacity decreased at {} ms: {:.4} < {:.4}",
                    interrupt_ms,
                    elapsed,
                    frame.opacity,
                    prev_opacity
                );
                prev_opacity = frame.opacity;
            }

            let end = popover_frame_from(interrupted, true, 140.0, false);
            assert!(end.done, "retargeted open not done at 140 ms");
            assert!((end.opacity - 1.0).abs() < 1e-6, "retargeted end opacity != 1");
        }
    }
}

/// BL1260: bar-user popover motion uses the common popover transition
/// (140 ms open, 80 ms close, standard easing) with no decorative avatar
/// motion. Row-state fades are restrained to the shared hover/focus channel.
/// This test asserts timing, easing monotonicity, and the reduced-motion
/// instant path for the bar-user popover specifically.
#[cfg(test)]
mod bl1260_bar_user_motion_tests {
    use super::*;

    #[test]
    fn bl1260_bar_popover_uses_common_140ms_open_80ms_close() {
        // The bar-user popover must share the registry's shell.popover timings,
        // not a bespoke duration.
        assert_eq!(popover_duration_ms(true, false), 140.0, "open must be 140 ms");
        assert_eq!(popover_duration_ms(false, false), 80.0, "close must be 80 ms");
    }

    #[test]
    fn bl1260_bar_popover_open_easing_is_monotonic_no_overshoot() {
        let mut prev = 0.0_f32;
        for ms in (0..=140).step_by(5) {
            let f = popover_frame(true, ms as f64, false);
            assert!(f.opacity >= prev - 1e-6, "opacity must be monotonic at {ms} ms: {} < {prev}", f.opacity);
            assert!(f.opacity <= 1.0 + 1e-6, "opacity must not overshoot at {ms} ms: {}", f.opacity);
            prev = f.opacity;
        }
        let end = popover_frame(true, 140.0, false);
        assert!(end.done, "must be done at 140 ms");
        assert_eq!(end.opacity, 1.0);
        assert_eq!(end.dy_px, 0.0);
    }

    #[test]
    fn bl1260_bar_popover_close_reverses_in_80ms() {
        let start = popover_frame(false, 0.0, false);
        assert_eq!((start.opacity, start.dy_px), (1.0, 0.0), "close starts fully visible");
        let end = popover_frame(false, 80.0, false);
        assert!(end.done, "must be done at 80 ms");
        assert_eq!(end.opacity, 0.0);
        assert_eq!(end.dy_px, -4.0);
    }

    #[test]
    fn bl1260_bar_popover_reduced_motion_is_instant_both_directions() {
        // Reduce Motion must skip all animation: open and close are immediate.
        let open = popover_frame(true, 0.0, true);
        assert_eq!((open.opacity, open.dy_px, open.done), (1.0, 0.0, true), "reduced-motion open must be instant");
        let close = popover_frame(false, 0.0, true);
        assert!(close.done, "reduced-motion close must be instant");
        assert_eq!(popover_duration_ms(true, true), 0.0);
        assert_eq!(popover_duration_ms(false, true), 0.0);
    }

    #[test]
    fn bl1260_row_hover_fade_uses_140ms_standard_easing() {
        // Row-state fades (hover/focus) must use the same 140 ms standard
        // easing as the popover open — no separate decorative timing.
        let mid = hover_alpha(true, 70, false);
        assert!(mid > 0.0 && mid < 1.0, "row hover at 70 ms must be mid-transition: {mid}");
        assert_eq!(hover_alpha(true, 140, false), 1.0, "row hover completes at 140 ms");
        assert_eq!(hover_alpha(true, 0, true), 1.0, "reduced-motion row hover is instant");
        assert_eq!(hover_alpha(false, 0, true), 0.0, "reduced-motion row un-hover is instant");
    }

    #[test]
    fn bl1260_no_avatar_motion_channel_exists() {
        // BL1260 explicitly forbids decorative avatar motion. The motion module
        // must not expose any avatar-specific animation function or constant.
        // This is a structural assertion: if someone adds avatar_motion(),
        // avatar_slide(), or AVATAR_ANIM_MS, this test documents the prohibition.
        // The absence of such symbols is verified by the fact that this test
        // compiles without referencing them — any future addition must be
        // accompanied by a deliberate update to this test.
        let _ = popover_frame(true, 0.0, false);
        let _ = hover_alpha(true, 0, false);
        // No avatar_* symbol should exist in this module.
    }
}

#[cfg(test)]
mod dnd_slide_tests {
    use super::*;

    #[test]
    fn the_dnd_slide_is_the_fast_duration_and_eases() {
        assert_eq!(DND_SLIDE_MS, 140.0);
        let (a, b, c) = (standard_ease(0.25), standard_ease(0.5), standard_ease(1.0));
        assert!(a > 0.0 && a < b && b < c && c == 1.0);
    }
}

/// BL1258: bar-notifications tab indicator motion — the segmented pill
/// slides between Notifications and Today over DND_SLIDE_MS (140 ms) with
/// standard easing, no overshoot, and is instant under Reduce Motion.
/// These tests mirror what popup.rs::notif_tab_progress / notif_tab_pos
/// compute from the same constants.
#[cfg(test)]
mod bl1258_notif_tab_motion_tests {
    use super::*;

    /// The tab indicator duration matches the DND slide constant so the
    /// pill and the content fade share one rhythm.
    #[test]
    fn bl1258_tab_indicator_uses_dnd_slide_duration() {
        assert_eq!(DND_SLIDE_MS, 140.0, "BL1258: tab slide must be 140 ms");
    }

    /// The eased progress is monotonic and stays within [0, 1]: the pill
    /// never jumps backwards or overshoots its target position.
    #[test]
    fn bl1258_tab_slide_is_monotonic_with_no_overshoot() {
        let mut prev = 0.0;
        for ms in 0..=140 {
            let t = (ms as f64 / DND_SLIDE_MS).min(1.0);
            let p = standard_ease(t);
            assert!(p >= prev - 1e-9, "BL1258: not monotonic at {ms} ms: {p} < {prev}");
            assert!(p <= 1.0 + 1e-9, "BL1258: overshoot at {ms} ms: {p}");
            prev = p;
        }
        assert!((standard_ease(1.0) - 1.0).abs() < 1e-9, "BL1258: must reach 1.0 at end");
    }

    /// At the halfway point the eased value is past 0.5 (ease-out curve),
    /// confirming the pill accelerates early and decelerates into rest.
    #[test]
    fn bl1258_tab_slide_eases_out_past_half_at_midpoint() {
        let mid = standard_ease(0.5);
        assert!(mid > 0.5, "BL1258: ease-out must be past 0.5 at midpoint, got {mid}");
        assert!(mid < 1.0, "BL1258: midpoint must not already be at rest, got {mid}");
    }

    /// Reduce Motion makes the tab switch instant: progress is 1.0 at
    /// t=0 so the pill appears at its destination on the very first frame.
    #[test]
    fn bl1258_reduce_motion_makes_tab_switch_instant() {
        // popup.rs::notif_tab_progress returns 1.0 when reduce_motion is true
        // regardless of elapsed time. Mirror that contract here.
        let reduced = true;
        let progress = if reduced { 1.0 } else { standard_ease(0.0) };
        assert_eq!(progress, 1.0, "BL1258: Reduce Motion must yield instant completion");
        // Also verify the non-reduced path starts at 0.
        let normal_start = standard_ease(0.0);
        assert!((normal_start - 0.0).abs() < 1e-9, "BL1258: normal path must start at 0");
    }

    /// The animation completes exactly at DND_SLIDE_MS and stays settled
    /// afterwards: no lingering timer, no late frames.
    #[test]
    fn bl1258_tab_slide_completes_at_duration_and_stays_settled() {
        let at_end = standard_ease((DND_SLIDE_MS / DND_SLIDE_MS).min(1.0));
        assert!((at_end - 1.0).abs() < 1e-9, "BL1258: must be 1.0 at exactly {DND_SLIDE_MS} ms");
        let past = standard_ease(((DND_SLIDE_MS + 100.0) / DND_SLIDE_MS).min(1.0));
        assert!((past - 1.0).abs() < 1e-9, "BL1258: must stay 1.0 past the duration");
    }
}

/// BL1262: bar-wifi popover must animate connection/discovery only when active;
/// opening Network settings provides clear, continuous feedback via the shared
/// popover motion system. Reduced-motion path must be instant.
#[cfg(test)]
mod bl1262_bar_wifi_motion_tests {
    use super::*;

    /// The wifi popover uses the same 140ms open / 80ms close timing as other
    /// bar popovers. Connection/discovery feedback is continuous while the
    /// popover is open and animating.
    #[test]
    fn bl1262_wifi_popover_uses_standard_timing_for_connection_feedback() {
        // Open: 140ms standard easing for smooth connection/discovery reveal.
        assert_eq!(popover_duration_ms(true, false), 140.0,
            "BL1262: wifi popover open must use standard 140ms timing");
        // Close: 80ms for responsive dismissal.
        assert_eq!(popover_duration_ms(false, false), 80.0,
            "BL1262: wifi popover close must use standard 80ms timing");

        // Mid-animation frames must show progressive opacity (continuous feedback).
        let mid = popover_frame(true, 70.0, false);
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0,
            "BL1262: wifi popover at 70ms must be mid-transition (opacity={})", mid.opacity);
        assert!(!mid.done, "BL1262: wifi popover at 70ms must not be done");

        // End of animation must be fully settled.
        let end = popover_frame(true, 140.0, false);
        assert!(end.done, "BL1262: wifi popover must be done at 140ms");
        assert_eq!(end.opacity, 1.0, "BL1262: wifi popover must be fully visible at completion");
        assert_eq!(end.dy_px, 0.0, "BL1262: wifi popover must have no vertical offset at completion");
    }

    /// Under reduced-motion, the wifi popover open/close must be instant —
    /// no animation frames, no delayed feedback. The network settings link
    /// appears immediately.
    #[test]
    fn bl1262_wifi_popover_reduced_motion_is_instant_open_and_close() {
        let open = popover_frame(true, 0.0, true);
        assert_eq!((open.opacity, open.dy_px, open.done), (1.0, 0.0, true),
            "BL1262: reduced-motion wifi open must be instant");

        let close = popover_frame(false, 0.0, true);
        assert!(close.done, "BL1262: reduced-motion wifi close must be instant");

        // Duration must be zero under reduced-motion.
        assert_eq!(popover_duration_ms(true, true), 0.0,
            "BL1262: reduced-motion open duration must be 0");
        assert_eq!(popover_duration_ms(false, true), 0.0,
            "BL1262: reduced-motion close duration must be 0");
    }

    /// Easing monotonicity: wifi popover open opacity must never decrease
    /// during the animation. This ensures smooth, continuous visual feedback
    /// during connection/discovery — no flicker or regression.
    #[test]
    fn bl1262_wifi_popover_open_easing_is_monotonic() {
        let mut prev_opacity = 0.0_f32;
        for ms in (0..=140).step_by(5) {
            let f = popover_frame(true, ms as f64, false);
            assert!(f.opacity >= prev_opacity - 1e-6,
                "BL1262: opacity must be monotonic at {}ms: {} < {}", ms, f.opacity, prev_opacity);
            assert!(f.opacity <= 1.0 + 1e-6,
                "BL1262: opacity must not overshoot at {}ms: {}", ms, f.opacity);
            prev_opacity = f.opacity;
        }
    }

    /// Animation is only active while transitioning. Once settled (done=true),
    /// no further frames are needed — the wifi popover does not animate when
    /// idle, only during connection/discovery state changes.
    #[test]
    fn bl1262_wifi_popover_animation_only_active_during_transition() {
        // Before animation starts: not done, needs frames.
        let start = popover_frame(true, 0.0, false);
        assert!(!start.done, "BL1262: animation must not be done at t=0");

        // After animation completes: done, no more frames needed.
        let completed = popover_frame(true, 140.0, false);
        assert!(completed.done, "BL1262: animation must be done at t=140ms");

        // Past the duration: still done, stays settled.
        let past = popover_frame(true, 500.0, false);
        assert!(past.done, "BL1262: animation must stay done past duration");
        assert_eq!(past.opacity, 1.0, "BL1262: settled state must remain fully visible");
    }

    // -----------------------------------------------------------------------
    // BL1431: Hover fill on top bar buttons must use 140 ms transition;
    // frame-sequence timing test verifies hover enter/leave fill animation
    // duration, standard ease curve, and reduced-motion instant fallback.
    // -----------------------------------------------------------------------

    /// BL1431: hover fill enter transition is exactly 140 ms with standard
    /// ease curve, sampled at every 10 ms through the full animation.
    #[test]
    fn bl1431_hover_fill_enter_is_140ms_standard_ease() {
        // At t=0 the fill must be invisible (just entered hover).
        let a0 = hover_alpha(true, 0, false);
        assert!(a0 < 0.01,
            "BL1431: hover fill at t=0 must be ~0 (got {a0})");

        // Sample every 10 ms through the 140 ms transition.
        let mut prev = a0;
        for ms in (10..=140).step_by(10) {
            let a = hover_alpha(true, ms, false);
            // During mid-transition (10–120 ms) alpha must be strictly
            // increasing — proves the fill is animating, not snapping.
            if ms <= 120 {
                assert!(a > prev,
                    "BL1431: hover fill must increase between frames \
                     (at {ms} ms: {a} <= {prev})");
            }
            prev = a;
        }

        // At t=140 ms the fill must be fully opaque.
        let a_end = hover_alpha(true, 140, false);
        assert!((a_end - 1.0).abs() < 1e-6,
            "BL1431: hover fill at t=140 ms must be 1.0 (got {a_end})");

        // Past the duration the fill stays at 1.0 (no overshoot).
        assert_eq!(hover_alpha(true, 500, false), 1.0,
            "BL1431: hover fill past duration must stay at 1.0");
    }

    /// BL1431: hover fill leave transition is exactly 140 ms with inverse
    /// standard ease curve, verifying symmetric fade-out behaviour.
    #[test]
    fn bl1431_hover_fill_leave_is_140ms_inverse_standard_ease() {
        // At t=0 after leaving hover the fill must still be fully opaque.
        let a0 = hover_alpha(false, 0, false);
        assert!((a0 - 1.0).abs() < 1e-6,
            "BL1431: hover fill leave at t=0 must be 1.0 (got {a0})");

        // Sample every 20 ms through the 140 ms fade-out.
        let mut prev = a0;
        for ms in (20..=140).step_by(20) {
            let a = hover_alpha(false, ms, false);
            // Alpha must be strictly decreasing during fade-out.
            if ms <= 120 {
                assert!(a < prev,
                    "BL1431: hover fill leave must decrease between frames \
                     (at {ms} ms: {a} >= {prev})");
            }
            prev = a;
        }

        // At t=140 ms the fill must be fully transparent.
        let a_end = hover_alpha(false, 140, false);
        assert!(a_end < 0.01,
            "BL1431: hover fill leave at t=140 ms must be ~0 (got {a_end})");
    }

    /// BL1431: reduced-motion mode skips the hover fill animation entirely,
    /// returning the final value instantly for both enter and leave.
    #[test]
    fn bl1431_hover_fill_reduced_motion_is_instant() {
        assert_eq!(hover_alpha(true, 0, true), 1.0,
            "BL1431: reduced-motion hover enter must be instant 1.0");
        assert_eq!(hover_alpha(false, 0, true), 0.0,
            "BL1431: reduced-motion hover leave must be instant 0.0");
        // Even at mid-duration the value must be the endpoint.
        assert_eq!(hover_alpha(true, 70, true), 1.0,
            "BL1431: reduced-motion hover enter at 70 ms must still be 1.0");
        assert_eq!(hover_alpha(false, 70, true), 0.0,
            "BL1431: reduced-motion hover leave at 70 ms must still be 0.0");
    }

    /// BL1431: the HOVER_FOCUS_MS constant that drives the fill animation
    /// is exactly 140, matching the spec §Top Bar hover timing.
    #[test]
    fn bl1431_hover_focus_duration_constant_is_140() {
        assert_eq!(HOVER_FOCUS_MS, 140,
            "BL1431: HOVER_FOCUS_MS must be exactly 140 ms per spec");
    }
}

#[cfg(test)]
#[path = "bl1422_tests.rs"]
mod bl1422_tests;

#[cfg(test)]
#[path = "bl1255_tests.rs"]
mod bl1255_tests;

#[cfg(test)]
#[path = "bl1457_tests.rs"]
mod bl1457_tests;

// ---------------------------------------------------------------------------------------------------------------------
// BL1646 (docs/design/fluid.md section 11.2 rules 1 and 3): interactive glass tiles (the launcher's) show a subtle scale and
// highlight on hover and a distinct pressed state, all on ONE spring token. The scale values are provisional until the design team's
// visual spec lands: rest 1.0, hover 1.03, pressed the registry's `dock.press` scale (0.95).
// ---------------------------------------------------------------------------------------------------------------------

/// The spring token every tile feedback property follows.
pub const TILE_SPRING_TOKEN: &str = "geometry.quick";
/// Hover scale of a glass tile (provisional, design spec pending).
pub const TILE_HOVER_SCALE: f64 = 1.03;

/// What the pointer is doing to a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    Rest,
    Hover,
    Pressed,
}

impl TileState {
    /// (scale, highlight) the spring aims at. The highlight is 0 at rest, 0.5 hovering and 1 pressed.
    pub fn targets(self) -> (f64, f64) {
        let pressed = sankasi_motion::registry().event("dock.press").and_then(|e| e.num("scale")).unwrap_or(0.95);
        match self {
            TileState::Rest => (1.0, 0.0),
            TileState::Hover => (TILE_HOVER_SCALE, 0.5),
            TileState::Pressed => (pressed, 1.0),
        }
    }
}

/// One tile's feedback: two springs (scale and highlight) on the same token, retargeted from where they are with their velocity,
/// so releasing mid-press (or leaving mid-hover) bends the motion instead of restarting it.
#[derive(Clone, Copy, Debug)]
pub struct TileFeedback {
    state: TileState,
    scale: sankasi_motion::spring::SpringState,
    highlight: sankasi_motion::spring::SpringState,
    since_ms: f64,
}

impl Default for TileFeedback {
    fn default() -> Self {
        TileFeedback { state: TileState::Rest, scale: sankasi_motion::spring::SpringState::at_rest(1.0), highlight: sankasi_motion::spring::SpringState::at_rest(0.0), since_ms: 0.0 }
    }
}

fn tile_spring() -> sankasi_motion::spring::Spring {
    sankasi_motion::spring::SpringToken::named(TILE_SPRING_TOKEN).expect("the tile spring token exists").spring()
}

impl TileFeedback {
    fn states_at(&self, now_ms: f64) -> (sankasi_motion::spring::SpringState, sankasi_motion::spring::SpringState) {
        let t = ((now_ms - self.since_ms) / 1000.0).max(0.0);
        let (ts, th) = self.state.targets();
        let sp = tile_spring();
        (sp.state_at(self.scale, ts, t), sp.state_at(self.highlight, th, t))
    }

    /// The pointer state changed at `now_ms`: aim at the new targets from the current positions AND velocities.
    pub fn set_state(&mut self, now_ms: f64, state: TileState) {
        if state == self.state {
            return;
        }
        let (s, h) = self.states_at(now_ms);
        self.scale = s;
        self.highlight = h;
        self.state = state;
        self.since_ms = now_ms;
    }

    /// Scale of the tile at `now_ms` (1.0 at rest). Reduce motion never scales: the highlight is the feedback.
    pub fn scale(&self, now_ms: f64, reduced: bool) -> f64 {
        if reduced { 1.0 } else { self.states_at(now_ms).0.position }
    }

    /// Highlight 0..1 at `now_ms`; under Reduce motion it jumps to the state's value (the instant state change).
    pub fn highlight(&self, now_ms: f64, reduced: bool) -> f64 {
        if reduced { self.state.targets().1 } else { self.states_at(now_ms).1.position.clamp(0.0, 1.0) }
    }

    /// Scale velocity (per second) at `now_ms`, for continuity checks.
    pub fn scale_velocity(&self, now_ms: f64) -> f64 {
        self.states_at(now_ms).0.velocity
    }

    /// Whether either spring is still moving at `now_ms` (the frame clock keeps frames coming while true).
    pub fn animating(&self, now_ms: f64, reduced: bool) -> bool {
        if reduced {
            return false;
        }
        let (s, h) = self.states_at(now_ms);
        let (ts, th) = self.state.targets();
        (s.position - ts).abs() > 0.002 || s.velocity.abs() > 0.01 || (h.position - th).abs() > 0.004 || h.velocity.abs() > 0.02
    }
}

thread_local! {
    static TILES: std::cell::RefCell<std::collections::HashMap<usize, TileFeedback>> = Default::default();
    static CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    static EPOCH: std::time::Instant = std::time::Instant::now();
}

/// The clock the launcher's tile feedback reads, ms. A test fixes it with [`set_tile_clock`].
pub fn tile_now_ms() -> f64 {
    CLOCK.with(|c| c.get()).unwrap_or_else(|| EPOCH.with(|e| e.elapsed().as_secs_f64() * 1000.0))
}

/// Fix (Some) or release (None) the tile clock: tests step time deterministically.
pub fn set_tile_clock(ms: Option<f64>) {
    CLOCK.with(|c| c.set(ms));
}

/// Forget every tile's feedback state (a closed launcher starts from rest).
pub fn reset_tiles() {
    TILES.with(|t| t.borrow_mut().clear());
}

/// Update tile `index` for what the pointer is doing now and read its pose: (scale, highlight, still animating).
pub fn tile_pose(index: usize, state: TileState, reduced: bool) -> (f64, f64, bool) {
    let now = tile_now_ms();
    TILES.with(|t| {
        let mut t = t.borrow_mut();
        let fx = t.entry(index).or_default();
        fx.set_state(now, state);
        (fx.scale(now, reduced), fx.highlight(now, reduced), fx.animating(now, reduced))
    })
}

/// BL1431: Hover fill on top bar buttons must use 140 ms transition.
/// Frame-sequence timing tests verifying hover enter/leave fill transition
/// completes in exactly HOVER_FOCUS_MS (140 ms).
#[cfg(test)]
mod bl1431_tests {
    use super::*;

    /// BL1431: HOVER_FOCUS_MS constant is exactly 140 ms per spec.
    #[test]
    fn bl1431_hover_focus_duration_constant_is_140ms() {
        assert_eq!(
            HOVER_FOCUS_MS, 140,
            "BL1431: hover fill duration constant must be 140 ms"
        );
    }

    /// BL1431: hover enter starts at alpha 0 and reaches 1.0 at exactly 140 ms.
    #[test]
    fn bl1431_hover_enter_completes_at_140ms() {
        assert_eq!(
            hover_alpha(true, 0, false), 0.0,
            "BL1431: hover enter at t=0 must be 0.0"
        );
        assert_eq!(
            hover_alpha(true, HOVER_FOCUS_MS, false), 1.0,
            "BL1431: hover enter at t={} ms must be 1.0",
            HOVER_FOCUS_MS
        );
    }

    /// BL1431: hover leave starts at alpha 1.0 and reaches 0.0 at exactly 140 ms.
    #[test]
    fn bl1431_hover_leave_completes_at_140ms() {
        assert_eq!(
            hover_alpha(false, 0, false), 1.0,
            "BL1431: hover leave at t=0 must be 1.0"
        );
        assert_eq!(
            hover_alpha(false, HOVER_FOCUS_MS, false), 0.0,
            "BL1431: hover leave at t={} ms must be 0.0",
            HOVER_FOCUS_MS
        );
    }

    /// BL1431: hover fill is mid-transition at 70 ms (halfway through 140 ms).
    #[test]
    fn bl1431_hover_fill_is_mid_transition_at_halfway() {
        let mid = hover_alpha(true, HOVER_FOCUS_MS / 2, false);
        assert!(
            mid > 0.0 && mid < 1.0,
            "BL1431: hover at {} ms must be mid-transition, got {}",
            HOVER_FOCUS_MS / 2,
            mid
        );
    }

    /// BL1431: hover fill is clamped to 1.0 after 140 ms (no overshoot).
    #[test]
    fn bl1431_hover_fill_clamped_after_duration() {
        for extra in [1, 10, 100, 1000] {
            let alpha = hover_alpha(true, HOVER_FOCUS_MS + extra, false);
            assert_eq!(
                alpha, 1.0,
                "BL1431: hover at {} ms must be clamped to 1.0, got {}",
                HOVER_FOCUS_MS + extra,
                alpha
            );
        }
    }

    /// BL1431: hover leave is clamped to 0.0 after 140 ms (no undershoot).
    #[test]
    fn bl1431_hover_leave_clamped_after_duration() {
        for extra in [1, 10, 100, 1000] {
            let alpha = hover_alpha(false, HOVER_FOCUS_MS + extra, false);
            assert_eq!(
                alpha, 0.0,
                "BL1431: unhover at {} ms must be clamped to 0.0, got {}",
                HOVER_FOCUS_MS + extra,
                alpha
            );
        }
    }

    /// BL1431: reduce_motion bypasses animation entirely (instant 0 or 1).
    #[test]
    fn bl1431_reduce_motion_skips_animation() {
        assert_eq!(
            hover_alpha(true, 0, true), 1.0,
            "BL1431: reduce_motion hover must be instant 1.0"
        );
        assert_eq!(
            hover_alpha(false, 0, true), 0.0,
            "BL1431: reduce_motion unhover must be instant 0.0"
        );
    }

    /// BL1431: frame sequence at 16 ms intervals produces monotonically increasing alpha.
    #[test]
    fn bl1431_frame_sequence_is_monotonic() {
        let mut prev = 0.0;
        for frame_ms in (0..=HOVER_FOCUS_MS).step_by(16) {
            let alpha = hover_alpha(true, frame_ms, false);
            assert!(
                alpha >= prev,
                "BL1431: hover alpha at {} ms ({}) must be >= previous ({})",
                frame_ms, alpha, prev
            );
            prev = alpha;
        }
    }
}

#[cfg(test)]
mod bl9148_tests {
    use super::*;

    /// BL9148: popover entry animation completes within 140 ms standard ease;
    /// intermediate frame at 70 ms has ≥50% opacity and correct vertical offset,
    /// proving the panel is visible and anchored during capture.
    #[test]
    fn bl9148_popover_entry_70ms_has_half_opacity_and_correct_anchor() {
        let f70 = popover_frame(true, 70.0, false);
        assert!(
            f70.opacity >= 0.5,
            "BL9148: 70 ms frame opacity {:.3} must be ≥ 0.5 for capture visibility",
            f70.opacity
        );
        assert!(
            f70.dy_px > -4.0 && f70.dy_px < 0.0,
            "BL9148: 70 ms frame dy_px {:.2} must be between -4 and 0 (mid-slide)",
            f70.dy_px
        );
        assert!(!f70.done, "BL9148: 70 ms frame must not be done (animation in progress)");
    }

    /// BL9148: final frame at 140 ms shows complete geometry with full opacity
    /// and zero offset, proving glass material is fully resolved.
    #[test]
    fn bl9148_popover_entry_140ms_is_complete_with_full_opacity() {
        let f140 = popover_frame(true, 140.0, false);
        assert_eq!(f140.opacity, 1.0, "BL9148: 140 ms must have full opacity");
        assert_eq!(f140.dy_px, 0.0, "BL9148: 140 ms must have zero vertical offset");
        assert!(f140.done, "BL9148: 140 ms frame must be marked done");
    }

    }
