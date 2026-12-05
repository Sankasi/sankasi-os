// Copyright (c) Sankasi. All rights reserved.
//! Unit tests for uncovered pub fns, structs, enums, constants and error paths.
use sankasi_motion::dock::*;
use sankasi_motion::feedback::*;
use sankasi_motion::qa::*;
use sankasi_motion::shell::*;
use sankasi_motion::transition::*;
use sankasi_motion::*;

// --- lib.rs: Curve ---

#[test]
fn curve_linear_eval_is_identity() {
    let c = Curve::Linear;
    assert!((c.eval(0.0) - 0.0).abs() < 1e-9);
    assert!((c.eval(0.5) - 0.5).abs() < 1e-9);
    assert!((c.eval(1.0) - 1.0).abs() < 1e-9);
}

#[test]
fn curve_bezier_endpoints_are_zero_and_one() {
    let c = Curve::Bezier([0.4, 0.0, 0.2, 1.0]);
    assert!((c.eval(0.0)).abs() < 1e-9);
    assert!((c.eval(1.0) - 1.0).abs() < 1e-9);
}

#[test]
fn curve_soft_spring_overshoots() {
    let c = Curve::SoftSpring {
        zeta: 0.7,
        residual: 0.005,
    };
    assert!(c.overshoots());
    assert!(c.peak() > 1.0);
}

#[test]
fn curve_linear_does_not_overshoot() {
    assert!(!Curve::Linear.overshoots());
    assert!((Curve::Linear.peak() - 1.0).abs() < 1e-9);
}

#[test]
fn curve_eval_clamps_below_zero_and_above_one() {
    let c = Curve::Bezier([0.4, 0.0, 0.2, 1.0]);
    assert!((c.eval(-1.0)).abs() < 1e-9);
    assert!((c.eval(2.0) - 1.0).abs() < 1e-9);
}

// --- lib.rs: Preset ---

#[test]
fn preset_parse_valid_strings() {
    assert_eq!(Preset::parse("balanced"), Some(Preset::Balanced));
    assert_eq!(Preset::parse("default"), Some(Preset::Balanced));
    assert_eq!(Preset::parse("full"), Some(Preset::Balanced));
    assert_eq!(Preset::parse("minimal"), Some(Preset::Minimal));
    assert_eq!(Preset::parse("reduced"), Some(Preset::Minimal));
    assert_eq!(Preset::parse("reduce"), Some(Preset::Minimal));
    assert_eq!(Preset::parse("off"), Some(Preset::Off));
    assert_eq!(Preset::parse("none"), Some(Preset::Off));
}

#[test]
fn preset_parse_invalid_returns_none() {
    assert_eq!(Preset::parse("unknown"), None);
    assert_eq!(Preset::parse(""), None);
}

#[test]
fn preset_parse_is_case_insensitive_and_trims() {
    assert_eq!(Preset::parse("  Balanced  "), Some(Preset::Balanced));
    assert_eq!(Preset::parse("MINIMAL"), Some(Preset::Minimal));
    assert_eq!(Preset::parse("Off"), Some(Preset::Off));
}

#[test]
fn preset_name_round_trips() {
    assert_eq!(Preset::Balanced.name(), "balanced");
    assert_eq!(Preset::Minimal.name(), "minimal");
    assert_eq!(Preset::Off.name(), "off");
}

// --- lib.rs: GpuTier ---

#[test]
fn gpu_tier_variants_are_distinct() {
    assert_ne!(GpuTier::Discrete, GpuTier::Integrated);
    assert_ne!(GpuTier::Integrated, GpuTier::None);
    assert_ne!(GpuTier::Discrete, GpuTier::None);
}

#[test]
fn gpu_tier_default_is_discrete() {
    assert_eq!(GpuTier::default(), GpuTier::Discrete);
}

#[test]
fn detect_gpu_tier_returns_a_valid_variant() {
    let tier = detect_gpu_tier();
    // Must be one of the three variants; no panic
    assert!(tier == GpuTier::Discrete || tier == GpuTier::Integrated || tier == GpuTier::None);
}

// --- lib.rs: Settings ---

#[test]
fn settings_default_has_balanced_preset() {
    let s = Settings::default();
    assert_eq!(s.preset, Preset::Balanced);
    assert!((s.speed - 1.0).abs() < 1e-9);
    assert!(!s.os_reduce);
    assert!(!s.battery_saver);
    assert!(!s.low_end);
    assert_eq!(s.gpu_tier, GpuTier::Discrete);
}

#[test]
fn settings_with_os_reduce_sets_flag() {
    let s = Settings::with_os_reduce(true);
    assert!(s.os_reduce);
    assert_eq!(s.preset, Preset::Balanced);
}

#[test]
fn settings_effective_off_wins_over_everything() {
    let s = Settings {
        preset: Preset::Off,
        os_reduce: true,
        battery_saver: true,
        low_end: true,
        gpu_tier: GpuTier::Integrated,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Off);
}

#[test]
fn settings_effective_os_reduce_gives_minimal() {
    let s = Settings {
        os_reduce: true,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn settings_effective_battery_saver_gives_minimal() {
    let s = Settings {
        battery_saver: true,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn settings_effective_low_end_gives_minimal() {
    let s = Settings {
        low_end: true,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn settings_effective_integrated_gpu_gives_minimal() {
    let s = Settings {
        gpu_tier: GpuTier::Integrated,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn settings_effective_none_gpu_gives_minimal() {
    let s = Settings {
        gpu_tier: GpuTier::None,
        ..Settings::default()
    };
    assert_eq!(s.effective(), Preset::Minimal);
}

#[test]
fn settings_speed_clamped_nan_returns_one() {
    let s = Settings {
        speed: f64::NAN,
        ..Settings::default()
    };
    assert!((s.speed_clamped() - 1.0).abs() < 1e-9);
}

#[test]
fn settings_speed_clamped_infinity_returns_one() {
    let s = Settings {
        speed: f64::INFINITY,
        ..Settings::default()
    };
    assert!((s.speed_clamped() - 1.0).abs() < 1e-9);
}

// --- lib.rs: Reduced ---

#[test]
fn reduced_variants_are_distinct() {
    assert_ne!(Reduced::Fade(100.0), Reduced::Instant);
    assert_ne!(Reduced::Instant, Reduced::Static);
    assert_ne!(Reduced::Fade(100.0), Reduced::Static);
}

// --- lib.rs: Mode ---

#[test]
fn mode_variants_are_distinct() {
    assert_ne!(Mode::Full, Mode::Fade);
    assert_ne!(Mode::Fade, Mode::Instant);
    assert_ne!(Mode::Instant, Mode::Static);
    assert_ne!(Mode::Full, Mode::Static);
}

// --- lib.rs: Plan ---

#[test]
fn plan_animates_for_full_and_fade_with_positive_duration() {
    let full = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    assert!(full.animates());
    let fade = Plan {
        event: "e".into(),
        mode: Mode::Fade,
        duration_ms: 50.0,
        curve: Curve::Linear,
    };
    assert!(fade.animates());
}

#[test]
fn plan_does_not_animate_for_instant_static_or_zero_duration() {
    let instant = Plan {
        event: "e".into(),
        mode: Mode::Instant,
        duration_ms: 0.0,
        curve: Curve::Linear,
    };
    assert!(!instant.animates());
    let static_p = Plan {
        event: "e".into(),
        mode: Mode::Static,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    assert!(!static_p.animates());
    let zero = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 0.0,
        curve: Curve::Linear,
    };
    assert!(!zero.animates());
}

// --- lib.rs: EventSpec ---

#[test]
fn event_spec_num_returns_value_or_none() {
    let ev = registry().event("dock.hover").unwrap();
    assert!(ev.num("scale").is_some());
    assert!(ev.num("nonexistent_key").is_none());
}

#[test]
fn event_spec_flag_returns_false_for_missing() {
    let ev = registry().event("dock.hover").unwrap();
    assert!(!ev.flag("nonexistent_flag"));
}

#[test]
fn event_spec_text_returns_value_or_none() {
    let ev = registry().event("dock.hover").unwrap();
    // owner is stored as a direct field, not in extra
    assert!(ev.text("nonexistent_text").is_none());
}

// --- lib.rs: Registry, validate_data, plan, token_ms ---

#[test]
fn validate_data_succeeds_on_embedded_data() {
    let summary = validate_data().expect("embedded motion.json must validate");
    assert!(summary.tokens > 0);
    assert!(summary.curves > 0);
    assert!(summary.events > 0);
}

#[test]
fn registry_returns_static_reference() {
    let r1 = registry();
    let r2 = registry();
    assert!(std::ptr::eq(r1, r2));
}

#[test]
fn registry_token_returns_some_for_known_token() {
    let r = registry();
    assert!(r.token("instant").is_some());
}

#[test]
fn registry_token_returns_none_for_unknown() {
    assert!(registry().token("nonexistent_token_xyz").is_none());
}

#[test]
fn registry_frame_budget_known_rate() {
    let r = registry();
    let b60 = r.frame_budget(60);
    assert!(b60 > 0.0 && b60 < 20.0);
}

#[test]
fn registry_frame_budget_unknown_rate_uses_default() {
    let r = registry();
    let b = r.frame_budget(999);
    // 72% of 1000/999 ≈ 0.7207
    assert!(b > 0.5 && b < 1.0);
}

#[test]
fn plan_function_delegates_to_registry() {
    let s = Settings::default();
    let p = plan("dock.hover", &s);
    assert_eq!(p.event, "dock.hover");
    assert!(p.duration_ms > 0.0);
}

#[test]
fn plan_unknown_event_returns_instant() {
    let s = Settings::default();
    let p = plan("nonexistent.event.xyz", &s);
    assert_eq!(p.mode, Mode::Instant);
    assert!((p.duration_ms).abs() < 1e-9);
}

#[test]
fn token_ms_function_returns_positive_value() {
    let ms = token_ms("instant");
    assert!((ms - 80.0).abs() < 1e-9); // BL3479: instant is 80 ms (look-and-feel section 9); pointer tracking is the 0 ms `tracking` token
}

#[test]
fn registry_plan_off_preset_gives_instant() {
    let s = Settings {
        preset: Preset::Off,
        ..Settings::default()
    };
    let p = registry().plan("dock.hover", &s);
    assert_eq!(p.mode, Mode::Instant);
}

// --- transition.rs: Pose ---

#[test]
fn pose_new_and_fields() {
    let p = Pose::new(1.0, 2.0, 3.0, 4.0, 0.5);
    assert!((p.x - 1.0).abs() < 1e-9);
    assert!((p.y - 2.0).abs() < 1e-9);
    assert!((p.w - 3.0).abs() < 1e-9);
    assert!((p.h - 4.0).abs() < 1e-9);
    assert!((p.alpha - 0.5).abs() < 1e-9);
}

#[test]
fn pose_lerp_at_zero_and_one() {
    let a = Pose::new(0.0, 0.0, 10.0, 10.0, 0.0);
    let b = Pose::new(10.0, 20.0, 30.0, 40.0, 1.0);
    let at0 = Pose::lerp(a, b, 0.0);
    assert!(at0.near(&a, 1e-9));
    let at1 = Pose::lerp(a, b, 1.0);
    assert!(at1.near(&b, 1e-9));
}

#[test]
fn pose_scaled_about_centre() {
    let p = Pose::new(0.0, 0.0, 100.0, 100.0, 1.0);
    let s = p.scaled(0.5, 10.0);
    // width and height halved
    assert!((s.w - 50.0).abs() < 1e-9);
    assert!((s.h - 50.0).abs() < 1e-9);
    // centre shifted down by dy
    assert!((s.y - 35.0).abs() < 1e-9); // 25 + 10
}

#[test]
fn pose_with_alpha_preserves_geometry() {
    let p = Pose::new(1.0, 2.0, 3.0, 4.0, 0.5);
    let q = p.with_alpha(0.9);
    assert!((q.alpha - 0.9).abs() < 1e-9);
    assert!((q.x - p.x).abs() < 1e-9);
}

#[test]
fn pose_centre_is_midpoint() {
    let p = Pose::new(10.0, 20.0, 100.0, 200.0, 1.0);
    let (cx, cy) = p.centre();
    assert!((cx - 60.0).abs() < 1e-9);
    assert!((cy - 120.0).abs() < 1e-9);
}

#[test]
fn pose_near_within_epsilon() {
    let a = Pose::new(1.0, 2.0, 3.0, 4.0, 0.5);
    let b = Pose::new(1.001, 2.001, 3.001, 4.001, 0.501);
    assert!(a.near(&b, 0.01));
    assert!(!a.near(&b, 0.0001));
}

// --- transition.rs: Transition ---

#[test]
fn transition_progress_at_start_and_end() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let t = Transition::new(
        0.0,
        &p,
        Pose::new(0.0, 0.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
    );
    assert!((t.progress(0.0)).abs() < 1e-9);
    assert!((t.progress(100.0) - 1.0).abs() < 1e-9);
    assert!((t.progress(50.0) - 0.5).abs() < 1e-9);
}

#[test]
fn transition_finished_for_instant_and_static() {
    let pi = Plan {
        event: "e".into(),
        mode: Mode::Instant,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let ti = Transition::new(
        0.0,
        &pi,
        Pose::new(0.0, 0.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
    );
    assert!(ti.finished(0.0));
    let ps = Plan {
        event: "e".into(),
        mode: Mode::Static,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let ts = Transition::new(
        0.0,
        &ps,
        Pose::new(0.0, 0.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
    );
    assert!(ts.finished(0.0));
}

#[test]
fn transition_sample_at_end_returns_end_pose() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let to = Pose::new(10.0, 20.0, 30.0, 40.0, 0.8);
    let t = Transition::new(0.0, &p, Pose::new(0.0, 0.0, 1.0, 1.0, 1.0), to, to);
    let s = t.sample(200.0);
    assert!(s.near(&to, 1e-9));
}

#[test]
fn transition_end_pose_for_fade_uses_stable() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Fade,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let stable = Pose::new(5.0, 5.0, 50.0, 50.0, 1.0);
    let to = Pose::new(10.0, 10.0, 100.0, 100.0, 0.5);
    let t = Transition::new(0.0, &p, Pose::new(0.0, 0.0, 1.0, 1.0, 1.0), to, stable);
    let ep = t.end_pose();
    assert!((ep.x - stable.x).abs() < 1e-9);
    assert!((ep.alpha - to.alpha).abs() < 1e-9);
}

#[test]
fn transition_with_arc_sets_field() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let t = Transition::new(
        0.0,
        &p,
        Pose::new(0.0, 0.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
        Pose::new(1.0, 1.0, 1.0, 1.0, 1.0),
    )
    .with_arc(0.05);
    assert!((t.arc - 0.05).abs() < 1e-9);
}

#[test]
fn transition_retarget_starts_from_current_pose() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 10.0, 10.0, 1.0);
    let to = Pose::new(100.0, 100.0, 10.0, 10.0, 1.0);
    let t = Transition::new(0.0, &p, from, to, to);
    let new_to = Pose::new(50.0, 50.0, 10.0, 10.0, 1.0);
    let rt = t.retarget(50.0, &p, new_to, new_to);
    // retarget starts from where t was at 50ms
    let mid = t.sample(50.0);
    assert!(rt.from.near(&mid, 1e-9));
}

#[test]
fn transition_reverse_goes_back_to_from() {
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 10.0, 10.0, 1.0);
    let to = Pose::new(100.0, 0.0, 10.0, 10.0, 1.0);
    let t = Transition::new(0.0, &p, from, to, to);
    let rev = t.reverse(50.0);
    assert!(rev.to.near(&from, 1e-9));
    // duration is proportional to progress made
    assert!((rev.duration_ms - 50.0).abs() < 1e-9);
}

// --- transition.rs: Animator ---

#[test]
fn animator_new_is_empty() {
    let a: Animator<String> = Animator::new();
    assert!(a.is_empty());
    assert_eq!(a.len(), 0);
    assert!(!a.is_animating());
}

#[test]
fn animator_start_returns_false_when_no_prior() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    let interrupted = a.start("k", 0.0, &p, from, from, from);
    assert!(!interrupted);
    assert_eq!(a.len(), 1);
}

#[test]
fn animator_start_interrupts_existing() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    let to = Pose::new(10.0, 0.0, 1.0, 1.0, 1.0);
    a.start("k", 0.0, &p, from, to, to);
    let interrupted = a.start("k", 50.0, &p, from, from, from);
    assert!(interrupted);
}

#[test]
fn animator_get_and_sample() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    let to = Pose::new(100.0, 0.0, 1.0, 1.0, 1.0);
    a.start("k", 0.0, &p, from, to, to);
    assert!(a.get(&"k").is_some());
    assert!(a.sample(&"k", 50.0).is_some());
    assert!(a.get(&"missing").is_none());
}

#[test]
fn animator_cancel_returns_pose_and_removes() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    let to = Pose::new(100.0, 0.0, 1.0, 1.0, 1.0);
    a.start("k", 0.0, &p, from, to, to);
    let pose = a.cancel(&"k", 50.0);
    assert!(pose.is_some());
    assert!(a.is_empty());
}

#[test]
fn animator_reverse_returns_false_when_finished() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    a.start("k", 0.0, &p, from, from, from);
    assert!(!a.reverse(&"k", 200.0));
}

#[test]
fn animator_tick_removes_finished() {
    let mut a = Animator::new();
    let p = Plan {
        event: "e".into(),
        mode: Mode::Full,
        duration_ms: 100.0,
        curve: Curve::Linear,
    };
    let from = Pose::new(0.0, 0.0, 1.0, 1.0, 1.0);
    let to = Pose::new(10.0, 0.0, 1.0, 1.0, 1.0);
    a.start("k", 0.0, &p, from, to, to);
    let results = a.tick(200.0);
    assert_eq!(results.len(), 1);
    assert!(results[0].2); // finished
    assert!(a.is_empty());
}

// --- transition.rs: FrameClock ---

#[test]
fn frame_clock_interval_and_present() {
    let c = FrameClock::new(60, 1000.0);
    assert!((c.interval_ms() - 1000.0 / 60.0).abs() < 1e-9);
    assert!((c.present_ms(0) - 1000.0).abs() < 1e-9);
    assert!((c.present_ms(1) - (1000.0 + 1000.0 / 60.0)).abs() < 1e-9);
}

#[test]
fn frame_clock_frames_for_duration() {
    let c = FrameClock::new(60, 0.0);
    // 16.67ms interval; 100ms → ceil(100/16.67) + 1 = 7
    let f = c.frames_for(100.0);
    assert!(f >= 6 && f <= 8);
}

// --- dock.rs: IconPose ---

#[test]
fn icon_pose_rest_constants() {
    assert!((IconPose::REST.scale - 1.0).abs() < 1e-9);
    assert!((IconPose::REST.dy).abs() < 1e-9);
    assert!(!IconPose::REST.highlight);
}

// --- dock.rs: hover_target ---

#[test]
fn hover_target_none_hovered_returns_rest() {
    let s = Settings::default();
    let p = hover_target(None, 0, &s);
    assert_eq!(p, IconPose::REST);
}

#[test]
fn hover_target_hovered_index_gets_scale_and_dy() {
    let s = Settings::default();
    let p = hover_target(Some(2), 2, &s);
    assert!(p.scale > 1.0);
    assert!(p.dy < 0.0); // negative is up
    assert!(p.highlight);
}

#[test]
fn hover_target_neighbour_gets_neighbor_scale() {
    let s = Settings::default();
    let p = hover_target(Some(2), 3, &s);
    assert!(p.scale > 1.0 && p.scale < hover_target(Some(2), 2, &s).scale);
    assert!(!p.highlight);
}

#[test]
fn hover_target_distant_index_returns_rest() {
    let s = Settings::default();
    let p = hover_target(Some(0), 5, &s);
    assert_eq!(p, IconPose::REST);
}

#[test]
fn hover_target_minimal_preset_gives_static_highlight() {
    let s = Settings {
        preset: Preset::Minimal,
        ..Settings::default()
    };
    let p = hover_target(Some(0), 0, &s);
    assert!((p.scale - 1.0).abs() < 1e-9);
    assert!((p.dy).abs() < 1e-9);
    assert!(p.highlight);
}

// --- dock.rs: DockIcon ---

#[test]
fn dock_icon_new_starts_at_rest() {
    let d = DockIcon::new();
    let p = d.pose(0.0);
    assert_eq!(p, IconPose::REST);
    assert!(d.settled(0.0));
}

#[test]
fn dock_icon_press_sets_pressed_flag() {
    let mut d = DockIcon::new();
    d.press(0.0, &Settings::default());
    assert!(d.pressed);
}

#[test]
fn dock_icon_release_clears_pressed_flag() {
    let mut d = DockIcon::new();
    d.press(0.0, &Settings::default());
    d.release(100.0, &Settings::default());
    assert!(!d.pressed);
}

#[test]
fn dock_icon_press_goes_to_95_percent_in_65_ms_and_springs_back_over_120() {
    // MO8: press scales to 0.95 over 65ms (down_ms), then release springs back
    // to 1.0 over 120ms (duration_ms from dock.press token). The click is
    // confirmed at release time, before navigation fires.
    let s = Settings::default();
    let mut d = DockIcon::new();

    // Press at t=0: should reach target scale 0.95 by t=65ms
    d.press(0.0, &s);
    let pose_at_65 = d.pose(65.0);
    assert!(
        (pose_at_65.scale - 0.95).abs() < 0.02,
        "press should reach ~0.95 scale by 65ms, got {}",
        pose_at_65.scale
    );

    // Release at t=65: spring back to 1.0 over 120ms (settled by t=185)
    d.release(65.0, &s);
    let pose_at_release_start = d.pose(65.0);
    assert!(
        pose_at_release_start.scale < 1.0,
        "scale should be below 1.0 at release start, got {}",
        pose_at_release_start.scale
    );

    // By t=65+120=185ms the icon should be back at rest (scale ~1.0)
    let pose_at_185 = d.pose(185.0);
    assert!(
        (pose_at_185.scale - 1.0).abs() < 0.02,
        "release should spring back to ~1.0 by 185ms, got {}",
        pose_at_185.scale
    );
    assert!(
        d.settled(185.0),
        "DockIcon should be settled by t=185ms after release at t=65"
    );
}

#[test]
fn dock_icon_press_under_reduce_motion_is_colour_feedback_not_scale() {
    // MO8: under Reduce Motion (Minimal preset), the dock icon does not scale;
    // the highlight colour is the feedback instead. The pressed flag is still
    // set so the renderer knows to draw the highlight.
    let s = Settings {
        preset: Preset::Minimal,
        ..Settings::default()
    };
    let mut d = DockIcon::new();
    d.press(0.0, &s);

    // Pressed flag is set (renderer uses this for colour feedback)
    assert!(
        d.pressed,
        "pressed flag should be set even under Reduce Motion"
    );

    // But no transition was created — scale stays at rest (1.0)
    let pose = d.pose(30.0);
    assert!(
        (pose.scale - 1.0).abs() < 1e-6,
        "scale should stay at 1.0 under Reduce Motion, got {}",
        pose.scale
    );
    assert!(
        d.settled(0.0),
        "should be settled immediately (no animation) under Reduce Motion"
    );
}

// --- dock.rs: launch_hop ---

#[test]
fn launch_hop_at_zero_returns_rest() {
    let s = Settings::default();
    let (dy, scale) = launch_hop(0.0, 36.0, &s);
    assert!((dy).abs() < 1e-9);
    assert!((scale - 1.0).abs() < 1e-9);
}

#[test]
fn launch_hop_past_ready_returns_rest() {
    let s = Settings::default();
    let (dy, scale) = launch_hop(1000.0, 36.0, &s);
    assert!((dy).abs() < 1e-9);
    assert!((scale - 1.0).abs() < 1e-9);
}

#[test]
fn launch_hop_minimal_preset_returns_rest() {
    let s = Settings {
        preset: Preset::Minimal,
        ..Settings::default()
    };
    let (dy, scale) = launch_hop(100.0, 36.0, &s);
    assert!((dy).abs() < 1e-9);
    assert!((scale - 1.0).abs() < 1e-9);
}

// --- dock.rs: Indicator ---

#[test]
fn indicator_variants_are_distinct() {
    assert_ne!(Indicator::None, Indicator::ProgressDot);
    assert_ne!(Indicator::ProgressDot, Indicator::Running);
    assert_ne!(Indicator::Running, Indicator::Error);
    assert_ne!(Indicator::Ring(Some(0.5)), Indicator::Ring(None));
}

// --- dock.rs: LaunchTracker ---

#[test]
fn launch_tracker_new_starts_idle() {
    let lt = LaunchTracker::new();
    assert!(!lt.is_pending());
    assert!(!lt.minimized_before_ready);
    assert_eq!(lt.hops, 0);
    assert!(lt.message.is_none());
}

#[test]
fn launch_tracker_click_starts_hopping() {
    let mut lt = LaunchTracker::new();
    assert!(lt.click(0.0));
    assert!(lt.is_pending());
    assert_eq!(lt.hops, 1);
}

#[test]
fn launch_tracker_second_click_while_pending_is_ignored() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    assert!(!lt.click(100.0));
    assert_eq!(lt.hops, 1);
}

#[test]
fn launch_tracker_window_ready_clears_progress() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    lt.set_progress(Some(0.5));
    assert!(lt.window_ready());
    assert!(!lt.is_pending());
}

#[test]
fn launch_tracker_minimize_before_ready_prevents_reveal() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    lt.minimize();
    assert!(!lt.window_ready());
}

#[test]
fn launch_tracker_fail_sets_message() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    lt.fail(100.0, "crash");
    assert_eq!(lt.message.as_deref(), Some("crash"));
    assert_eq!(lt.indicator(100.0), Indicator::Error);
}

#[test]
fn launch_tracker_closed_resets_to_idle() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    lt.window_ready();
    lt.closed();
    assert!(!lt.is_pending());
    assert_eq!(lt.indicator(0.0), Indicator::None);
}

#[test]
fn launch_tracker_set_progress_clamps() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    lt.set_progress(Some(1.5));
    assert_eq!(lt.indicator(0.0), Indicator::Ring(Some(1.0)));
    lt.set_progress(Some(-0.5));
    assert_eq!(lt.indicator(0.0), Indicator::Ring(Some(0.0)));
}

#[test]
fn launch_tracker_hop_returns_motion_during_hopping() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    let (dy, scale) = lt.hop(100.0, 36.0, &Settings::default());
    // during hop, dy should be non-zero (rising)
    assert!(dy != 0.0 || (scale - 1.0).abs() > 1e-9);
}

#[test]
fn launch_tracker_tick_transitions_hopping_to_starting() {
    let mut lt = LaunchTracker::new();
    lt.click(0.0);
    let s = Settings::default();
    // tick well past the launch duration
    lt.tick(1000.0, &s);
    // should have transitioned to Starting (still pending)
    assert!(lt.is_pending());
}

// --- dock.rs: ReorderPose, ReorderItem ---

#[test]
fn reorder_pose_rest_is_zero() {
    assert!((ReorderPose::REST.lift_px).abs() < 1e-9);
    assert!((ReorderPose::REST.dx_px).abs() < 1e-9);
    assert!((ReorderPose::REST.shadow).abs() < 1e-9);
}

#[test]
fn reorder_item_new_starts_at_rest() {
    let ri = ReorderItem::new();
    let p = ri.pose(0.0);
    assert_eq!(p, ReorderPose::REST);
    assert!(ri.settled(0.0));
}

// --- dock.rs: AutoHide ---

#[test]
fn auto_hide_new_starts_revealed() {
    let ah = AutoHide::new();
    assert!(ah.is_revealed());
    assert!((ah.offset(0.0)).abs() < 1e-9);
    assert!((ah.opacity(0.0) - 1.0).abs() < 1e-9);
}

// --- dock.rs: BadgeAnim ---

#[test]
fn badge_anim_new_starts_hidden() {
    let ba = BadgeAnim::new();
    assert!(!ba.is_visible());
    assert!((ba.scale(0.0)).abs() < 1e-9);
    assert!((ba.opacity(0.0)).abs() < 1e-9);
}

// --- dock.rs: InstallRing ---

#[test]
fn install_ring_new_clamps_progress() {
    let ir = InstallRing::new(1.5);
    assert_eq!(ir.progress, Some(1.0));
    let ir2 = InstallRing::new(-0.5);
    assert_eq!(ir2.progress, Some(0.0));
}

#[test]
fn install_ring_indeterminate_has_none_progress() {
    let ir = InstallRing::indeterminate();
    assert_eq!(ir.progress, None);
}

// --- feedback.rs: ProgressKind ---

#[test]
fn progress_kind_variants_are_distinct() {
    assert_ne!(ProgressKind::Determinate(0.5), ProgressKind::Indeterminate);
}

// --- feedback.rs: ResultKind ---

#[test]
fn result_kind_variants_are_distinct() {
    assert_ne!(ResultKind::Success, ResultKind::Failure);
}

// --- feedback.rs: ApplyKind ---

#[test]
fn apply_kind_variants_are_distinct() {
    assert_ne!(ApplyKind::Apply, ApplyKind::Undo);
}

// --- qa.rs: check_conformance, simulate_plan, check_reduce_motion, check_acceptance ---

#[test]
fn check_conformance_returns_vec() {
    let drifts = check_conformance();
    // may be empty on a conformant build; must not panic
    for d in &drifts {
        assert!(!d.name.is_empty());
    }
}

#[test]
fn simulate_plan_produces_frames() {
    let s = Settings::default();
    let p = plan("dock.hover", &s);
    let rec = simulate_plan(&p, 60, 0.0);
    assert!(!rec.frames().is_empty() || !p.animates());
}

#[test]
fn check_reduce_motion_returns_vec() {
    let drifts = check_reduce_motion("dock.hover");
    // may be empty; must not panic
    let _ = drifts;
}

#[test]
fn check_acceptance_returns_vec() {
    let violations = check_acceptance();
    for v in &violations {
        assert!(!v.detail.is_empty());
    }
}

// --- qa.rs: Drift, AcceptanceViolation, AcceptanceCriterion ---

#[test]
fn acceptance_criterion_variants_are_distinct() {
    assert_ne!(
        AcceptanceCriterion::VisualPolish,
        AcceptanceCriterion::Responsiveness
    );
    assert_ne!(
        AcceptanceCriterion::Correctness,
        AcceptanceCriterion::Performance
    );
}

#[test]
fn acceptance_criterion_name_returns_nonempty() {
    assert!(!AcceptanceCriterion::VisualPolish.name().is_empty());
    assert!(!AcceptanceCriterion::Originality.name().is_empty());
}

// --- shell.rs: ToastEdge ---

#[test]
fn toast_edge_variants_are_distinct() {
    assert_ne!(ToastEdge::Top, ToastEdge::Bottom);
}

// --- shell.rs: struct constructors and basic state ---

#[test]
fn sidebar_new_starts_settled() {
    let sb = Sidebar::new();
    assert!(sb.settled(0.0));
    let f = sb.fraction(0.0);
    assert!(f >= 0.0 && f <= 1.0);
}

#[test]
fn sidebar_width_ratio_respects_min() {
    let sb = Sidebar::new();
    let r = sb.width_ratio(0.0, 0.2);
    assert!(r >= 0.2);
}

#[test]
fn search_bar_new_starts_closed_and_settled() {
    let sb = SearchBar::new();
    assert!(!sb.is_open());
    assert!(sb.settled(0.0));
}

#[test]
fn quick_settings_new_starts_closed_and_settled() {
    let qs = QuickSettings::new();
    assert!(!qs.is_open());
    assert!(qs.settled(0.0));
}

#[test]
fn ask_sankasi_rise_new_starts_closed_and_settled() {
    let ac = AskSankasiRise::new();
    assert!(!ac.is_open());
    assert!(ac.settled(0.0));
}

#[test]
fn context_attach_new_starts_detached_and_settled() {
    let ca = ContextAttach::new();
    assert!(!ca.is_attached());
    assert!(ca.settled(0.0));
}

#[test]
fn screen_capture_new_starts_inactive() {
    let sc = ScreenCapture::new();
    assert!(!sc.active(0.0));
    assert!((sc.opacity(0.0)).abs() < 1e-9);
}

#[test]
fn listening_new_starts_inactive() {
    let l = Listening::new();
    assert!(!l.is_active());
    assert!((l.level()).abs() < 1e-9);
}

#[test]
fn listening_is_static_under_off() {
    assert!(Listening::is_static(&Settings {
        preset: Preset::Off,
        ..Settings::default()
    }));
    assert!(!Listening::is_static(&Settings::default()));
}

#[test]
fn thinking_new_starts_inactive() {
    let t = Thinking::new();
    assert!(!t.is_active());
}

#[test]
fn thinking_is_static_under_off() {
    assert!(Thinking::is_static(&Settings {
        preset: Preset::Off,
        ..Settings::default()
    }));
    assert!(!Thinking::is_static(&Settings::default()));
}

#[test]
fn proposal_new_starts_hidden_and_settled() {
    let p = Proposal::new();
    assert!(!p.is_visible());
    assert!(p.settled(0.0));
}

#[test]
fn apply_highlight_shell_new_starts_inactive() {
    let ah = ApplyHighlight::new();
    assert!(!ah.active(0.0));
    assert_eq!(ah.region_count(), 0);
}

#[test]
fn apply_highlight_is_static_under_off() {
    assert!(ApplyHighlight::is_static(&Settings {
        preset: Preset::Off,
        ..Settings::default()
    }));
    assert!(!ApplyHighlight::is_static(&Settings::default()));
}

#[test]
fn toast_glide_new_starts_hidden_and_settled() {
    let tg = ToastGlide::new();
    assert!(!tg.is_visible());
    assert!(tg.settled(0.0));
    assert!(!tg.is_paused());
}

#[test]
fn alert_nudge_new_starts_inactive() {
    let an = AlertNudge::new();
    assert!(!an.active(0.0));
    assert!(!an.was_triggered());
}

#[test]
fn alert_nudge_is_static_under_off() {
    assert!(AlertNudge::is_static(&Settings {
        preset: Preset::Off,
        ..Settings::default()
    }));
    assert!(!AlertNudge::is_static(&Settings::default()));
}

// --- DATA constant ---

#[test]
fn data_constant_is_valid_json() {
    let _: serde_json::Value = serde_json::from_str(DATA).expect("DATA must be valid JSON");
}
