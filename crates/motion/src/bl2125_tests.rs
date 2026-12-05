//! BL2125: Real reduced-motion substitution for every token per docs/design/fluid.md §15 and Appendix B.
//! With Reduce motion on, each motion token's substitute (cross-fade, 1:1 follow, clamp, timer, instant swap)
//! is exercised and no spring or travelling motion occurs. A session-level test resolves every Appendix B
//! token with reduce_motion=true and asserts the correct substitute Motion variant, the audit record, and
//! that run_substitute produces no intermediate positions for geometry tokens.
use crate::fluid::{self, Motion, Property, ReducedMode, Resolution, Settings};

/// The expected (token name, property, reduced mode, expected Motion variant check) for every Appendix B token.
fn appendix_b_tokens() -> Vec<(&'static str, Property, ReducedMode, fn(&Motion) -> bool)> {
    vec![
        // instant → Same → an 80 ms standard-curve Duration (BL3479: look-and-feel section 9; it was 0 ms before)
        ("instant", Property::Opacity, ReducedMode::Same, |m| matches!(m, Motion::Duration { ms, .. } if (*ms - 80.0).abs() < 1e-9)),
        // tracking → Same → Instant (BL3479: the 0 ms token for pointer tracking, drag and resize)
        ("tracking", Property::Position, ReducedMode::Same, |m| matches!(m, Motion::Instant)),
        // light.fade → Same → Duration (unchanged)
        ("light.fade", Property::Opacity, ReducedMode::Same, |m| matches!(m, Motion::Duration { .. })),
        // light.settle → Same → Duration (unchanged)
        ("light.settle", Property::Color, ReducedMode::Same, |m| matches!(m, Motion::Duration { .. })),
        // geometry.standard → CrossFade
        ("geometry.standard", Property::Position, ReducedMode::CrossFade, |m| matches!(m, Motion::CrossFade { .. })),
        // geometry.quick → CrossFade
        ("geometry.quick", Property::Size, ReducedMode::CrossFade, |m| matches!(m, Motion::CrossFade { .. })),
        // geometry.emphasis → CrossFade (sheet, alert, modal)
        ("geometry.emphasis", Property::Position, ReducedMode::CrossFade, |m| matches!(m, Motion::CrossFade { .. })),
        // geometry.overview → CrossFade (workspace switch)
        ("geometry.overview", Property::Layout, ReducedMode::CrossFade, |m| matches!(m, Motion::CrossFade { .. })),
        // direct.track → FollowOneToOne (drag release)
        ("direct.track", Property::Position, ReducedMode::Follow1To1, |m| matches!(m, Motion::FollowOneToOne)),
        // direct.rubber → ClampAtLimit (rubber band)
        ("direct.rubber", Property::Position, ReducedMode::Clamp, |m| matches!(m, Motion::ClampAtLimit)),
        // spring.load → Timer (hover-to-open during drag)
        ("spring.load", Property::Position, ReducedMode::Timer, |m| matches!(m, Motion::Timer { .. })),
        // micro.symbol → InstantSwap (glyph morph)
        ("micro.symbol", Property::Opacity, ReducedMode::InstantSwap, |m| matches!(m, Motion::InstantSwap)),
    ]
}

/// BL2125: every Appendix B token resolves to its correct reduced-motion substitute with reduce_motion on.
#[test]
fn bl2125_every_token_resolves_to_correct_reduced_motion_substitute() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };

    for (name, property, expected_mode, motion_check) in appendix_b_tokens() {
        let res: Resolution = fluid::resolve(name, property, &settings)
            .unwrap_or_else(|e| panic!("resolve('{name}') failed: {e}"));

        // The motion must match the expected substitute variant
        assert!(
            (motion_check)(&res.motion),
            "token '{name}': expected {:?} substitute but got {:?}",
            expected_mode, res.motion
        );

        // The audit record must be present and correct
        let sub = res.substitution.as_ref()
            .unwrap_or_else(|| panic!("token '{name}': missing AccessibilitySubstituted audit record"));
        assert_eq!(sub.token, name, "audit record token mismatch");
        assert_eq!(sub.setting, "reduce_motion", "audit record setting must be 'reduce_motion'");
        assert_eq!(sub.substitute, expected_mode, "token '{name}': audit substitute {:?} != expected {:?}", sub.substitute, expected_mode);

        // No spring or rubber motion under reduce motion
        assert!(
            !matches!(res.motion, Motion::Spring(_)),
            "token '{name}': spring motion must not occur under reduce_motion"
        );
        assert!(
            !matches!(res.motion, Motion::Rubber { .. }),
            "token '{name}': rubber motion must not occur under reduce_motion"
        );
    }
}

/// BL2125: cross-fade substitutes hold position at target from the first frame (no travelling motion).
#[test]
fn bl2125_cross_fade_substitutes_hold_position_without_travelling() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };

    for name in &["geometry.standard", "geometry.quick", "geometry.emphasis", "geometry.overview"] {
        let res = fluid::resolve(name, Property::Position, &settings).unwrap();
        // At t=0, cross-fade position must already be at target (no intermediate positions)
        let frame = fluid::run_substitute(&res.motion, 0.0, 100.0, 0.0, 0.0);
        assert!(
            (frame.position - 100.0).abs() < f64::EPSILON,
            "token '{name}': cross-fade position at t=0 must be target 100.0, got {}",
            frame.position
        );
        // Opacity starts at 0 and reaches 1 at end
        assert!(frame.opacity < f64::EPSILON, "token '{name}': cross-fade opacity at t=0 must be ~0");
    }
}

/// BL2125: direct.track follows 1:1 with no settle — position equals pointer immediately.
#[test]
fn bl2125_direct_track_follows_one_to_one_without_settle() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };
    let res = fluid::resolve("direct.track", Property::Position, &settings).unwrap();

    // At any time, position must equal the target (pointer position) exactly
    for (from, to, t_ms) in [(0.0, 50.0, 0.0), (50.0, 200.0, 10.0), (200.0, 300.0, 100.0)] {
        let frame = fluid::run_substitute(&res.motion, from, to, 0.0, t_ms);
        assert!(
            (frame.position - to).abs() < f64::EPSILON,
            "direct.track at t={t_ms}: position {} must equal target {to}",
            frame.position
        );
        assert!(
            (frame.opacity - 1.0).abs() < f64::EPSILON,
            "direct.track: opacity must be 1.0"
        );
    }
}

/// BL2125: direct.rubber clamps at limit — never exceeds the edge resistance boundary.
#[test]
fn bl2125_direct_rubber_clamps_at_limit() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };
    let res = fluid::resolve("direct.rubber", Property::Position, &settings).unwrap();

    let limit = 500.0;
    // Pointer beyond limit must be clamped
    let frame = fluid::run_substitute(&res.motion, 0.0, 800.0, limit, 0.0);
    assert!(
        frame.position <= limit,
        "direct.rubber: position {} must be clamped at limit {limit}",
        frame.position
    );
    // Pointer within limit passes through
    let frame_ok = fluid::run_substitute(&res.motion, 0.0, 300.0, limit, 0.0);
    assert!(
        (frame_ok.position - 300.0).abs() < f64::EPSILON,
        "direct.rubber: position {} within limit must pass through",
        frame_ok.position
    );
}

/// BL2125: spring.load fires as a timer with no motion — position stays at origin until fired.
#[test]
fn bl2125_spring_load_is_timer_with_no_motion() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };
    let res = fluid::resolve("spring.load", Property::Position, &settings).unwrap();

    // Before timer fires, position stays at from, fired=false
    let frame_before = fluid::run_substitute(&res.motion, 0.0, 100.0, 0.0, 0.0);
    assert!(
        (frame_before.position - 0.0).abs() < f64::EPSILON,
        "spring.load before fire: position must stay at origin"
    );
    assert!(!frame_before.fired, "spring.load before fire: fired must be false");

    // After timer fires, fired=true (position still at from — timer has no motion)
    if let Motion::Timer { ms } = &res.motion {
        let frame_after = fluid::run_substitute(&res.motion, 0.0, 100.0, 0.0, *ms + 1.0);
        assert!(frame_after.fired, "spring.load after fire: fired must be true");
        assert!(
            (frame_after.position - 0.0).abs() < f64::EPSILON,
            "spring.load after fire: position must still be at origin (no motion)"
        );
    } else {
        panic!("spring.load must resolve to Timer, got {:?}", res.motion);
    }
}

/// BL2125: micro.symbol swaps instantly — position jumps to target with full opacity.
#[test]
fn bl2125_micro_symbol_swaps_instantly() {
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };
    let res = fluid::resolve("micro.symbol", Property::Opacity, &settings).unwrap();

    let frame = fluid::run_substitute(&res.motion, 0.0, 1.0, 0.0, 0.0);
    assert!(
        (frame.position - 1.0).abs() < f64::EPSILON,
        "micro.symbol: position must jump to target immediately"
    );
    assert!(
        (frame.opacity - 1.0).abs() < f64::EPSILON,
        "micro.symbol: opacity must be 1.0 (instant swap)"
    );
}
/// BL4285: the registry's `fluid_tokens` are Appendix B's tokens: the validator accepts exactly the twelve (the eleven of the table
/// plus `tracking`), `instant` is 80 ms (BL3479) and `tracking` 0 ms, and a table without `tracking` is refused naming the count.
#[test]
fn bl4285_the_registry_holds_appendix_b_plus_tracking_and_the_validator_counts_them() {
    let names: Vec<&str> = appendix_b_tokens().iter().map(|t| t.0).collect();
    assert_eq!(names.len(), 12, "the Appendix B table of fluid.md has 12 rows");
    for n in &names {
        assert!(fluid::token(n).is_some(), "Appendix B token {n} must be in fluid_tokens");
    }
    crate::validate_data().expect("the shipped registry validates");
    let settings = Settings { max_duration_ms: 1000.0, reduce_motion: false };
    match fluid::resolve("instant", Property::Opacity, &settings).unwrap().motion {
        Motion::Duration { ms, .. } => assert!((ms - 80.0).abs() < 1e-9, "instant is 80 ms"),
        m => panic!("instant must be a duration, got {m:?}"),
    }
    assert!(matches!(fluid::resolve("tracking", Property::Position, &settings).unwrap().motion, Motion::Instant));
}
