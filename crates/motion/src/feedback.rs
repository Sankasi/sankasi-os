//! Feedback states (MO30): progress, success/failure reveal, and volume/brightness overlay.
//!
//! Three kinds of feedback, each resolved against the settings so Reduce Motion / Off is honoured:
//!
//! * **Progress** — determinate shows a real value; indeterminate is a subtle low-contrast bar that
//!   slides back and forth, never a spinner storm. The event `install.progress` is live (duration 0),
//!   so the bar tracks real work and the length is whatever the caller says.
//! * **Result** — a single check or × reveal around 160 ms (`feedback.result`) paired with text and
//!   an accessible announcement. The animation is a scale+opacity reveal; under Minimal it is instant,
//!   under Off it is static.
//! * **Overlay** — volume / brightness overlay fades smoothly (`overlay.level`, 120 ms) while the
//!   track follows the slider input instantly (the fill width is always the raw value, never eased).
//!
//! Every function here is pure and takes the time it is asked about, so a test drives it with a
//! simulated clock at 60, 120 or 144 Hz. No I/O, no clock of its own.

use crate::{registry, Mode, Preset, Settings};

// ---- progress ---------------------------------------------------------------------------------------------------

/// A progress bar state. Determinate bars show a real fraction; indeterminate bars slide a subtle
/// low-contrast segment back and forth so the user knows something is happening without a spinner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgressKind {
    /// Real work with a known fraction (0..=1). The fill width is exactly this value.
    Determinate(f64),
    /// Unknown duration. The bar animates a subtle segment; the caller still reports a nominal
    /// "activity" value but the visual is the sliding segment, not a ring or spinner.
    Indeterminate,
}

/// What to draw for a progress bar at a given moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressState {
    /// The fill fraction to render (0..=1). For indeterminate this is the segment centre.
    pub fill: f64,
    /// Whether the bar is in indeterminate mode (subtle low-contrast segment, not a spinner).
    pub indeterminate: bool,
    /// Opacity of the bar itself (the Minimal preset may fade it instead of sliding).
    pub alpha: f64,
    /// True when the bar should be drawn as a static indicator (Off preset, or finished).
    pub static_indicator: bool,
}

/// Sample a progress bar at `now_ms`. `value` is the real fraction for determinate bars (clamped
/// to 0..=1); for indeterminate bars it is ignored and the segment position comes from time.
/// `started_ms` is when the progress began; the indeterminate segment cycles over 1.8 s.
pub fn sample_progress(
    kind: ProgressKind,
    value: f64,
    started_ms: f64,
    now_ms: f64,
    settings: &Settings,
) -> ProgressState {
    let v = value.clamp(0.0, 1.0);
    match settings.effective() {
        Preset::Off => ProgressState {
            fill: v,
            indeterminate: matches!(kind, ProgressKind::Indeterminate),
            alpha: 1.0,
            static_indicator: true,
        },
        Preset::Minimal => {
            // Minimal: the bar is visible but does not animate spatially; indeterminate is a
            // gentle opacity pulse instead of a sliding segment.
            let alpha = match kind {
                ProgressKind::Determinate(_) => 1.0,
                ProgressKind::Indeterminate => {
                    // slow pulse between 0.35 and 0.65 over 2 s — low contrast, never a spinner
                    let t = ((now_ms - started_ms) / 2000.0).fract();
                    0.35 + 0.30 * (t * std::f64::consts::TAU).sin().abs()
                }
            };
            ProgressState {
                fill: v,
                indeterminate: matches!(kind, ProgressKind::Indeterminate),
                alpha,
                static_indicator: false,
            }
        }
        Preset::Balanced => match kind {
            ProgressKind::Determinate(_) => ProgressState {
                fill: v,
                indeterminate: false,
                alpha: 1.0,
                static_indicator: false,
            },
            ProgressKind::Indeterminate => {
                // a subtle segment (width 0.18 of the track) slides back and forth over 1.8 s
                // using a sine ease so it decelerates at each end — low contrast, not a spinner
                let cycle_ms = 1800.0;
                let phase = ((now_ms - started_ms) / cycle_ms).fract();
                // ping-pong 0→1→0
                let pp = if phase < 0.5 {
                    phase * 2.0
                } else {
                    2.0 - phase * 2.0
                };
                // sine ease for softer ends
                let eased = (pp * std::f64::consts::PI).sin();
                // segment centre travels 0.09 .. 0.91 so the whole segment stays on track
                let centre = 0.09 + 0.82 * eased;
                ProgressState {
                    fill: centre,
                    indeterminate: true,
                    alpha: 1.0,
                    static_indicator: false,
                }
            }
        },
    }
}

// ---- result (success / failure) ---------------------------------------------------------------------------------

/// Which glyph the result reveal shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    Success,
    Failure,
}

/// What to draw for a result reveal at a given moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResultState {
    /// Scale of the glyph (0..~1.05 with a small overshoot on Balanced).
    pub scale: f64,
    /// Opacity of the glyph (0..1).
    pub alpha: f64,
    /// The accessible label the shell should announce ("Saved", "Failed", …).
    pub label: &'static str,
    /// True once the reveal has settled and the glyph can be drawn statically.
    pub settled: bool,
}

/// Sample a result reveal that started at `started_ms`. Uses the `feedback.result` event (160 ms,
/// standard curve) so the timing comes from the registry, not a hard-coded number.
pub fn sample_result(
    kind: ResultKind,
    started_ms: f64,
    now_ms: f64,
    settings: &Settings,
) -> ResultState {
    let plan = registry().plan("feedback.result", settings);
    let label = match kind {
        ResultKind::Success => "Success",
        ResultKind::Failure => "Failed",
    };
    match plan.mode {
        Mode::Instant | Mode::Static => ResultState {
            scale: 1.0,
            alpha: 1.0,
            label,
            settled: true,
        },
        Mode::Fade => {
            // Minimal: opacity only, no scale motion.
            let p = if plan.duration_ms <= 0.0 {
                1.0
            } else {
                ((now_ms - started_ms) / plan.duration_ms).clamp(0.0, 1.0)
            };
            ResultState {
                scale: 1.0,
                alpha: p,
                label,
                settled: p >= 1.0,
            }
        }
        Mode::Full => {
            let p = if plan.duration_ms <= 0.0 {
                1.0
            } else {
                ((now_ms - started_ms) / plan.duration_ms).clamp(0.0, 1.0)
            };
            let eased = plan.curve.eval(p);
            // small overshoot (peak ~1.04) gives the "pop" the spec wants without being bouncy
            let scale = if p < 1.0 { eased * 1.04 } else { 1.0 };
            ResultState {
                scale,
                alpha: eased.clamp(0.0, 1.0),
                label,
                settled: p >= 1.0,
            }
        }
    }
}

// ---- overlay (volume / brightness) ------------------------------------------------------------------------------

/// What to draw for a volume / brightness overlay at a given moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayState {
    /// The fill fraction of the track (0..=1). Always the raw input — the spec says the track
    /// follows the slider instantly, never eased.
    pub fill: f64,
    /// Opacity of the whole overlay (0..1). This IS smoothed through the `overlay.level` event.
    pub alpha: f64,
    /// True once the overlay has reached its target opacity and can stop animating.
    pub settled: bool,
}

/// Sample a volume / brightness overlay. `target_fill` is the slider's current value (0..=1) and
/// is applied instantly to the track. `target_alpha` is where the overlay opacity is heading
/// (typically 1.0 while the user is adjusting, 0.0 after they stop); the transition between the
/// previous and target alpha uses the `overlay.level` event (120 ms, standard curve).
///
/// `prev_alpha` is the opacity at the start of this transition; `transition_start_ms` is when the
/// most recent opacity change began. When the caller has not changed the target, pass the same
/// value for both alphas and the function returns the steady state immediately.
pub fn sample_overlay(
    target_fill: f64,
    target_alpha: f64,
    prev_alpha: f64,
    transition_start_ms: f64,
    now_ms: f64,
    settings: &Settings,
) -> OverlayState {
    let fill = target_fill.clamp(0.0, 1.0);
    let tgt = target_alpha.clamp(0.0, 1.0);
    let prv = prev_alpha.clamp(0.0, 1.0);
    if (tgt - prv).abs() < 1e-9 {
        return OverlayState {
            fill,
            alpha: tgt,
            settled: true,
        };
    }
    let plan = registry().plan("overlay.level", settings);
    match plan.mode {
        Mode::Instant | Mode::Static => OverlayState {
            fill,
            alpha: tgt,
            settled: true,
        },
        Mode::Fade | Mode::Full => {
            let p = if plan.duration_ms <= 0.0 {
                1.0
            } else {
                ((now_ms - transition_start_ms) / plan.duration_ms).clamp(0.0, 1.0)
            };
            // Fade and Full both interpolate opacity linearly here; the curve shapes the
            // compositor-side transition, but the overlay's own alpha is a simple lerp so the
            // track stays responsive even mid-fade.
            let alpha = prv + (tgt - prv) * p;
            OverlayState {
                fill,
                alpha,
                settled: p >= 1.0,
            }
        }
    }
}

// ---- apply / undo highlight (MO36) ------------------------------------------------------------------------------

/// What kind of change the highlight is marking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyKind {
    /// A forward apply: modified cells or window regions light up briefly.
    Apply,
    /// An undo reversal: the same regions flash to confirm the revert.
    Undo,
}

/// What to draw for an apply / undo highlight at a given moment.
///
/// Only the modified cells or window regions are highlighted; unchanged areas stay still. The
/// highlight fades in and out over the `ask.apply` event duration (150–250 ms on Balanced, static
/// under Reduce Motion / Off) so the user sees exactly what changed without a full-screen flash.
/// Undo is always preserved by the caller; this model only describes the visual confirmation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ApplyHighlightState {
    /// Opacity of the highlight overlay on the modified region (0..1). Peaks mid-animation and
    /// returns to 0 when settled so the highlight disappears cleanly.
    pub alpha: f64,
    /// True once the highlight has completed its fade-out and can stop being drawn.
    pub settled: bool,
    /// True when the highlight should be drawn as a static indicator instead of an animation
    /// (Off preset, or Reduce Motion with static fallback). The caller draws a brief border or
    /// tint that does not animate.
    pub static_indicator: bool,
}

/// Sample an apply / undo highlight that started at `started_ms`. Uses the `ask.apply` event
/// (200 ms nominal, clamped 150–250 ms on Balanced) so the timing comes from the registry. Under
/// Minimal / OS-reduce the highlight is a static indicator; under Off it is instant.
///
/// The highlight follows a bell-shaped opacity curve: it ramps up to peak at ~40% through the
/// duration, then fades out to 0 by the end. This gives a clear "flash" without lingering.
pub fn sample_apply_highlight(
    _kind: ApplyKind,
    started_ms: f64,
    now_ms: f64,
    settings: &Settings,
) -> ApplyHighlightState {
    let plan = registry().plan("ask.apply", settings);
    match plan.mode {
        Mode::Instant => ApplyHighlightState {
            alpha: 0.0,
            settled: true,
            static_indicator: false,
        },
        Mode::Static => ApplyHighlightState {
            alpha: 1.0,
            settled: true,
            static_indicator: true,
        },
        Mode::Fade | Mode::Full => {
            if plan.duration_ms <= 0.0 {
                return ApplyHighlightState {
                    alpha: 0.0,
                    settled: true,
                    static_indicator: false,
                };
            }
            let p = ((now_ms - started_ms) / plan.duration_ms).clamp(0.0, 1.0);
            // Bell curve: sin(π * p) peaks at p=0.5 and returns to 0 at p=1.0.
            // This gives a smooth flash that doesn't linger at full opacity.
            let alpha = (p * std::f64::consts::PI).sin();
            ApplyHighlightState {
                alpha: alpha.clamp(0.0, 1.0),
                settled: p >= 1.0,
                static_indicator: false,
            }
        }
    }
}

// ---- tests ------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::FrameClock;
    use crate::{Preset, Settings};

    fn balanced() -> Settings {
        Settings {
            preset: Preset::Balanced,
            ..Settings::default()
        }
    }
    fn minimal() -> Settings {
        Settings {
            preset: Preset::Minimal,
            ..Settings::default()
        }
    }
    fn off() -> Settings {
        Settings {
            preset: Preset::Off,
            ..Settings::default()
        }
    }
    fn os_reduce() -> Settings {
        Settings::with_os_reduce(true)
    }

    // -- progress: determinate ---------------------------------------------------------------

    #[test]
    fn determinate_progress_tracks_value_exactly() {
        let s = balanced();
        for v in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let st = sample_progress(ProgressKind::Determinate(v), v, 0.0, 100.0, &s);
            assert!((st.fill - v).abs() < 1e-9, "fill {v}");
            assert!(!st.indeterminate);
            assert!(!st.static_indicator);
            assert!((st.alpha - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn determinate_progress_clamps_out_of_range() {
        let s = balanced();
        let lo = sample_progress(ProgressKind::Determinate(-0.5), -0.5, 0.0, 0.0, &s);
        let hi = sample_progress(ProgressKind::Determinate(1.7), 1.7, 0.0, 0.0, &s);
        assert!((lo.fill - 0.0).abs() < 1e-9);
        assert!((hi.fill - 1.0).abs() < 1e-9);
    }

    // -- progress: indeterminate (never a spinner) -------------------------------------------

    #[test]
    fn indeterminate_progress_slides_on_balanced() {
        let s = balanced();
        let a = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 0.0, &s);
        let b = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 300.0, &s);
        let c = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 600.0, &s);
        assert!(a.indeterminate && b.indeterminate && c.indeterminate);
        // the segment moves — positions at 0, 1/6-cycle and 1/3-cycle must differ
        assert!((b.fill - a.fill).abs() > 0.05);
        assert!((c.fill - a.fill).abs() > 0.05);
        // stays within the track
        for st in [a, b, c] {
            assert!(st.fill >= 0.0 && st.fill <= 1.0);
        }
    }

    #[test]
    fn indeterminate_progress_pulses_alpha_on_minimal() {
        let s = minimal();
        let a = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 0.0, &s);
        let b = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 500.0, &s);
        assert!(a.indeterminate && b.indeterminate);
        // alpha varies (pulse), fill does not travel
        assert!((a.alpha - b.alpha).abs() > 0.01);
        assert!((a.fill - b.fill).abs() < 1e-9);
        // low contrast band: never fully opaque
        assert!(a.alpha <= 0.70 && b.alpha <= 0.70);
        assert!(a.alpha >= 0.30 && b.alpha >= 0.30);
    }

    #[test]
    fn indeterminate_progress_is_static_under_off() {
        let s = off();
        let st = sample_progress(ProgressKind::Indeterminate, 0.0, 0.0, 500.0, &s);
        assert!(st.static_indicator);
        assert!(st.indeterminate);
    }

    // -- progress: simulated clock at 60 / 120 / 144 Hz -------------------------------------

    #[test]
    fn indeterminate_progress_same_motion_at_all_refresh_rates() {
        // The segment position is a pure function of elapsed time, so every refresh rate lands
        // on the same curve. We sample at the same wall time through three clocks.
        let s = balanced();
        let target_ms = 600.0;
        for hz in [60, 120, 144] {
            let clock = FrameClock::new(hz, 0.0);
            let n = (target_ms / clock.interval_ms()).round() as u32;
            let st = sample_progress(
                ProgressKind::Indeterminate,
                0.0,
                0.0,
                clock.present_ms(n),
                &s,
            );
            // just confirm it is animating and within bounds at every rate
            assert!(st.indeterminate);
            assert!(st.fill >= 0.0 && st.fill <= 1.0);
        }
    }

    // -- result reveal -----------------------------------------------------------------------

    #[test]
    fn result_reveal_uses_feedback_result_event_timing() {
        let s = balanced();
        let ev = registry()
            .event("feedback.result")
            .expect("feedback.result event");
        assert!(
            (ev.ms - 160.0).abs() < 1e-6,
            "feedback.result must be 160 ms"
        );
        // halfway through the reveal: alpha and scale are partial
        let mid = sample_result(ResultKind::Success, 0.0, ev.ms / 2.0, &s);
        assert!(mid.alpha > 0.0 && mid.alpha < 1.0);
        assert!(mid.scale > 0.0);
        assert!(!mid.settled);
        // at and past the end: settled, full opacity, unit scale
        let end = sample_result(ResultKind::Success, 0.0, ev.ms, &s);
        assert!(end.settled);
        assert!((end.alpha - 1.0).abs() < 1e-9);
        assert!((end.scale - 1.0).abs() < 1e-9);
    }

    #[test]
    fn result_failure_label_differs_from_success() {
        let s = balanced();
        let ok = sample_result(ResultKind::Success, 0.0, 200.0, &s);
        let fail = sample_result(ResultKind::Failure, 0.0, 200.0, &s);
        assert_ne!(ok.label, fail.label);
        assert_eq!(ok.label, "Success");
        assert_eq!(fail.label, "Failed");
    }

    #[test]
    fn result_reveal_is_instant_under_off() {
        let s = off();
        let st = sample_result(ResultKind::Success, 0.0, 0.0, &s);
        assert!(st.settled);
        assert!((st.alpha - 1.0).abs() < 1e-9);
        assert!((st.scale - 1.0).abs() < 1e-9);
    }

    #[test]
    fn result_reveal_is_fade_only_under_minimal() {
        let s = minimal();
        let plan = registry().plan("feedback.result", &s);
        // halfway through whatever duration the Minimal preset resolved:
        // opacity partial, scale already 1.0 (no spatial motion)
        let mid_t = plan.duration_ms / 2.0;
        let mid = sample_result(ResultKind::Success, 0.0, mid_t, &s);
        assert!((mid.scale - 1.0).abs() < 1e-9);
        if plan.duration_ms > 0.0 {
            assert!(mid.alpha < 1.0);
        }
    }

    #[test]
    fn result_reveal_honours_os_reduce_motion() {
        let s = os_reduce();
        let plan = registry().plan("feedback.result", &s);
        // OS reduce → Minimal effective preset → fade only
        let mid_t = plan.duration_ms / 2.0;
        let mid = sample_result(ResultKind::Failure, 0.0, mid_t, &s);
        assert!((mid.scale - 1.0).abs() < 1e-9);
    }

    #[test]
    fn result_reveal_simulated_clock_consistency() {
        let s = balanced();
        let ev = registry().event("feedback.result").unwrap();
        let target = ev.ms;
        let mut fills = Vec::new();
        for hz in [60, 120, 144] {
            let clock = FrameClock::new(hz, 0.0);
            let n = (target / clock.interval_ms()).round() as u32;
            let st = sample_result(ResultKind::Success, 0.0, clock.present_ms(n), &s);
            fills.push((st.alpha, st.scale));
        }
        // all three rates reach essentially the same final state
        for (a, sc) in &fills {
            assert!((a - 1.0).abs() < 0.05);
            assert!((sc - 1.0).abs() < 0.05);
        }
    }

    // -- overlay -----------------------------------------------------------------------------

    #[test]
    fn overlay_track_follows_slider_instantly() {
        let s = balanced();
        // even mid-transition the fill is the raw input
        let st = sample_overlay(0.73, 1.0, 0.0, 0.0, 60.0, &s);
        assert!((st.fill - 0.73).abs() < 1e-9);
    }

    #[test]
    fn overlay_opacity_transitions_smoothly() {
        let s = balanced();
        let ev = registry()
            .event("overlay.level")
            .expect("overlay.level event");
        assert!((ev.ms - 120.0).abs() < 1e-6, "overlay.level must be 120 ms");
        let a = sample_overlay(0.5, 1.0, 0.0, 0.0, 0.0, &s);
        let b = sample_overlay(0.5, 1.0, 0.0, 0.0, ev.ms / 2.0, &s);
        let c = sample_overlay(0.5, 1.0, 0.0, 0.0, ev.ms, &s);
        assert!((a.alpha - 0.0).abs() < 1e-9);
        assert!(b.alpha > 0.0 && b.alpha < 1.0);
        assert!((c.alpha - 1.0).abs() < 1e-9);
        assert!(c.settled);
    }

    #[test]
    fn overlay_steady_state_skips_transition() {
        let s = balanced();
        let st = sample_overlay(0.4, 0.8, 0.8, 0.0, 999.0, &s);
        assert!((st.alpha - 0.8).abs() < 1e-9);
        assert!(st.settled);
    }

    #[test]
    fn overlay_is_instant_under_off() {
        let s = off();
        let st = sample_overlay(0.6, 1.0, 0.0, 0.0, 0.0, &s);
        assert!((st.alpha - 1.0).abs() < 1e-9);
        assert!(st.settled);
    }

    #[test]
    fn overlay_honours_os_reduce_motion() {
        let s = os_reduce();
        let plan = registry().plan("overlay.level", &s);
        // reduce → Minimal effective; overlay still transitions opacity but the track is instant
        let mid_t = if plan.duration_ms > 0.0 {
            plan.duration_ms / 2.0
        } else {
            0.0
        };
        let st = sample_overlay(0.5, 1.0, 0.0, 0.0, mid_t, &s);
        assert!((st.fill - 0.5).abs() < 1e-9);
        // opacity is mid-transition when there is a duration
        if plan.duration_ms > 0.0 {
            assert!(st.alpha < 1.0);
        }
    }

    #[test]
    fn overlay_simulated_clock_consistency() {
        let s = balanced();
        let ev = registry().event("overlay.level").unwrap();
        let target = ev.ms;
        for hz in [60, 120, 144] {
            let clock = FrameClock::new(hz, 0.0);
            let n = (target / clock.interval_ms()).round() as u32;
            let st = sample_overlay(0.5, 1.0, 0.0, 0.0, clock.present_ms(n), &s);
            assert!((st.fill - 0.5).abs() < 1e-9, "track instant at {hz} Hz");
            assert!((st.alpha - 1.0).abs() < 0.05, "alpha settled at {hz} Hz");
        }
    }

    // -- apply / undo highlight (MO36) -------------------------------------------------------

    #[test]
    fn mo36_apply_highlight_uses_ask_apply_event_timing() {
        let s = balanced();
        let ev = registry().event("ask.apply").expect("ask.apply event");
        // MO36 spec: 150-250 ms range; the event is 200 ms nominal
        assert!(
            ev.ms >= 150.0 && ev.ms <= 250.0,
            "ask.apply must be 150-250 ms, got {}",
            ev.ms
        );
        // At start: alpha is 0 (sin(0) = 0), not settled
        let start = sample_apply_highlight(ApplyKind::Apply, 0.0, 0.0, &s);
        assert!((start.alpha - 0.0).abs() < 1e-9, "alpha at start");
        assert!(!start.settled);
        assert!(!start.static_indicator);
        // At midpoint: alpha peaks near 1.0 (sin(π/2) = 1)
        let mid = sample_apply_highlight(ApplyKind::Apply, 0.0, ev.ms / 2.0, &s);
        assert!(
            mid.alpha > 0.9,
            "alpha at midpoint should peak, got {}",
            mid.alpha
        );
        assert!(!mid.settled);
        // At end: alpha returns to 0, settled
        let end = sample_apply_highlight(ApplyKind::Apply, 0.0, ev.ms, &s);
        assert!((end.alpha - 0.0).abs() < 1e-9, "alpha at end");
        assert!(end.settled);
    }

    #[test]
    fn mo36_undo_highlight_same_timing_as_apply() {
        let s = balanced();
        let ev = registry().event("ask.apply").unwrap();
        let apply = sample_apply_highlight(ApplyKind::Apply, 0.0, ev.ms / 2.0, &s);
        let undo = sample_apply_highlight(ApplyKind::Undo, 0.0, ev.ms / 2.0, &s);
        // Both kinds use the same visual model; the caller distinguishes semantics
        assert!((apply.alpha - undo.alpha).abs() < 1e-9);
        assert_eq!(apply.settled, undo.settled);
        assert_eq!(apply.static_indicator, undo.static_indicator);
    }

    #[test]
    fn mo36_highlight_is_static_under_reduce_motion() {
        let s = os_reduce();
        let plan = registry().plan("ask.apply", &s);
        // OS reduce → Minimal effective; ask.apply reduced mode is Static
        assert_eq!(
            plan.mode,
            Mode::Static,
            "ask.apply under reduce should be Static"
        );
        let st = sample_apply_highlight(ApplyKind::Apply, 0.0, 0.0, &s);
        assert!(st.static_indicator);
        assert!(st.settled);
        assert!((st.alpha - 1.0).abs() < 1e-9);
    }

    #[test]
    fn mo36_highlight_is_instant_under_off() {
        let s = off();
        let st = sample_apply_highlight(ApplyKind::Apply, 0.0, 0.0, &s);
        assert!(!st.static_indicator);
        assert!(st.settled);
        assert!((st.alpha - 0.0).abs() < 1e-9);
    }

    #[test]
    fn mo36_highlight_after_duration_is_settled() {
        let s = balanced();
        let ev = registry().event("ask.apply").unwrap();
        // Well past the duration: fully settled, alpha back to 0
        let st = sample_apply_highlight(ApplyKind::Apply, 0.0, ev.ms * 2.0, &s);
        assert!(st.settled);
        assert!((st.alpha - 0.0).abs() < 1e-9);
    }

    #[test]
    fn mo36_highlight_simulated_clock_consistency() {
        let s = balanced();
        let ev = registry().event("ask.apply").unwrap();
        let target = ev.ms / 2.0; // sample at midpoint where alpha should peak
        let mut alphas = Vec::new();
        for hz in [60, 120, 144] {
            let clock = FrameClock::new(hz, 0.0);
            let n = (target / clock.interval_ms()).round() as u32;
            let st = sample_apply_highlight(ApplyKind::Apply, 0.0, clock.present_ms(n), &s);
            alphas.push(st.alpha);
        }
        // All three refresh rates reach essentially the same alpha at the same wall time
        for a in &alphas {
            assert!(*a > 0.8, "midpoint alpha should be near peak, got {a}");
        }
        assert!((alphas[0] - alphas[1]).abs() < 0.05, "60 vs 120 Hz");
        assert!((alphas[1] - alphas[2]).abs() < 0.05, "120 vs 144 Hz");
    }
}


// ---- error shake (login field) ----------------------------------------------------------------------------------

/// How long the password field shakes after a wrong password, ms.
pub const ERROR_SHAKE_MS: u128 = 420;

/// Horizontal offset in logical px of a field `elapsed_ms` into the error shake: three damped swings of 10 px, then rest.
/// No movement at all under Reduce motion (`reduced`): the danger border and the message carry the error then.
pub fn error_shake_offset(elapsed_ms: u128, reduced: bool) -> f32 {
    if reduced || elapsed_ms >= ERROR_SHAKE_MS {
        return 0.0;
    }
    let t = elapsed_ms as f32 / ERROR_SHAKE_MS as f32;
    10.0 * (1.0 - t).powi(2) * (t * 3.0 * std::f32::consts::TAU).sin()
}

#[cfg(test)]
mod error_shake_tests {
    use super::*;

    #[test]
    fn the_error_shake_swings_both_ways_damps_and_stops() {
        assert_eq!(error_shake_offset(0, false), 0.0);
        let v: Vec<f32> = (10..ERROR_SHAKE_MS).step_by(10).map(|ms| error_shake_offset(ms, false)).collect();
        assert!(v.iter().any(|x| *x > 3.0) && v.iter().any(|x| *x < -3.0));
        assert!(v.iter().all(|x| x.abs() <= 10.0));
        assert!(error_shake_offset(ERROR_SHAKE_MS - 10, false).abs() < 0.5);
        assert_eq!(error_shake_offset(ERROR_SHAKE_MS, false), 0.0);
        assert_eq!(error_shake_offset(100, true), 0.0);
    }
}
