//! Schema validation test: covers every token and event entry in motion.json.
//! This is the build-time guard's test counterpart — it verifies that
//! validate_data() succeeds on the embedded data and that the counts match
//! what the registry parsed. A bad motion.json fails both this test and
//! the sankasi-motion-check-data binary.

use sankasi_motion::{registry, validate_data};

#[test]
fn validate_data_succeeds_on_embedded_motion_json() {
    let summary = validate_data().expect("embedded motion.json must be valid");
    assert!(summary.tokens > 0, "must have at least one token");
    assert!(summary.curves > 0, "must have at least one curve");
    assert!(summary.events > 0, "must have at least one event");
}

#[test]
fn validate_data_counts_match_registry() {
    let summary = validate_data().expect("validate_data must succeed");
    let r = registry();
    assert_eq!(
        summary.tokens,
        r.tokens.len(),
        "token count mismatch between validate_data and registry"
    );
    assert_eq!(
        summary.curves,
        r.curves.len(),
        "curve count mismatch between validate_data and registry"
    );
    assert_eq!(
        summary.events,
        r.events.len(),
        "event count mismatch between validate_data and registry"
    );
}

#[test]
fn every_token_has_valid_ms_and_curve_class() {
    let r = registry();
    for t in &r.tokens {
        assert!(
            t.ms.is_finite() && t.ms >= 0.0,
            "token '{}': ms={} is not a valid non-negative number",
            t.name,
            t.ms
        );
        assert!(
            !t.class.is_empty(),
            "token '{}': curve class is empty",
            t.name
        );
    }
}

#[test]
fn every_event_has_valid_ms_curve_owner_fallback_and_reduced() {
    let r = registry();
    for (name, e) in &r.events {
        assert!(
            e.ms.is_finite() && e.ms >= 0.0,
            "event '{name}': ms={} is not a valid non-negative number",
            e.ms
        );
        assert!(!e.class.is_empty(), "event '{name}': curve class is empty");
        assert!(!e.owner.is_empty(), "event '{name}': owner is empty");
        assert!(!e.fallback.is_empty(), "event '{name}': fallback is empty");
        // reduced form must be valid
        match e.reduced {
            sankasi_motion::Reduced::Fade(ms) => {
                assert!(
                    ms.is_finite() && ms >= 0.0,
                    "event '{name}': reduced fade ms={ms} is invalid"
                );
            }
            sankasi_motion::Reduced::Instant | sankasi_motion::Reduced::Static => {}
        }
    }
}

#[test]
fn every_curve_is_either_bezier_or_soft_spring_with_valid_params() {
    let r = registry();
    for (name, c) in &r.curves {
        match *c {
            sankasi_motion::Curve::Linear => {}
            sankasi_motion::Curve::Bezier(b) => {
                for (i, v) in b.iter().enumerate() {
                    assert!(
                        v.is_finite(),
                        "curve '{name}': bezier[{i}]={v} is not finite"
                    );
                }
            }
            sankasi_motion::Curve::CriticalSpring { residual } => {
                assert!(residual.is_finite() && residual > 0.0 && residual < 1.0, "curve '{name}': residual={residual} out of range (0,1)");
            }
            sankasi_motion::Curve::SoftSpring { zeta, residual } => {
                assert!(
                    zeta.is_finite() && zeta > 0.0 && zeta < 1.0,
                    "curve '{name}': zeta={zeta} out of range (0,1)"
                );
                assert!(
                    residual.is_finite() && residual > 0.0 && residual < 1.0,
                    "curve '{name}': residual={residual} out of range (0,1)"
                );
            }
        }
    }
}
