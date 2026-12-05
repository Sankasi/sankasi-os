//! MO48: QA automation and telemetry tests.
//!
//! * Conformance: every token, event duration and curve in the live registry agrees with
//!   the registry sources; a drifted value fails here.
//! * Frame-time telemetry: simulated clock at 60, 120 and 144 Hz captures frame times, missed
//!   deadlines and dropped frames; a plan within budget never misses, one over budget does.
//! * Reduce Motion / Off: every event produces Fade or Instant under Minimal, and Instant with
//!   zero duration under Off.

use sankasi_motion::qa::{check_conformance, check_reduce_motion, simulate_plan, FrameRecorder};
use sankasi_motion::{plan, registry, Preset, Settings};

// ---- conformance ------------------------------------------------------------------------------------------------

#[test]
fn mo48_conformance_no_drift() {
    let drifts = check_conformance();
    assert!(
        drifts.is_empty(),
        "motion registry has drifted from design/motion.src.json:\n{}",
        drifts
            .iter()
            .map(|d| format!(
                "  {}: {} expected={} actual={}",
                d.kind, d.name, d.expected, d.actual
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ---- frame-time telemetry at 60/120/144 Hz ---------------------------------------------------------------------

#[test]
fn mo48_frame_recorder_within_budget_never_misses_at_60hz() {
    let r = registry();
    let plan = r.plan("window.open", &Settings::default());
    let budget = r.frame_budget(60);
    let rec = simulate_plan(&plan, 60, budget * 0.9);
    assert_eq!(
        rec.missed_deadlines(),
        0,
        "within-budget work must not miss deadlines"
    );
    assert_eq!(
        rec.dropped_frames(),
        0,
        "regular presentation must not drop frames"
    );
    assert!(
        rec.frames().len() >= 2,
        "animating plan must produce multiple frames"
    );
}

#[test]
fn mo48_frame_recorder_within_budget_never_misses_at_120hz() {
    let r = registry();
    let plan = r.plan("workspace.switch", &Settings::default());
    let budget = r.frame_budget(120);
    let rec = simulate_plan(&plan, 120, budget * 0.8);
    assert_eq!(rec.missed_deadlines(), 0);
    assert_eq!(rec.dropped_frames(), 0);
    assert_eq!(rec.hz(), 120);
}

#[test]
fn mo48_frame_recorder_within_budget_never_misses_at_144hz() {
    let r = registry();
    let plan = r.plan("dock.launch", &Settings::default());
    let budget = r.frame_budget(144);
    let rec = simulate_plan(&plan, 144, budget * 0.5);
    assert_eq!(rec.missed_deadlines(), 0);
    assert_eq!(rec.dropped_frames(), 0);
    assert_eq!(rec.hz(), 144);
}

#[test]
fn mo48_frame_recorder_over_budget_misses_deadline() {
    let r = registry();
    let plan = r.plan("window.open", &Settings::default());
    let budget = r.frame_budget(60);
    // Work cost exceeds budget every frame.
    let rec = simulate_plan(&plan, 60, budget * 1.5);
    assert!(
        rec.missed_deadlines() > 0,
        "over-budget work must record missed deadlines"
    );
    for f in rec.frames() {
        assert!(
            f.missed_deadline,
            "every frame should have missed when work > budget"
        );
    }
}

#[test]
fn mo48_frame_recorder_dropped_frames_detected() {
    let mut rec = FrameRecorder::new(60);
    let interval = 1000.0 / 60.0;
    // Present frames 0, 1, then skip two intervals (drop 2), then present again.
    rec.begin_frame(0.0);
    rec.end_frame(1.0);
    rec.begin_frame(interval);
    rec.end_frame(1.0);
    rec.begin_frame(interval * 4.0); // skipped frames at 2*interval and 3*interval
    rec.end_frame(1.0);
    assert_eq!(
        rec.dropped_frames(),
        2,
        "two skipped intervals must be counted as dropped"
    );
}

#[test]
fn mo48_instant_plan_produces_one_frame() {
    let r = registry();
    // window.drag is instant (0 ms) by design.
    let plan = r.plan("window.drag", &Settings::default());
    let rec = simulate_plan(&plan, 60, 1.0);
    assert_eq!(
        rec.frames().len(),
        1,
        "instant plan must produce exactly one frame"
    );
    assert_eq!(rec.frames()[0].work_ms, 0.0);
}

// ---- Reduce Motion / Off ----------------------------------------------------------------------------------------

#[test]
fn mo48_reduce_motion_minimal_is_fade_instant_or_static_for_every_event() {
    let r = registry();
    for name in r.events.keys() {
        let drifts = check_reduce_motion(name);
        let minimal_drifts: Vec<_> = drifts
            .iter()
            .filter(|d| d.kind == "reduce-minimal-mode")
            .collect();
        assert!(
            minimal_drifts.is_empty(),
            "event {name} under Minimal must be Fade, Instant or Static, got {:?}",
            minimal_drifts.first().map(|d| &d.actual)
        );
    }
}

#[test]
fn mo48_reduce_motion_off_is_instant_or_static_zero_for_every_event() {
    let r = registry();
    for name in r.events.keys() {
        let drifts = check_reduce_motion(name);
        let off_drifts: Vec<_> = drifts.iter().filter(|d| d.kind == "reduce-off").collect();
        assert!(
            off_drifts.is_empty(),
            "event {name} under Off must be Instant or Static with 0 ms, got {:?}",
            off_drifts.first().map(|d| &d.actual)
        );
    }
}

#[test]
fn mo48_os_reduce_flag_honoured() {
    let r = registry();
    let s = Settings::with_os_reduce(true);
    assert_eq!(
        s.effective(),
        Preset::Minimal,
        "OS reduce flag must select Minimal preset"
    );
    let plan = r.plan("window.open", &s);
    assert!(
        plan.mode == sankasi_motion::Mode::Fade || plan.mode == sankasi_motion::Mode::Instant,
        "OS reduce must produce Fade or Instant, got {:?}",
        plan.mode
    );
}

// ---- FrameRecorder::budget_ms ----

#[test]
fn frame_recorder_budget_ms_matches_registry_frame_budget() {
    let r = registry();
    for hz in [60u32, 120, 144] {
        let rec = simulate_plan(&plan("window.open", &Settings::default()), hz, 1.0);
        assert!(
            (rec.budget_ms() - r.frame_budget(hz)).abs() < 1e-9,
            "budget at {hz} Hz: recorder={} registry={}",
            rec.budget_ms(),
            r.frame_budget(hz)
        );
    }
}
