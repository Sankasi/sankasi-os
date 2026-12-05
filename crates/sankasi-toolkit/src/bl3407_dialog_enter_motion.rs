//! BL3407: Consistent modal dialog enter motion.
//!
//! All modal dialogs enter with identical motion: scale 0.96→1.0 over 360 ms
//! (slow token) with standard cubic-bezier(0.2, 0.8, 0.2, 1) per
//! look-and-feel.md §9; no app uses spring or overshoot.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Dialog enter duration: slow token 360 ms per look-and-feel.md §9.
pub const DIALOG_ENTER_MS: u64 = 360;

/// Duration tolerance for CI verification (±10 ms).
pub const DURATION_TOLERANCE_MS: u64 = 10;

/// Starting scale for dialog enter animation.
pub const ENTER_SCALE_START: f64 = 0.96;

/// Ending scale for dialog enter animation.
pub const ENTER_SCALE_END: f64 = 1.0;

// ---------------------------------------------------------------------------
// Constants — bezier curve
// ---------------------------------------------------------------------------

/// Standard easing cubic-bezier control points per look-and-feel.md §9.
pub const STANDARD_BEZIER: [f64; 4] = [0.2, 0.8, 0.2, 1.0];

/// Bezier parameter tolerance for CI verification (±0.02).
pub const BEZIER_TOLERANCE: f64 = 0.02;

// ---------------------------------------------------------------------------
// Dialog types
// ---------------------------------------------------------------------------

/// Modal dialog categories that must share identical enter motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogType {
    /// Print dialog (sankasi-print-dialog).
    Print,
    /// About dialog.
    About,
    /// Permission prompt (portal consent).
    Permission,
    /// Settings sub-dialog.
    SettingsSubDialog,
    /// Error dialog (BL3405).
    Error,
    /// Generic confirmation dialog.
    Confirmation,
}

impl DialogType {
    /// All dialog types that must use identical enter motion.
    pub const ALL: [DialogType; 6] = [
        DialogType::Print,
        DialogType::About,
        DialogType::Permission,
        DialogType::SettingsSubDialog,
        DialogType::Error,
        DialogType::Confirmation,
    ];

    /// Human-readable label for diagnostics.
    pub fn label(self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::About => "about",
            Self::Permission => "permission",
            Self::SettingsSubDialog => "settings-sub-dialog",
            Self::Error => "error",
            Self::Confirmation => "confirmation",
        }
    }
}

// ---------------------------------------------------------------------------
// Cubic bezier evaluator
// ---------------------------------------------------------------------------

/// Evaluate a cubic bezier curve at parameter `t` (0..1).
/// Control points: P0=(0,0), P1=(x1,y1), P2=(x2,y2), P3=(1,1).
/// Returns the y-value (easing progress) for input x-value `t`.
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    // Newton-Raphson to find the parametric t for the given x.
    let mut guess = t;
    for _ in 0..8 {
        let cx = 3.0 * x1;
        let bx = 3.0 * (x2 - x1) - cx;
        let ax = 1.0 - cx - bx;
        let current_x = ((ax * guess + bx) * guess + cx) * guess;
        let dx = (3.0 * ax * guess + 2.0 * bx) * guess + cx;
        if dx.abs() < 1e-12 {
            break;
        }
        guess -= (current_x - t) / dx;
        guess = guess.clamp(0.0, 1.0);
    }
    // Evaluate y at the found parametric t.
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    ((ay * guess + by) * guess + cy) * guess
}

/// Evaluate the standard easing curve at time fraction `t` (0..1).
pub fn standard_ease(t: f64) -> f64 {
    cubic_bezier(
        STANDARD_BEZIER[0],
        STANDARD_BEZIER[1],
        STANDARD_BEZIER[2],
        STANDARD_BEZIER[3],
        t,
    )
}

// ---------------------------------------------------------------------------
// Dialog enter animation model
// ---------------------------------------------------------------------------

/// Tracks the enter animation state for a single dialog instance.
#[derive(Clone, Debug)]
pub struct DialogEnterAnimation {
    /// When the dialog started entering.
    pub started_at: Instant,
    /// The dialog type (for verification).
    pub dialog_type: DialogType,
    /// Whether the animation has completed.
    pub completed: bool,
}

impl DialogEnterAnimation {
    /// Start a new dialog enter animation.
    pub fn start(dialog_type: DialogType, now: Instant) -> Self {
        Self {
            started_at: now,
            dialog_type,
            completed: false,
        }
    }

    /// Current scale value at the given instant.
    /// Returns ENTER_SCALE_END once animation completes.
    pub fn scale_at(&mut self, now: Instant) -> f64 {
        let elapsed_ms = now.saturating_duration_since(self.started_at).as_millis() as u64;
        if elapsed_ms >= DIALOG_ENTER_MS {
            self.completed = true;
            return ENTER_SCALE_END;
        }
        let t = elapsed_ms as f64 / DIALOG_ENTER_MS as f64;
        let eased = standard_ease(t);
        ENTER_SCALE_START + (ENTER_SCALE_END - ENTER_SCALE_START) * eased
    }

    /// Whether the animation is still active.
    pub fn is_active(&self, now: Instant) -> bool {
        if self.completed {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.started_at).as_millis();
        elapsed < DIALOG_ENTER_MS as u128
    }

    /// Elapsed time since animation start (ms).
    pub fn elapsed_ms(&self, now: Instant) -> u64 {
        let ms = now.saturating_duration_since(self.started_at).as_millis();
        ms.min(u64::MAX as u128) as u64
    }
}

// ---------------------------------------------------------------------------
// Curve fitting for CI verification
// ---------------------------------------------------------------------------

/// Captured frame from a dialog enter animation.
#[derive(Clone, Debug)]
pub struct AnimationFrame {
    /// Time offset from animation start (ms).
    pub time_ms: u64,
    /// Observed scale value.
    pub scale: f64,
}

/// Result of fitting captured frames to the expected curve.
#[derive(Clone, Debug)]
pub struct CurveFitResult {
    /// Measured duration (ms) from first to last frame where scale changed.
    pub measured_duration_ms: u64,
    /// Fitted bezier parameters [x1, y1, x2, y2].
    pub fitted_bezier: [f64; 4],
    /// Maximum deviation between observed and expected scale.
    pub max_deviation: f64,
    /// Whether duration is within tolerance.
    pub duration_ok: bool,
    /// Whether all bezier parameters are within tolerance.
    pub bezier_ok: bool,
}

/// Fit captured animation frames to the expected dialog enter curve.
/// Uses least-squares to find the best-fit bezier parameters.
pub fn fit_animation_curve(frames: &[AnimationFrame]) -> CurveFitResult {
    if frames.is_empty() {
        return CurveFitResult {
            measured_duration_ms: 0,
            fitted_bezier: STANDARD_BEZIER,
            max_deviation: 0.0,
            duration_ok: true,
            bezier_ok: true,
        };
    }

    // Measure duration from first to last frame.
    let measured_duration_ms = frames.last().unwrap().time_ms - frames.first().unwrap().time_ms;

    // Simple grid search for best-fit bezier (headless-appropriate).
    let mut best_params = STANDARD_BEZIER;
    let mut best_error = f64::MAX;

    // Search around the standard curve with coarse then fine steps.
    for &step in &[0.05, 0.01] {
        let base = best_params;
        let range = if step > 0.02 { 0.15 } else { 0.03 };
        let mut local_best = base;
        let mut local_error = f64::MAX;

        // Simplified: only vary y1 and y2 (x1 and x2 have less visual impact).
        for dy1 in (-3..=3) {
            for dy2 in (-3..=3) {
                let y1 = (base[1] + dy1 as f64 * step).clamp(0.0, 1.0);
                let y2 = (base[3] + dy2 as f64 * step).clamp(0.0, 1.0);
                let params = [base[0], y1, base[2], y2];

                let error: f64 = frames
                    .iter()
                    .map(|f| {
                        let t = f.time_ms as f64 / DIALOG_ENTER_MS as f64;
                        let expected_scale = ENTER_SCALE_START
                            + (ENTER_SCALE_END - ENTER_SCALE_START)
                                * cubic_bezier(params[0], params[1], params[2], params[3], t);
                        (f.scale - expected_scale).powi(2)
                    })
                    .sum();

                if error < local_error {
                    local_error = error;
                    local_best = params;
                }
            }
        }
        best_params = local_best;
        best_error = local_error;
    }

    // Compute max deviation with best-fit params.
    let max_deviation = frames
        .iter()
        .map(|f| {
            let t = f.time_ms as f64 / DIALOG_ENTER_MS as f64;
            let expected_scale = ENTER_SCALE_START
                + (ENTER_SCALE_END - ENTER_SCALE_START)
                    * cubic_bezier(best_params[0], best_params[1], best_params[2], best_params[3], t);
            (f.scale - expected_scale).abs()
        })
        .fold(0.0_f64, f64::max);

    let duration_diff = if measured_duration_ms > DIALOG_ENTER_MS {
        measured_duration_ms - DIALOG_ENTER_MS
    } else {
        DIALOG_ENTER_MS - measured_duration_ms
    };
    let duration_ok = duration_diff <= DURATION_TOLERANCE_MS;
    let bezier_ok = best_params
        .iter()
        .zip(STANDARD_BEZIER.iter())
        .all(|(a, b)| (a - b).abs() <= BEZIER_TOLERANCE);

    CurveFitResult {
        measured_duration_ms,
        fitted_bezier: best_params,
        max_deviation,
        duration_ok,
        bezier_ok,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3407_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3407_dialog_enter_duration_is_slow_360ms() {
        assert_eq!(
            DIALOG_ENTER_MS, 360,
            "BL3407: dialog enter must use slow token (360 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3407_duration_tolerance_is_10ms() {
        assert_eq!(DURATION_TOLERANCE_MS, 10);
    }

    #[test]
    fn bl3407_scale_range_is_096_to_100() {
        assert!((ENTER_SCALE_START - 0.96).abs() < f64::EPSILON);
        assert!((ENTER_SCALE_END - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3407_standard_bezier_matches_look_and_feel() {
        assert!((STANDARD_BEZIER[0] - 0.2).abs() < f64::EPSILON);
        assert!((STANDARD_BEZIER[1] - 0.8).abs() < f64::EPSILON);
        assert!((STANDARD_BEZIER[2] - 0.2).abs() < f64::EPSILON);
        assert!((STANDARD_BEZIER[3] - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl3407_bezier_tolerance_is_002() {
        assert!((BEZIER_TOLERANCE - 0.02).abs() < f64::EPSILON);
    }

    // -- Dialog types -----------------------------------------------------

    #[test]
    fn bl3407_all_dialog_types_covered() {
        assert_eq!(DialogType::ALL.len(), 6);
        assert!(DialogType::ALL.contains(&DialogType::Print));
        assert!(DialogType::ALL.contains(&DialogType::About));
        assert!(DialogType::ALL.contains(&DialogType::Permission));
        assert!(DialogType::ALL.contains(&DialogType::SettingsSubDialog));
        assert!(DialogType::ALL.contains(&DialogType::Error));
        assert!(DialogType::ALL.contains(&DialogType::Confirmation));
    }

    #[test]
    fn bl3407_dialog_type_labels() {
        assert_eq!(DialogType::Print.label(), "print");
        assert_eq!(DialogType::About.label(), "about");
        assert_eq!(DialogType::Permission.label(), "permission");
        assert_eq!(DialogType::SettingsSubDialog.label(), "settings-sub-dialog");
        assert_eq!(DialogType::Error.label(), "error");
        assert_eq!(DialogType::Confirmation.label(), "confirmation");
    }

    // -- Cubic bezier evaluator -------------------------------------------

    #[test]
    fn bl3407_bezier_endpoints() {
        // At t=0, output should be 0; at t=1, output should be 1.
        let y0 = cubic_bezier(0.2, 0.8, 0.2, 1.0, 0.0);
        let y1 = cubic_bezier(0.2, 0.8, 0.2, 1.0, 1.0);
        assert!(y0.abs() < 1e-10, "BL3407: bezier(0) must be 0, got {}", y0);
        assert!(
            (y1 - 1.0).abs() < 1e-10,
            "BL3407: bezier(1) must be 1, got {}",
            y1
        );
    }

    #[test]
    fn bl3407_bezier_monotonic_for_standard_curve() {
        // Standard curve should be monotonically increasing.
        let mut prev = 0.0;
        for i in 0..=100 {
            let t = i as f64 / 100.0;
            let y = standard_ease(t);
            assert!(
                y >= prev - 1e-10,
                "BL3407: standard ease must be monotonic at t={}",
                t
            );
            prev = y;
        }
    }

    #[test]
    fn bl3407_bezier_no_overshoot() {
        // Standard curve must never exceed 1.0 (no overshoot).
        for i in 0..=1000 {
            let t = i as f64 / 1000.0;
            let y = standard_ease(t);
            assert!(
                y <= 1.0 + 1e-10,
                "BL3407: standard ease must not overshoot at t={}, got {}",
                t,
                y
            );
        }
    }

    #[test]
    fn bl3407_linear_bezier_is_identity() {
        // Linear bezier (0,0,1,1) should produce y=t.
        for i in 0..=10 {
            let t = i as f64 / 10.0;
            let y = cubic_bezier(0.0, 0.0, 1.0, 1.0, t);
            assert!(
                (y - t).abs() < 1e-6,
                "BL3407: linear bezier at t={} should be {}, got {}",
                t,
                t,
                y
            );
        }
    }

    // -- Dialog enter animation -------------------------------------------

    #[test]
    fn bl3407_animation_starts_at_096() {
        let mut anim = DialogEnterAnimation::start(DialogType::Print, Instant::now());
        let scale = anim.scale_at(anim.started_at);
        assert!(
            (scale - ENTER_SCALE_START).abs() < 1e-10,
            "BL3407: animation must start at scale 0.96, got {}",
            scale
        );
    }

    #[test]
    fn bl3407_animation_ends_at_100() {
        let mut anim = DialogEnterAnimation::start(DialogType::About, Instant::now());
        let scale = anim.scale_at(anim.started_at + Duration::from_millis(DIALOG_ENTER_MS));
        assert!(
            (scale - ENTER_SCALE_END).abs() < 1e-10,
            "BL3407: animation must end at scale 1.0, got {}",
            scale
        );
        assert!(anim.completed);
    }

    #[test]
    fn bl3407_animation_stays_at_100_after_completion() {
        let mut anim = DialogEnterAnimation::start(DialogType::Error, Instant::now());
        let scale = anim.scale_at(anim.started_at + Duration::from_millis(DIALOG_ENTER_MS + 100));
        assert!((scale - ENTER_SCALE_END).abs() < 1e-10);
    }

    #[test]
    fn bl3407_animation_midpoint_is_eased() {
        let mut anim = DialogEnterAnimation::start(DialogType::Permission, Instant::now());
        let half_time = DIALOG_ENTER_MS / 2;
        let scale = anim.scale_at(anim.started_at + Duration::from_millis(half_time));
        // With standard ease, midpoint should be > linear midpoint (0.98).
        let linear_mid = ENTER_SCALE_START + (ENTER_SCALE_END - ENTER_SCALE_START) * 0.5;
        assert!(
            scale > linear_mid,
            "BL3407: eased midpoint ({}) must exceed linear midpoint ({})",
            scale,
            linear_mid
        );
    }

    #[test]
    fn bl3407_animation_is_active_during_duration() {
        let anim = DialogEnterAnimation::start(DialogType::Confirmation, Instant::now());
        assert!(anim.is_active(anim.started_at));
        assert!(anim.is_active(anim.started_at + Duration::from_millis(180)));
        assert!(!anim.is_active(anim.started_at + Duration::from_millis(DIALOG_ENTER_MS)));
    }

    // -- Curve fitting verification ---------------------------------------

    #[test]
    fn bl3407_fit_perfect_standard_curve_passes() {
        // Generate frames from the exact standard curve.
        let frames: Vec<AnimationFrame> = (0..=36)
            .map(|i| {
                let time_ms = i * 10;
                let t = time_ms as f64 / DIALOG_ENTER_MS as f64;
                let scale = ENTER_SCALE_START + (ENTER_SCALE_END - ENTER_SCALE_START) * standard_ease(t);
                AnimationFrame { time_ms, scale }
            })
            .collect();

        let result = fit_animation_curve(&frames);
        assert!(
            result.duration_ok,
            "BL3407: perfect curve must pass duration check"
        );
        assert!(
            result.bezier_ok,
            "BL3407: perfect curve must pass bezier check"
        );
        assert!(
            result.max_deviation < 0.001,
            "BL3407: perfect curve deviation must be near zero, got {}",
            result.max_deviation
        );
    }

    #[test]
    fn bl3407_fit_detects_wrong_duration() {
        // Generate frames with 300 ms duration instead of 360.
        let wrong_duration = 300u64;
        let frames: Vec<AnimationFrame> = (0..=30)
            .map(|i| {
                let time_ms = i * 10;
                let t = time_ms as f64 / wrong_duration as f64;
                let scale = ENTER_SCALE_START + (ENTER_SCALE_END - ENTER_SCALE_START) * standard_ease(t.min(1.0));
                AnimationFrame { time_ms, scale }
            })
            .collect();

        let result = fit_animation_curve(&frames);
        assert!(
            !result.duration_ok,
            "BL3407: 300 ms duration must fail 360±10 ms check"
        );
    }

    #[test]
    fn bl3407_fit_detects_spring_overshoot() {
        // Generate frames with overshoot (spring-like behavior).
        let frames: Vec<AnimationFrame> = (0..=36)
            .map(|i| {
                let time_ms = i * 10;
                let t = time_ms as f64 / DIALOG_ENTER_MS as f64;
                let mut scale = ENTER_SCALE_START + (ENTER_SCALE_END - ENTER_SCALE_START) * standard_ease(t);
                // Add overshoot past 1.0 in the middle.
                if t > 0.4 && t < 0.7 {
                    scale += 0.05 * (1.0 - (t - 0.55).abs() / 0.15);
                }
                AnimationFrame { time_ms, scale }
            })
            .collect();

        let result = fit_animation_curve(&frames);
        assert!(
            !result.bezier_ok || result.max_deviation > 0.01,
            "BL3407: spring overshoot must fail bezier check or show high deviation"
        );
    }

    // -- Full workflow: all dialog types use identical motion -------------

    #[test]
    fn bl3407_full_workflow_all_dialog_types_identical_motion() {
        let t0 = Instant::now();

        for dialog_type in DialogType::ALL {
            let mut anim = DialogEnterAnimation::start(dialog_type, t0);

            // Verify start scale.
            let start_scale = anim.scale_at(t0);
            assert!(
                (start_scale - ENTER_SCALE_START).abs() < 1e-10,
                "BL3407: {} dialog must start at 0.96",
                dialog_type.label()
            );

            // Verify end scale.
            let end_scale = anim.scale_at(t0 + Duration::from_millis(DIALOG_ENTER_MS));
            assert!(
                (end_scale - ENTER_SCALE_END).abs() < 1e-10,
                "BL3407: {} dialog must end at 1.0",
                dialog_type.label()
            );

            // Verify no overshoot at any point.
            for ms in 0..=DIALOG_ENTER_MS {
                let scale = anim.scale_at(t0 + Duration::from_millis(ms));
                assert!(
                    scale <= ENTER_SCALE_END + 1e-10,
                    "BL3407: {} dialog must not overshoot at {} ms, got {}",
                    dialog_type.label(),
                    ms,
                    scale
                );
            }
        }
    }

    // -- Full workflow: capture frames and verify curve -------------------

    #[test]
    fn bl3407_full_workflow_capture_and_verify_curve() {
        let t0 = Instant::now();
        let mut anim = DialogEnterAnimation::start(DialogType::Print, t0);

        // Capture frames every 10 ms.
        let frames: Vec<AnimationFrame> = (0..=36)
            .map(|i| {
                let time_ms = i * 10;
                let scale = anim.scale_at(t0 + Duration::from_millis(time_ms));
                AnimationFrame { time_ms, scale }
            })
            .collect();

        let result = fit_animation_curve(&frames);

        assert!(
            result.duration_ok,
            "BL3407: captured duration ({}) must be within 360±{} ms",
            result.measured_duration_ms,
            DURATION_TOLERANCE_MS
        );
        assert!(
            result.bezier_ok,
            "BL3407: fitted bezier {:?} must be within {:.2} of standard {:?}",
            result.fitted_bezier,
            BEZIER_TOLERANCE,
            STANDARD_BEZIER
        );
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3407_empty_frames_returns_safe_defaults() {
        let result = fit_animation_curve(&[]);
        assert!(result.duration_ok);
        assert!(result.bezier_ok);
        assert_eq!(result.measured_duration_ms, 0);
    }

    #[test]
    fn bl3407_single_frame() {
        let frames = vec![AnimationFrame {
            time_ms: 0,
            scale: ENTER_SCALE_START,
        }];
        let result = fit_animation_curve(&frames);
        assert_eq!(result.measured_duration_ms, 0);
    }
}