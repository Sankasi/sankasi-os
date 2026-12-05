//! BL1536: the 12 Fluid motion tokens of docs/design/fluid.md Appendix B (eleven plus `tracking`, BL3479) exist in motion.json with the exact numbers and
//! Reduce-motion substitutes.

use sankasi_motion::fluid::{self, Family, Kind, ReducedMode};

const NAMES: [&str; 12] = [
    "instant",
    "light.fade",
    "light.settle",
    "geometry.standard",
    "geometry.quick",
    "geometry.emphasis",
    "geometry.overview",
    "direct.track",
    "direct.rubber",
    "spring.load",
    "micro.symbol",
    "tracking",
];

fn spring(name: &str) -> (f64, Option<f64>, Option<f64>) {
    match &fluid::token(name).unwrap_or_else(|| panic!("{name} missing")).kind {
        Kind::Spring { response, damping, bounce, .. } => (*response, *damping, *bounce),
        k => panic!("{name} is not a spring: {k:?}"),
    }
}

#[test]
fn all_twelve_tokens_exist_in_document_order() {
    let names: Vec<&str> = fluid::tokens().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, NAMES);
}

#[test]
fn exact_numbers_from_appendix_b() {
    assert_eq!(fluid::token("tracking").unwrap().kind, Kind::Instant);
    for (name, ms, curve) in [("instant", 80.0, Some("standard")), ("light.fade", 120.0, Some("ease-out")), ("light.settle", 200.0, Some("ease-in-out")), ("micro.symbol", 150.0, None)] {
        assert_eq!(
            fluid::token(name).unwrap().kind,
            Kind::Duration { ms, curve: curve.map(str::to_string) },
            "{name}"
        );
    }
    assert_eq!(spring("geometry.standard"), (0.35, Some(0.86), None));
    assert_eq!(spring("geometry.quick"), (0.25, Some(0.88), None));
    assert_eq!(spring("geometry.emphasis"), (0.42, None, Some(0.18)));
    assert_eq!(spring("geometry.overview"), (0.55, Some(0.92), None));
    assert_eq!(spring("direct.track"), (0.15, Some(0.86), None));
    assert_eq!(spring("spring.load"), (0.2, None, None));
    assert!(matches!(fluid::token("direct.rubber").unwrap().kind, Kind::Rubber { decay_px } if decay_px > 0.0));
    // bounce 0.18 is a damping ratio of 0.82; the other springs keep the table's ratio
    assert!((fluid::token("geometry.emphasis").unwrap().damping_ratio().unwrap() - 0.82).abs() < 1e-12);
}

#[test]
fn families_and_reduced_motion_substitutes() {
    let want = [
        ("instant", Family::Light, ReducedMode::Same),
        ("light.fade", Family::Light, ReducedMode::Same),
        ("light.settle", Family::Light, ReducedMode::Same),
        ("geometry.standard", Family::Geometry, ReducedMode::CrossFade),
        ("geometry.quick", Family::Geometry, ReducedMode::CrossFade),
        ("geometry.emphasis", Family::Geometry, ReducedMode::CrossFade),
        ("geometry.overview", Family::Geometry, ReducedMode::CrossFade),
        ("direct.track", Family::Direct, ReducedMode::Follow1To1),
        ("direct.rubber", Family::Direct, ReducedMode::Clamp),
        ("spring.load", Family::Direct, ReducedMode::Timer),
        ("micro.symbol", Family::Light, ReducedMode::InstantSwap),
        ("tracking", Family::Direct, ReducedMode::Same),
    ];
    for (name, family, reduced) in want {
        let t = fluid::token(name).unwrap();
        assert_eq!((t.family, t.reduced), (family, reduced), "{name}");
    }
}

#[test]
fn the_spring_table_in_spring_rs_agrees_with_the_data() {
    for st in &sankasi_motion::spring::SPRING_TOKENS {
        let t = fluid::token(st.name).unwrap_or_else(|| panic!("{} not in motion.json", st.name));
        let Kind::Spring { response, max_bounce, .. } = t.kind else { panic!("{} is not a spring", st.name) };
        assert_eq!(st.response, response, "{}", st.name);
        assert!((st.damping_ratio - t.damping_ratio().unwrap()).abs() < 1e-12, "{}", st.name);
        assert_eq!(st.max_bounce, max_bounce, "{}", st.name);
    }
}

#[test]
fn validate_data_still_passes() {
    let s = sankasi_motion::validate_data().expect("motion.json validates");
    assert!(s.spring_clamps.is_empty());
}
