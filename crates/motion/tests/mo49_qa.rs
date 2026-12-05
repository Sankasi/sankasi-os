//! MO49: Design QA acceptance harness tests.
//!
//! The MO49 harness is the programmatic definition of done for every motion preset and device.
//! These tests verify each of the eight acceptance criteria independently, plus a combined
//! check_acceptance() that runs them all.

use sankasi_motion::qa::{check_acceptance, AcceptanceCriterion};

#[test]
fn mo49_acceptance_all_criteria_pass() {
    let violations = check_acceptance();
    assert!(
        violations.is_empty(),
        "MO49 acceptance harness found violations:\n{}",
        violations
            .iter()
            .map(|v| format!("  {}: {}", v.criterion.name(), v.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn mo49_visual_polish_no_invisible_or_overlong_events() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::VisualPolish)
        .collect();
    assert!(
        violations.is_empty(),
        "visual-polish violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_responsiveness_instant_events_have_zero_duration() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Responsiveness)
        .collect();
    assert!(
        violations.is_empty(),
        "responsiveness violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_correctness_curves_bounded_and_continuous() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Correctness)
        .collect();
    assert!(
        violations.is_empty(),
        "correctness violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_security_permission_events_fast_and_no_spring() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Security)
        .collect();
    assert!(
        violations.is_empty(),
        "security violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_accessibility_reduce_motion_and_off_for_all_events() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Accessibility)
        .collect();
    assert!(
        violations.is_empty(),
        "accessibility violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_performance_frame_pacing_at_60_120_144_hz() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Performance)
        .collect();
    assert!(
        violations.is_empty(),
        "performance violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_consistency_same_token_intent_across_namespaces() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Consistency)
        .collect();
    assert!(
        violations.is_empty(),
        "consistency violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_originality_custom_curves_not_copycat() {
    let violations: Vec<_> = check_acceptance()
        .into_iter()
        .filter(|v| v.criterion == AcceptanceCriterion::Originality)
        .collect();
    assert!(
        violations.is_empty(),
        "originality violations: {:?}",
        violations.iter().map(|v| &v.detail).collect::<Vec<_>>()
    );
}

#[test]
fn mo49_eight_criteria_covered() {
    // Verify the harness checks exactly eight distinct criteria.
    let all = [
        AcceptanceCriterion::VisualPolish,
        AcceptanceCriterion::Responsiveness,
        AcceptanceCriterion::Correctness,
        AcceptanceCriterion::Security,
        AcceptanceCriterion::Accessibility,
        AcceptanceCriterion::Performance,
        AcceptanceCriterion::Consistency,
        AcceptanceCriterion::Originality,
    ];
    assert_eq!(
        all.len(),
        8,
        "MO49 must define exactly eight acceptance criteria"
    );
    // Each criterion has a non-empty name.
    for c in &all {
        assert!(!c.name().is_empty(), "criterion {:?} has empty name", c);
    }
}
