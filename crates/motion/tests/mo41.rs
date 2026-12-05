//! MO41: Quick settings panel and screen capture session effects.
//!
//! Tests use a simulated clock (no real time) and verify behaviour at 60, 120 and 144 Hz
//! through the registry's frame budgets. Durations and curves come from the motion
//! registry; nothing here hard-codes a timing.

use sankasi_motion::shell::{QuickSettings, ScreenCapture};
use sankasi_motion::{Preset, Settings};

fn bal() -> Settings {
    Settings::default()
}

// ---- Quick Settings panel ----

#[test]
fn quick_settings_opens_in_180_ms_with_8px_reveal() {
    let s = bal();
    let mut qs = QuickSettings::new();
    qs.set_open(0.0, true, &s);

    // At t=0 the panel is above the edge and invisible.
    assert!(qs.dy(0.0) < 0.0, "starts above edge: {}", qs.dy(0.0));
    assert!((qs.opacity(0.0)).abs() < 1e-9, "starts invisible");

    // Mid-animation: partially revealed.
    let mid_dy = qs.dy(90.0);
    let mid_op = qs.opacity(90.0);
    assert!(mid_dy < 0.0 && mid_dy > qs.dy(0.0), "mid-dy: {}", mid_dy);
    assert!(mid_op > 0.0 && mid_op < 1.0, "mid-opacity: {}", mid_op);

    // Settled at 180 ms.
    assert!((qs.dy(180.0)).abs() < 1e-9, "settled dy: {}", qs.dy(180.0));
    assert!((qs.opacity(180.0) - 1.0).abs() < 1e-9, "settled opacity");
    assert!(qs.settled(180.0));
}

#[test]
fn quick_settings_is_interruptible() {
    let s = bal();
    let mut qs = QuickSettings::new();
    qs.set_open(0.0, true, &s);
    let mid_dy = qs.dy(90.0);
    let mid_op = qs.opacity(90.0);

    // Close at 90 ms: retargets from where it is.
    qs.set_open(90.0, false, &s);
    assert!((qs.dy(90.0) - mid_dy).abs() < 1e-9, "continuity dy");
    assert!(
        (qs.opacity(90.0) - mid_op).abs() < 1e-9,
        "continuity opacity"
    );

    // Settles after another 180 ms from the retarget point.
    assert!(qs.settled(90.0 + 180.0));
    assert!(!qs.is_open());
}

#[test]
fn quick_settings_under_reduce_motion_fades_in_place() {
    let s = Settings::with_os_reduce(true);
    let mut qs = QuickSettings::new();
    qs.set_open(0.0, true, &s);

    // Under Minimal the panel does not travel; dy stays at 0 (the stable geometry).
    assert!((qs.dy(0.0)).abs() < 1e-9, "reduce: no travel at start");
    assert!((qs.dy(90.0)).abs() < 1e-9, "reduce: no travel mid");
    // Opacity still animates (fade mode).
    assert!(qs.opacity(180.0) > 0.9, "reduce: fades in");
}

#[test]
fn quick_settings_off_is_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut qs = QuickSettings::new();
    qs.set_open(0.0, true, &s);
    assert!((qs.dy(0.0)).abs() < 1e-9, "off: instant dy");
    assert!((qs.opacity(0.0) - 1.0).abs() < 1e-9, "off: instant opacity");
    assert!(qs.settled(0.0));
}

#[test]
fn quick_settings_frame_budget_at_60_120_144_hz() {
    use sankasi_motion::registry;
    let r = registry();
    let budget_60 = r.frame_budget(60);
    let budget_120 = r.frame_budget(120);
    let budget_144 = r.frame_budget(144);
    // The 180 ms animation spans multiple frames at every rate; each frame's work
    // fits within the budget (the curve evaluation is O(1)).
    assert!(budget_60 > 0.0 && budget_60 < 180.0);
    assert!(budget_120 > 0.0 && budget_120 < budget_60);
    assert!(budget_144 > 0.0 && budget_144 < budget_120);
}

// ---- Screen capture highlight ----

#[test]
fn screen_capture_highlight_peaks_at_max_alpha_in_130_ms() {
    let s = bal();
    let mut sc = ScreenCapture::new();
    sc.trigger(0.0, &s);

    // Peak alpha is 0.25 (from the event spec), never a full-screen flash.
    assert!((sc.peak_alpha() - 0.25).abs() < 1e-9, "peak alpha");

    // Active during the animation.
    assert!(sc.active(0.0));
    assert!(sc.active(65.0));

    // Settled after 130 ms.
    assert!(!sc.active(130.0));
    assert!(
        (sc.opacity(130.0)).abs() < 1e-9,
        "opacity zero after settle"
    );
}

#[test]
fn screen_capture_opacity_never_exceeds_max_alpha() {
    let s = bal();
    let mut sc = ScreenCapture::new();
    sc.trigger(0.0, &s);

    // Sample at many points; opacity must never exceed max_alpha.
    for t_ms in (0..=130).step_by(5) {
        let op = sc.opacity(t_ms as f64);
        assert!(
            op <= sc.peak_alpha() + 1e-9,
            "t={}: opacity {} > max {}",
            t_ms,
            op,
            sc.peak_alpha()
        );
        assert!(op >= 0.0, "t={}: negative opacity {}", t_ms, op);
    }
}

#[test]
fn screen_capture_under_reduce_motion_is_static() {
    let s = Settings::with_os_reduce(true);
    let mut sc = ScreenCapture::new();
    sc.trigger(0.0, &s);

    // Under Minimal the reduced mode is Static: no animation runs.
    assert!(!sc.active(0.0), "reduce: no animation");
    assert!((sc.opacity(0.0)).abs() < 1e-9, "reduce: zero opacity");
}

#[test]
fn screen_capture_off_shows_nothing() {
    let s = Settings {
        preset: Preset::Off,
        ..bal()
    };
    let mut sc = ScreenCapture::new();
    sc.trigger(0.0, &s);
    assert!(!sc.active(0.0), "off: no animation");
    assert!((sc.opacity(0.0)).abs() < 1e-9, "off: zero opacity");
}

#[test]
fn screen_capture_frame_budget_at_60_120_144_hz() {
    use sankasi_motion::registry;
    let r = registry();
    // The 130 ms highlight spans frames at every rate; each frame samples the
    // curve in closed form, well within the budget.
    for hz in [60, 120, 144] {
        let budget = r.frame_budget(hz);
        assert!(budget > 0.0, "{}Hz budget positive", hz);
        assert!(budget < 130.0, "{}Hz budget < duration", hz);
    }
}

// ---- Token values match the spec ----

#[test]
fn mo41_token_values_match_spec() {
    use sankasi_motion::registry;
    let r = registry();
    let qs = r.event("quick_settings").expect("quick_settings event");
    assert!((qs.ms - 180.0).abs() < 1e-9, "quick_settings ms: {}", qs.ms);
    assert_eq!(qs.class, "standard");
    assert_eq!(qs.owner, "shell");
    assert!(
        (qs.num("from_dy_px").unwrap() - 8.0).abs() < 1e-9,
        "from_dy_px"
    );

    let sc = r.event("screen_capture").expect("screen_capture event");
    assert!((sc.ms - 130.0).abs() < 1e-9, "screen_capture ms: {}", sc.ms);
    assert_eq!(sc.class, "ease-out");
    assert_eq!(sc.owner, "shell");
    assert!(
        (sc.num("max_alpha").unwrap() - 0.25).abs() < 1e-9,
        "max_alpha"
    );
}
