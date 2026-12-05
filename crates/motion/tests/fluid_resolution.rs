//! BL1537: family separation and the duration cap at token resolution (docs/design/fluid.md section 10 rules 1 and 4).

use sankasi_motion::fluid::{resolve, Motion, Property, Settings};

#[test]
fn opacity_cannot_bind_to_a_geometry_token_and_the_error_names_both_families() {
    let e = resolve("geometry.standard", Property::Opacity, &Settings::default()).unwrap_err();
    assert!(e.contains("light") && e.contains("geometry"), "{e}");
    assert!(e.contains("Opacity") && e.contains("geometry.standard"), "{e}");
    // and the other way round: a position never binds to a fade
    let e = resolve("light.fade", Property::Position, &Settings::default()).unwrap_err();
    assert!(e.contains("light") && e.contains("geometry"), "{e}");
}

#[test]
fn matching_families_resolve() {
    let s = Settings::default();
    assert!(matches!(resolve("geometry.standard", Property::Position, &s).unwrap().motion, Motion::Spring(_)));
    assert!(matches!(resolve("light.fade", Property::Opacity, &s).unwrap().motion, Motion::Duration { ms, .. } if ms == 120.0));
    assert!(matches!(resolve("micro.symbol", Property::Opacity, &s).unwrap().motion, Motion::Duration { ms, .. } if ms == 150.0));
    // direct tokens move geometry; instant binds to anything
    assert!(resolve("direct.track", Property::Position, &s).is_ok());
    assert!(resolve("direct.track", Property::Opacity, &s).is_err());
    assert!(matches!(resolve("instant", Property::Color, &s).unwrap().motion, Motion::Duration { ms, .. } if ms == 80.0), "BL3479: instant is 80 ms");
    assert_eq!(resolve("tracking", Property::Position, &s).unwrap().motion, Motion::Instant);
    assert!(resolve("no.such.token", Property::Size, &s).is_err());
}

#[test]
fn a_token_slower_than_the_maximum_duration_degrades_to_a_fade() {
    let s = Settings { max_duration_ms: 250.0, ..Settings::default() };
    let overview = resolve("geometry.overview", Property::Position, &s).unwrap();
    assert!(overview.degraded_to_fade);
    assert!(matches!(overview.motion, Motion::CrossFade { ms } if ms == 120.0), "{:?}", overview.motion);
    let quick = resolve("geometry.quick", Property::Position, &s).unwrap();
    assert!(!quick.degraded_to_fade, "{:?}", quick.motion);
    assert!(matches!(quick.motion, Motion::Spring(_)));
    // a cap below the fade's own length shortens the fade
    let tiny = resolve("geometry.standard", Property::Size, &Settings { max_duration_ms: 90.0, ..Settings::default() }).unwrap();
    assert!(matches!(tiny.motion, Motion::CrossFade { ms } if ms == 90.0));
    // with the default cap every geometry token keeps its spring
    for n in ["geometry.standard", "geometry.quick", "geometry.emphasis", "geometry.overview"] {
        assert!(!resolve(n, Property::Layout, &Settings::default()).unwrap().degraded_to_fade, "{n}");
    }
}
