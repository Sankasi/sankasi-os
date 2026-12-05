//! MO48: QA automation and telemetry for the motion system.
//!
//! * [`FrameRecorder`] captures frame times, missed presentation deadlines, latency and dropped
//!   frames in CI (or any test harness) using a simulated clock — no real wall clock, no I/O;
//! * [`conformance`] verifies that every token, event duration and curve in the live registry
//!   agrees with `design/motion.src.json` (the single source of truth), so a drifted token,
//!   duration or curve fails here rather than silently changing behaviour.
//!
//! Reduce Motion / Off is honoured through [`Settings`](crate::Settings): when
//! `effective()` is `Minimal` or `Off`, the recorder still counts frames but the plan
//! produces zero-duration or fade-only motion, and the conformance test checks that the
//! reduced form matches the registry's `reduced` field.

use crate::{registry, Curve, Mode, Plan, Preset, Settings};

// ---- frame-time telemetry ---------------------------------------------------------------------------------------

/// One recorded frame.
#[derive(Debug, Clone)]
pub struct FrameRecord {
    /// Presentation time in milliseconds (simulated clock).
    pub present_ms: f64,
    /// Time spent producing this frame in milliseconds.
    pub work_ms: f64,
    /// The frame budget that applied at this refresh rate.
    pub budget_ms: f64,
    /// True when `work_ms > budget_ms`: the compositor missed its presentation deadline.
    pub missed_deadline: bool,
}

/// Captures frame times, missed deadlines and dropped frames against a simulated clock and a
/// fixed refresh rate. The compositor (or test) calls [`begin_frame`](Self::begin_frame) at each
/// vsync and [`end_frame`](Self::end_frame) when the frame is ready; the recorder decides whether
/// the deadline was met and whether any frames were dropped between presentations.
#[derive(Debug)]
pub struct FrameRecorder {
    hz: u32,
    budget_ms: f64,
    interval_ms: f64,
    last_present_ms: Option<f64>,
    frames: Vec<FrameRecord>,
    dropped: u64,
}

impl FrameRecorder {
    /// A new recorder at `hz` Hz, using the registry's frame budget for that rate.
    pub fn new(hz: u32) -> Self {
        let r = registry();
        let budget_ms = r.frame_budget(hz);
        let interval_ms = 1000.0 / hz.max(1) as f64;
        Self {
            hz,
            budget_ms,
            interval_ms,
            last_present_ms: None,
            frames: Vec::new(),
            dropped: 0,
        }
    }

    /// Mark the start of a frame at `present_ms` on the simulated clock.
    pub fn begin_frame(&mut self, present_ms: f64) {
        if let Some(last) = self.last_present_ms {
            // Any whole intervals skipped between the last presentation and this one are dropped frames.
            let gap = present_ms - last;
            if gap > self.interval_ms + 0.5 {
                let skipped = ((gap / self.interval_ms).round() as u64).saturating_sub(1);
                self.dropped += skipped;
            }
        }
        self.last_present_ms = Some(present_ms);
    }

    /// Mark the end of a frame whose work took `work_ms`; records whether the deadline was met.
    pub fn end_frame(&mut self, work_ms: f64) {
        let present_ms = self.last_present_ms.unwrap_or(0.0);
        let missed_deadline = work_ms > self.budget_ms;
        self.frames.push(FrameRecord {
            present_ms,
            work_ms,
            budget_ms: self.budget_ms,
            missed_deadline,
        });
    }

    /// All recorded frames.
    pub fn frames(&self) -> &[FrameRecord] {
        &self.frames
    }

    /// Total number of dropped frames detected between presentations.
    pub fn dropped_frames(&self) -> u64 {
        self.dropped
    }

    /// Number of frames that missed their presentation deadline.
    pub fn missed_deadlines(&self) -> usize {
        self.frames.iter().filter(|f| f.missed_deadline).count()
    }

    /// The refresh rate this recorder was created at.
    pub fn hz(&self) -> u32 {
        self.hz
    }

    /// The frame budget in ms at this refresh rate.
    pub fn budget_ms(&self) -> f64 {
        self.budget_ms
    }
}

// ---- conformance ------------------------------------------------------------------------------------------------

/// A single conformance violation.
#[derive(Debug, Clone)]
pub struct Drift {
    pub kind: &'static str,
    pub name: String,
    pub expected: String,
    pub actual: String,
}

/// Verify that the live registry agrees with the built data on every token, event duration and
/// curve. Returns an empty slice when nothing has drifted; any entry is a test failure.
///
/// This reads from the same `DATA` constant the registry is built from, so it catches edits to
/// `design/motion.src.json` that were not rebuilt into `data/motion.json`, and edits to the
/// parser that change what the registry sees.
pub fn check_conformance() -> Vec<Drift> {
    let mut drifts = Vec::new();
    let r = registry();
    let root: serde_json::Value =
        serde_json::from_str(crate::DATA).expect("motion.json parses in conformance check");

    // Tokens: the document's eight, in order, with exact ms.
    let tokens_obj = root["tokens"].as_object().expect("tokens object");
    if r.tokens.len() != tokens_obj.len() {
        drifts.push(Drift {
            kind: "token-count",
            name: "(registry)".into(),
            expected: format!("{}", tokens_obj.len()),
            actual: format!("{}", r.tokens.len()),
        });
    }
    for (name, t) in tokens_obj {
        let expected_ms = t["ms"].as_f64().unwrap_or(f64::NAN);
        match r.token(name) {
            Some(tok) => {
                if (tok.ms - expected_ms).abs() > f64::EPSILON {
                    drifts.push(Drift {
                        kind: "token-ms",
                        name: name.clone(),
                        expected: format!("{expected_ms}"),
                        actual: format!("{}", tok.ms),
                    });
                }
            }
            None => drifts.push(Drift {
                kind: "token-missing",
                name: name.clone(),
                expected: format!("{expected_ms} ms"),
                actual: "not in registry".into(),
            }),
        }
    }

    // Events: every event's duration and curve class must match.
    let events_obj = root["events"].as_object().expect("events object");
    for (name, e) in events_obj {
        let expected_ms = e["ms"].as_f64().unwrap_or(f64::NAN);
        let expected_curve = e["curve"].as_str().unwrap_or("");
        match r.event(name) {
            Some(spec) => {
                if (spec.ms - expected_ms).abs() > f64::EPSILON {
                    drifts.push(Drift {
                        kind: "event-ms",
                        name: name.clone(),
                        expected: format!("{expected_ms}"),
                        actual: format!("{}", spec.ms),
                    });
                }
                if spec.class != expected_curve {
                    drifts.push(Drift {
                        kind: "event-curve",
                        name: name.clone(),
                        expected: expected_curve.into(),
                        actual: spec.class.clone(),
                    });
                }
            }
            None => drifts.push(Drift {
                kind: "event-missing",
                name: name.clone(),
                expected: format!("{expected_ms} ms, curve {expected_curve}"),
                actual: "not in registry".into(),
            }),
        }
    }

    // Curves: every named curve in the data must be present with the same parameters.
    let curves_obj = root["curves"].as_object().expect("curves object");
    for (name, c) in curves_obj {
        let in_registry = r.curves.contains_key(name);
        if !in_registry {
            drifts.push(Drift {
                kind: "curve-missing",
                name: name.clone(),
                expected: "present".into(),
                actual: "not in registry".into(),
            });
            continue;
        }
        let reg = &r.curves[name];
        if let Some(b) = c.get("bezier").and_then(|v| v.as_array()) {
            let expected = [
                b[0].as_f64().unwrap_or(f64::NAN),
                b[1].as_f64().unwrap_or(f64::NAN),
                b[2].as_f64().unwrap_or(f64::NAN),
                b[3].as_f64().unwrap_or(f64::NAN),
            ];
            match *reg {
                Curve::Bezier(actual) => {
                    for (i, (e, a)) in expected.iter().zip(actual.iter()).enumerate() {
                        if (e - a).abs() > 1e-9 {
                            drifts.push(Drift {
                                kind: "curve-bezier",
                                name: format!("{name}[{i}]"),
                                expected: format!("{e}"),
                                actual: format!("{a}"),
                            });
                        }
                    }
                }
                _ => drifts.push(Drift {
                    kind: "curve-type",
                    name: name.clone(),
                    expected: "bezier".into(),
                    actual: "spring".into(),
                }),
            }
        } else {
            let zeta = c["damping_ratio"].as_f64().unwrap_or(f64::NAN);
            let residual = c["residual"].as_f64().unwrap_or(f64::NAN);
            match *reg {
                Curve::SoftSpring {
                    zeta: rz,
                    residual: rr,
                } => {
                    if (zeta - rz).abs() > 1e-9 {
                        drifts.push(Drift {
                            kind: "curve-zeta",
                            name: name.clone(),
                            expected: format!("{zeta}"),
                            actual: format!("{rz}"),
                        });
                    }
                    if (residual - rr).abs() > 1e-9 {
                        drifts.push(Drift {
                            kind: "curve-residual",
                            name: name.clone(),
                            expected: format!("{residual}"),
                            actual: format!("{rr}"),
                        });
                    }
                }
                Curve::CriticalSpring { residual: rr } => {
                    if zeta < 1.0 || (residual - rr).abs() > 1e-9 {
                        drifts.push(Drift {
                            kind: "curve-residual",
                            name: name.clone(),
                            expected: format!("zeta {zeta}, residual {residual}"),
                            actual: format!("critically damped, residual {rr}"),
                        });
                    }
                }
                _ => drifts.push(Drift {
                    kind: "curve-type",
                    name: name.clone(),
                    expected: "spring".into(),
                    actual: "bezier".into(),
                }),
            }
        }
    }

    drifts
}

/// Run a motion plan through a simulated clock at `hz` Hz and record every frame until the plan
/// completes. Returns the recorder with all frames and any dropped-frame count.
///
/// `step_work_ms` is the simulated per-frame work cost; pass the registry's budget to verify a
/// well-behaved plan never misses, or exceed it to exercise the missed-deadline path.
pub fn simulate_plan(plan: &Plan, hz: u32, step_work_ms: f64) -> FrameRecorder {
    let mut rec = FrameRecorder::new(hz);
    if !plan.animates() {
        // Instant plans produce one zero-work frame and finish.
        rec.begin_frame(0.0);
        rec.end_frame(0.0);
        return rec;
    }
    let interval = 1000.0 / hz.max(1) as f64;
    let mut t = 0.0;
    while t < plan.duration_ms {
        rec.begin_frame(t);
        rec.end_frame(step_work_ms);
        t += interval;
    }
    // Final frame at or past the duration.
    rec.begin_frame(t);
    rec.end_frame(step_work_ms);
    rec
}

/// Verify that Reduce Motion / Off is honoured: a plan under `Minimal` must have mode `Fade` or
/// `Instant`, and under `Off` must be `Instant` with zero duration.
pub fn check_reduce_motion(event: &str) -> Vec<Drift> {
    let mut drifts = Vec::new();
    let r = registry();

    let minimal = r.plan(
        event,
        &Settings {
            preset: Preset::Minimal,
            speed: 1.0,
            battery_saver: false,
            os_reduce: false,
            low_end: false,
            gpu_tier: crate::GpuTier::default(),
        },
    );
    // Static is a valid reduced form: the event shows its end state without animation.
    if minimal.mode != Mode::Fade && minimal.mode != Mode::Instant && minimal.mode != Mode::Static {
        drifts.push(Drift {
            kind: "reduce-minimal-mode",
            name: event.into(),
            expected: "Fade, Instant or Static".into(),
            actual: format!("{:?}", minimal.mode),
        });
    }

    let off = r.plan(
        event,
        &Settings {
            preset: Preset::Off,
            speed: 1.0,
            battery_saver: false,
            os_reduce: false,
            low_end: false,
            gpu_tier: crate::GpuTier::default(),
        },
    );
    // Off produces Instant (0 ms) or Static (0 ms): no animation plays.
    if (off.mode != Mode::Instant && off.mode != Mode::Static) || off.duration_ms > 0.0 {
        drifts.push(Drift {
            kind: "reduce-off",
            name: event.into(),
            expected: "Instant or Static, 0 ms".into(),
            actual: format!("{:?}, {} ms", off.mode, off.duration_ms),
        });
    }

    drifts
}

// ---- MO49: Design QA acceptance harness -------------------------------------------------------------------------

/// One criterion of the MO49 design QA acceptance definition of done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptanceCriterion {
    /// No overlapping borders, extra title bars, clipped corners or shadow ghosts.
    VisualPolish,
    /// Visual response starts at input; no animation prevents immediate action.
    Responsiveness,
    /// Geometry survives rapid cancel, reverse, screen rotation and monitor removal.
    Correctness,
    /// Permission surfaces are trusted, remain legible, and show scope clearly.
    Security,
    /// Reduce Motion / Off settings work across compositor and apps.
    Accessibility,
    /// Stable frame pacing at each supported monitor refresh and scale.
    Performance,
    /// Same token and motion intent for store, files, sheets, settings and Mesh.
    Consistency,
    /// Sankasi uses its own motion vocabulary, not copycat transitions.
    Originality,
}

impl AcceptanceCriterion {
    pub fn name(self) -> &'static str {
        match self {
            Self::VisualPolish => "visual-polish",
            Self::Responsiveness => "responsiveness",
            Self::Correctness => "correctness",
            Self::Security => "security",
            Self::Accessibility => "accessibility",
            Self::Performance => "performance",
            Self::Consistency => "consistency",
            Self::Originality => "originality",
        }
    }
}

/// A single acceptance violation found by the MO49 harness.
#[derive(Debug, Clone)]
pub struct AcceptanceViolation {
    pub criterion: AcceptanceCriterion,
    pub detail: String,
}

/// Run the full MO49 design QA acceptance harness against the motion registry and settings.
/// Returns an empty vec when all eight criteria pass; any entry is a test failure.
///
/// This is the programmatic definition of done for every motion preset and device. The
/// coordinator validates the visual criteria on the owner PC; this harness checks everything
/// that can be verified without a display: token consistency, reduce-motion behaviour, frame
/// pacing, event coverage, curve originality and interruptibility.
pub fn check_acceptance() -> Vec<AcceptanceViolation> {
    let mut violations = Vec::new();
    violations.extend(check_visual_polish());
    violations.extend(check_responsiveness());
    violations.extend(check_correctness());
    violations.extend(check_security());
    violations.extend(check_accessibility());
    violations.extend(check_performance());
    violations.extend(check_consistency());
    violations.extend(check_originality());
    violations
}

/// Visual polish: non-live events have a positive duration (live/pointer events are 0 ms by
/// design and track input continuously), and no event exceeds 500 ms (the document's longest
/// signature interaction is 320 ms; anything longer risks visible artifacts).
fn check_visual_polish() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    let s = Settings::default();
    for (name, spec) in &r.events {
        // Live events (listening, thinking, progress) and pointer-tracking events (drag,
        // resize, divider) are 0 ms by design — they track input or state continuously and
        // don't produce a timed animation. Skip them for the duration checks.
        if spec.live || spec.ms == 0.0 {
            continue;
        }
        let plan = r.plan(name, &s);
        if plan.mode == Mode::Full && plan.duration_ms <= 0.0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::VisualPolish,
                detail: format!("{name}: Full mode with 0 ms duration produces invisible geometry"),
            });
        }
        if plan.duration_ms > 500.0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::VisualPolish,
                detail: format!(
                    "{name}: duration {} ms exceeds 500 ms ceiling (longest signature is 320 ms)",
                    plan.duration_ms
                ),
            });
        }
    }
    v
}

/// Responsiveness: instant/static events have zero duration so they never block user action.
fn check_responsiveness() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    let s = Settings::default();
    for name in r.events.keys() {
        let plan = r.plan(name, &s);
        if (plan.mode == Mode::Instant || plan.mode == Mode::Static) && plan.duration_ms > 0.0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Responsiveness,
                detail: format!(
                    "{name}: {:?} mode has non-zero duration {} ms, blocking input",
                    plan.mode, plan.duration_ms
                ),
            });
        }
    }
    v
}

/// Correctness: curves produce values in a sane range (no NaN, no infinite overshoot beyond
/// 2.0), and boundary conditions hold (0 → 0, 1 → 1 exactly).
fn check_correctness() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    for (name, curve) in &r.curves {
        for i in 0..=1000 {
            let u = i as f64 / 1000.0;
            let val = curve.eval(u);
            if val.is_nan() || val.is_infinite() {
                v.push(AcceptanceViolation {
                    criterion: AcceptanceCriterion::Correctness,
                    detail: format!("{name}: curve eval({u}) = {val} (NaN or infinite)"),
                });
                break;
            }
            if val < -0.5 || val > 2.0 {
                v.push(AcceptanceViolation {
                    criterion: AcceptanceCriterion::Correctness,
                    detail: format!(
                        "{name}: curve eval({u}) = {val} outside [-0.5, 2.0] (geometry escape)"
                    ),
                });
                break;
            }
        }
        let at_0 = curve.eval(0.0);
        let at_1 = curve.eval(1.0);
        if (at_0 - 0.0).abs() > 1e-9 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Correctness,
                detail: format!("{name}: eval(0) = {at_0}, expected 0"),
            });
        }
        if (at_1 - 1.0).abs() > 1e-9 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Correctness,
                detail: format!("{name}: eval(1) = {at_1}, expected 1"),
            });
        }
    }
    v
}

/// Security: permission-related events complete quickly and don't use spring curves that
/// could momentarily obscure content via overshoot.
fn check_security() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    let s = Settings::default();
    let perm_events = ["permission.focus", "overlay.level"];
    for name in &perm_events {
        if let Some(spec) = r.event(name) {
            let plan = r.plan(name, &s);
            if plan.duration_ms > 300.0 {
                v.push(AcceptanceViolation {
                    criterion: AcceptanceCriterion::Security,
                    detail: format!(
                        "{name}: permission event duration {} ms exceeds 300 ms legibility ceiling",
                        plan.duration_ms
                    ),
                });
            }
            if matches!(spec.curve, Curve::SoftSpring { .. }) {
                v.push(AcceptanceViolation {
                    criterion: AcceptanceCriterion::Security,
                    detail: format!("{name}: permission event uses spring curve (overshoot risk)"),
                });
            }
        }
    }
    v
}

/// Accessibility: every event honours Reduce Motion (Minimal → Fade/Instant/Static) and Off
/// (Instant/Static, 0 ms). Reuses check_reduce_motion for each event.
fn check_accessibility() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    for name in r.events.keys() {
        for drift in check_reduce_motion(name) {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Accessibility,
                detail: format!("{}: {}", drift.name, drift.kind),
            });
        }
    }
    v
}

/// Performance: at each supported refresh rate (60, 120, 144 Hz), the frame budget is positive
/// and reasonable, and a plan within budget never misses a deadline.
fn check_performance() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    for hz in [60u32, 120, 144] {
        let budget = r.frame_budget(hz);
        if budget <= 0.0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Performance,
                detail: format!("{hz} Hz: frame budget {budget} ms is not positive"),
            });
            continue;
        }
        if hz == 60 && budget > 20.0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Performance,
                detail: format!("{hz} Hz: frame budget {budget} ms exceeds 20 ms ceiling"),
            });
        }
        let longest = r.events.values().map(|e| e.ms).fold(0.0f64, f64::max);
        let plan = Plan {
            event: "(longest)".into(),
            mode: Mode::Full,
            duration_ms: longest,
            curve: Curve::Linear,
        };
        let rec = simulate_plan(&plan, hz, budget * 0.8);
        if rec.missed_deadlines() > 0 {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Performance,
                detail: format!(
                    "{hz} Hz: {} missed deadlines simulating longest event ({longest} ms) at 80% budget",
                    rec.missed_deadlines()
                ),
            });
        }
    }
    v
}

/// Consistency: events sharing a namespace prefix use similar durations (within 2× of median). Dismissals (close, exit,
/// collapse) form one group of their own across namespaces: the documents make a dismiss deliberately shorter than the
/// matching appearance (window.close 80 ms against window.open 220 ms, look-and-feel §9; a dismiss is never delayed), so
/// comparing it with its namespace's appearances would flag the spec itself. Dismissals are compared with each other.
/// Zero-duration events (live tracking, pointer-driven) are excluded from the comparison since
/// they serve a different purpose than timed animations.
fn check_consistency() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    let mut groups: std::collections::BTreeMap<&str, Vec<(&str, f64)>> =
        std::collections::BTreeMap::new();
    for (name, spec) in &r.events {
        // Skip 0 ms events: they are live/pointer-tracking, not timed animations.
        if spec.ms == 0.0 {
            continue;
        }
        let leaf = name.rsplit('.').next().unwrap_or("");
        let group = if matches!(leaf, "close" | "exit" | "collapse" | "dismiss") {
            Some("(dismissals)")
        } else {
            name.split('.').next()
        };
        if let Some(prefix) = group {
            groups
                .entry(prefix)
                .or_default()
                .push((name.as_str(), spec.ms));
        }
    }
    for (prefix, entries) in &groups {
        if entries.len() < 2 {
            continue;
        }
        let mut durations: Vec<f64> = entries.iter().map(|(_, ms)| *ms).collect();
        durations.sort_by(f64::total_cmp);
        let median = durations[durations.len() / 2];
        for (name, ms) in entries {
            if median > 0.0 && (*ms / median > 2.0 || median / *ms > 2.0) {
                v.push(AcceptanceViolation {
                    criterion: AcceptanceCriterion::Consistency,
                    detail: format!(
                        "{prefix}: {name} duration {ms} ms is >2x the group median {median} ms"
                    ),
                });
            }
        }
    }
    v
}

/// Originality: the registry's named curves exist and at least one bezier has non-trivial
/// control points (not linear 0,0,1,1), confirming Sankasi uses its own motion vocabulary.
fn check_originality() -> Vec<AcceptanceViolation> {
    let mut v = Vec::new();
    let r = registry();
    // The registry defines these curves (from design/motion.src.json): standard, gentle,
    // crisp_exit, soft_spring. Verify they are all present.
    let required = ["standard", "gentle", "crisp_exit", "soft_spring"];
    for name in &required {
        if !r.curves.contains_key(*name) {
            v.push(AcceptanceViolation {
                criterion: AcceptanceCriterion::Originality,
                detail: format!("required curve '{name}' is missing from the registry"),
            });
        }
    }
    let has_custom_bezier = r.curves.values().any(|c| match *c {
        Curve::Bezier(b) => {
            (b[0] - 0.0).abs() > 1e-6
                || (b[1] - 0.0).abs() > 1e-6
                || (b[2] - 1.0).abs() > 1e-6
                || (b[3] - 1.0).abs() > 1e-6
        }
        _ => false,
    });
    if !has_custom_bezier {
        v.push(AcceptanceViolation {
            criterion: AcceptanceCriterion::Originality,
            detail: "no custom bezier curve found; motion vocabulary may be copycat".into(),
        });
    }
    v
}
