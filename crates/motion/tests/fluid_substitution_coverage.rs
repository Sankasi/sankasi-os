//! BL1759: Reduce-motion coverage of docs/design/fluid.md Appendix B. The test enumerates the LIVE token registry and
//! fails when a token has no substitute or no entry in the table below; each row then runs the animation with Reduce
//! motion on and asserts the substitute behaviour.

use sankasi_motion::fluid::{self, resolve, run_substitute, Motion, Property, ReducedMode, Settings};

const REDUCE: Settings = Settings { max_duration_ms: 1000.0, reduce_motion: true };

/// (token, the property it is bound to, the substitute it must name, the check that runs the animation)
type Check = fn(&Motion);
const TABLE: &[(&str, Property, ReducedMode, Check)] = &[
    ("instant", Property::Opacity, ReducedMode::Same, |m| {
        // BL3479: instant is the 80 ms token and keeps its duration under Reduce motion
        assert!(matches!(m, Motion::Duration { ms, .. } if *ms == 80.0), "{m:?}");
        let f = run_substitute(m, 0.0, 10.0, 100.0, 80.0);
        assert_eq!(f.opacity, 1.0, "instant has arrived after its 80 ms");
    }),
    ("tracking", Property::Position, ReducedMode::Same, |m| {
        let f = run_substitute(m, 0.0, 10.0, 100.0, 0.0);
        assert_eq!((f.position, f.opacity), (10.0, 1.0), "tracking applies at once");
    }),
    ("light.fade", Property::Opacity, ReducedMode::Same, |m| {
        assert!(matches!(m, Motion::Duration { ms, .. } if *ms == 120.0), "{m:?}");
    }),
    ("light.settle", Property::Color, ReducedMode::Same, |m| {
        assert!(matches!(m, Motion::Duration { ms, .. } if *ms == 200.0), "{m:?}");
    }),
    ("geometry.standard", Property::Position, ReducedMode::CrossFade, cross_fade),
    ("geometry.quick", Property::Position, ReducedMode::CrossFade, cross_fade),
    ("geometry.emphasis", Property::Size, ReducedMode::CrossFade, cross_fade),
    ("geometry.overview", Property::Layout, ReducedMode::CrossFade, cross_fade),
    ("direct.track", Property::Position, ReducedMode::Follow1To1, |m| {
        for pointer in [0.0, 13.5, 240.0] {
            let f = run_substitute(m, 0.0, pointer, 1000.0, 7.0);
            assert_eq!(f.position, pointer, "follows the pointer 1:1, no settle");
        }
    }),
    ("direct.rubber", Property::Position, ReducedMode::Clamp, |m| {
        let f = run_substitute(m, 0.0, 400.0, 300.0, 0.0);
        assert_eq!(f.position, 300.0, "clamped at the limit, no stretch");
        assert_eq!(run_substitute(m, 0.0, 120.0, 300.0, 0.0).position, 120.0);
    }),
    ("spring.load", Property::Position, ReducedMode::Timer, |m| {
        assert!(matches!(m, Motion::Timer { ms } if *ms == 200.0), "{m:?}");
        let (before, after) = (run_substitute(m, 5.0, 50.0, 0.0, 199.0), run_substitute(m, 5.0, 50.0, 0.0, 200.0));
        assert!(!before.fired && after.fired, "fires at 200 ms");
        assert_eq!((before.position, after.position), (5.0, 5.0), "and nothing moves");
    }),
    ("micro.symbol", Property::Opacity, ReducedMode::InstantSwap, |m| {
        let f = run_substitute(m, 0.0, 1.0, 0.0, 0.0);
        assert_eq!((f.position, f.opacity), (1.0, 1.0), "instant swap, first frame");
    }),
];

fn cross_fade(m: &Motion) {
    let Motion::CrossFade { ms } = m else { panic!("expected a cross-fade, got {m:?}") };
    // BL4601: BL4585 caps cross-fades at 100 ms under Reduce motion (was 120 ms before the cap)
    assert_eq!(*ms, 100.0);
    let frames: Vec<_> = (0..=8).map(|i| run_substitute(m, 0.0, 300.0, 0.0, *ms * i as f64 / 8.0)).collect();
    // the geometry does not travel: the new position holds from the first frame; only opacity moves, monotonically
    assert!(frames.iter().all(|f| f.position == 300.0));
    assert_eq!(frames[0].opacity, 0.0);
    assert_eq!(frames[8].opacity, 1.0);
    assert!(frames.windows(2).all(|w| w[1].opacity >= w[0].opacity));
}

#[test]
fn the_table_covers_exactly_the_live_token_registry() {
    let mut live: Vec<&str> = fluid::tokens().iter().map(|t| t.name.as_str()).collect();
    let mut tested: Vec<&str> = TABLE.iter().map(|r| r.0).collect();
    live.sort();
    tested.sort();
    assert_eq!(live, tested, "a token without a Reduce-motion test (or a test for a removed token)");
    assert_eq!(live.len(), 12);
}

#[test]
fn every_token_substitutes_and_every_substitution_runs() {
    for (name, property, mode, check) in TABLE {
        let t = fluid::token(name).unwrap_or_else(|| panic!("{name} is not in the registry"));
        assert_eq!(t.reduced, *mode, "{name}: the registry's substitute");
        let r = resolve(name, *property, &REDUCE).unwrap_or_else(|e| panic!("{name}: {e}"));
        let rec = r.substitution.as_ref().unwrap_or_else(|| panic!("{name}: no AccessibilitySubstituted record"));
        assert_eq!((rec.token.as_str(), rec.substitute), (*name, *mode));
        assert!(!r.degraded_to_fade);
        check(&r.motion);
        // without Reduce motion the same token keeps its own motion and records nothing
        let normal = resolve(name, *property, &Settings::default()).unwrap();
        assert!(normal.substitution.is_none(), "{name}");
    }
}

#[test]
fn no_substitute_exceeds_the_maximum_duration() {
    let tight = Settings { max_duration_ms: 50.0, reduce_motion: true };
    for (name, property, ..) in TABLE {
        match resolve(name, *property, &tight).unwrap().motion {
            Motion::CrossFade { ms } => assert!(ms <= 50.0, "{name}: fade {ms} ms over the cap"),
            Motion::Duration { ms, .. } => assert!(ms <= 200.0, "{name}"),
            _ => {}
        }
    }
}
