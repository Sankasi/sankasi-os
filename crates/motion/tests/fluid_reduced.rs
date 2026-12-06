//! BL1538: Reduce motion substitution at token resolution (docs/design/fluid.md section 15 and Appendix B); every
//! substitution is exercised here, one audit record per token.

use sankasi_motion::fluid::{self, resolve, Motion, Property, ReducedMode, Settings};

const REDUCE: Settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };

fn property_for(name: &str) -> Property {
    match fluid::token(name).unwrap().family {
        fluid::Family::Light => Property::Opacity,
        _ => Property::Position,
    }
}

#[test]
fn every_token_is_substituted_with_one_audit_record() {
    let mut records = Vec::new();
    for t in fluid::tokens() {
        let r = resolve(&t.name, property_for(&t.name), &REDUCE).unwrap();
        let rec = r.substitution.clone().unwrap_or_else(|| panic!("{} has no audit record", t.name));
        assert_eq!((rec.token.as_str(), rec.setting), (t.name.as_str(), "reduce_motion"));
        let expected = match t.name.as_str() {
            "instant" | "light.fade" | "light.settle" | "tracking" => (ReducedMode::Same, None),
            // BL4585: reduce_motion caps crossfades at 100 ms (fade_ms base 120 min 100)
            "geometry.standard" | "geometry.quick" | "geometry.emphasis" | "geometry.overview" => {
                (ReducedMode::CrossFade, Some(Motion::CrossFade { ms: 100.0 }))
            }
            "direct.track" => (ReducedMode::Follow1To1, Some(Motion::FollowOneToOne)),
            "direct.rubber" => (ReducedMode::Clamp, Some(Motion::ClampAtLimit)),
            "spring.load" => (ReducedMode::Timer, Some(Motion::Timer { ms: 200.0 })),
            "micro.symbol" => (ReducedMode::InstantSwap, Some(Motion::InstantSwap)),
            other => panic!("unexpected token {other}"),
        };
        assert_eq!(rec.substitute, expected.0, "{}", t.name);
        if let Some(m) = expected.1 {
            assert_eq!(r.motion, m, "{}", t.name);
        }
        records.push(rec.token);
    }
    assert_eq!(records.len(), 12);
    records.sort();
    records.dedup();
    assert_eq!(records.len(), 12, "exactly one record per token");
}

#[test]
fn light_tokens_and_instant_keep_their_motion() {
    // BL3479: instant is 80 ms (look-and-feel section 9) and keeps it under Reduce motion; `tracking` is the 0 ms token
    assert!(matches!(resolve("instant", Property::Opacity, &REDUCE).unwrap().motion, Motion::Duration { ms, .. } if ms == 80.0));
    assert_eq!(resolve("tracking", Property::Position, &REDUCE).unwrap().motion, Motion::Instant);
    assert!(matches!(
        resolve("light.fade", Property::Opacity, &REDUCE).unwrap().motion,
        Motion::Duration { ms, .. } if ms == 120.0
    ));
}

#[test]
fn no_geometry_token_keeps_overshoot_or_a_spring_under_reduce_motion() {
    for n in ["geometry.standard", "geometry.quick", "geometry.emphasis", "geometry.overview"] {
        let r = resolve(n, Property::Layout, &REDUCE).unwrap();
        assert!(matches!(r.motion, Motion::CrossFade { .. }), "{n}: {:?}", r.motion);
    }
}

#[test]
fn without_reduce_motion_there_is_no_audit_record() {
    let r = resolve("geometry.standard", Property::Position, &Settings::default()).unwrap();
    assert!(r.substitution.is_none() && matches!(r.motion, Motion::Spring(_)));
}

#[test]
fn the_cap_still_applies_to_the_fade_a_geometry_token_becomes() {
    let r = resolve("geometry.standard", Property::Position, &Settings { max_duration_ms: 60.0, reduce_motion: true }).unwrap();
    assert_eq!(r.motion, Motion::CrossFade { ms: 60.0 });
}
