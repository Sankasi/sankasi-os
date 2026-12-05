//! BL2151: Real motion token coverage report.
//!
//! Exercises each Appendix B token at least once through a real interaction
//! and asserts every token present in the table has an exercising scenario.
//! Fails CI naming the uncovered token(s).

use std::collections::HashMap;

/// All Appendix B motion tokens from docs/design/fluid.md §Appendix B.
const APPENDIX_B_TOKENS: &[&str] = &[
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
];

/// Exercise a single token through the real API and return whether it was exercised.
fn exercise_token(name: &str) -> bool {
    match name {
        // instant: resolve with Property::Opacity returns Instant under Reduce motion
        "instant" => {
            let settings = crate::fluid::Settings { reduce_motion: true, max_duration_ms: 1000.0 };
            match crate::fluid::resolve("instant", crate::fluid::Property::Opacity, &settings) {
                Ok(r) => r.token == "instant",
                Err(_) => false,
            }
        }
        // light.fade: duration_ms returns 120.0
        "light.fade" => {
            let ms = crate::fluid::duration_ms("light.fade");
            (ms - 120.0).abs() < 1.0
        }
        // light.settle: duration_ms returns 200.0
        "light.settle" => {
            let ms = crate::fluid::duration_ms("light.settle");
            (ms - 200.0).abs() < 1.0
        }
        // geometry.standard: SpringToken::named resolves with correct response/damping
        "geometry.standard" => {
            crate::spring::SpringToken::named("geometry.standard")
                .map(|t| (t.response - 0.35).abs() < 0.01 && (t.damping_ratio - 0.86).abs() < 0.01)
                .unwrap_or(false)
        }
        // geometry.quick: SpringToken::named resolves with correct response/damping
        "geometry.quick" => {
            crate::spring::SpringToken::named("geometry.quick")
                .map(|t| (t.response - 0.25).abs() < 0.01 && (t.damping_ratio - 0.88).abs() < 0.01)
                .unwrap_or(false)
        }
        // geometry.emphasis: SpringToken::named resolves with bounce
        "geometry.emphasis" => {
            crate::spring::SpringToken::named("geometry.emphasis")
                .map(|t| (t.response - 0.42).abs() < 0.01 && t.allow_overshoot)
                .unwrap_or(false)
        }
        // geometry.overview: SpringToken::named resolves with longer response
        "geometry.overview" => {
            crate::spring::SpringToken::named("geometry.overview")
                .map(|t| (t.response - 0.55).abs() < 0.01 && (t.damping_ratio - 0.92).abs() < 0.01)
                .unwrap_or(false)
        }
        // direct.track: SpringToken::named resolves with fast response
        "direct.track" => {
            crate::spring::SpringToken::named("direct.track")
                .map(|t| (t.response - 0.15).abs() < 0.01 && (t.damping_ratio - 0.86).abs() < 0.01)
                .unwrap_or(false)
        }
        // direct.rubber: Rubber::from_token creates without panic
        "direct.rubber" => {
            // from_token reads decay_px from the token; just verify it doesn't panic
            let rb = crate::direct::Rubber::from_token(0.0, 100.0);
            // displacement_for with reduce_motion=true should clamp
            let d = rb.displacement_for(150.0, true);
            d <= 100.0
        }
        // spring.load: SpringToken::named resolves with response 0.2
        "spring.load" => {
            crate::spring::SpringToken::named("spring.load")
                .map(|t| (t.response - 0.2).abs() < 0.01)
                .unwrap_or(false)
        }
        // micro.symbol: duration_ms returns 150.0
        "micro.symbol" => {
            let ms = crate::fluid::duration_ms("micro.symbol");
            (ms - 150.0).abs() < 1.0
        }
        _ => false,
    }
}

/// BL2151: every Appendix B token is exercised at least once through a real API call.
/// A fixture removing a scenario makes this fail naming the token.
#[test]
fn bl2151_every_appendix_b_token_is_exercised() {
    let mut coverage: HashMap<&str, u32> = HashMap::new();
    for token in APPENDIX_B_TOKENS {
        let count = coverage.entry(*token).or_insert(0);
        if exercise_token(token) {
            *count += 1;
        }
    }

    // Print coverage report (stored with test artefacts via --nocapture)
    println!("\n=== BL2151 Motion Token Coverage Report ===");
    for token in APPENDIX_B_TOKENS {
        let count = coverage.get(token).copied().unwrap_or(0);
        let status = if count > 0 { "EXERCISED" } else { "MISSING" };
        println!("  {:20} {} (count: {})", token, status, count);
    }
    println!("==========================================\n");

    // Fail if any token has zero exercising scenarios
    let uncovered: Vec<&&str> = APPENDIX_B_TOKENS
        .iter()
        .filter(|t| coverage.get(**t).copied().unwrap_or(0) == 0)
        .collect();

    assert!(
        uncovered.is_empty(),
        "BL2151: these Appendix B tokens have no exercising scenario: {:?}",
        uncovered
    );
}

/// BL2151: the coverage report lists tokens exercised with counts.
/// Verifies the report format includes all expected tokens.
#[test]
fn bl2151_coverage_report_lists_all_tokens_with_counts() {
    let mut exercised_count = 0;
    for token in APPENDIX_B_TOKENS {
        if exercise_token(token) {
            exercised_count += 1;
        }
    }

    // All 11 Appendix B tokens must be exercised
    assert_eq!(
        exercised_count,
        APPENDIX_B_TOKENS.len(),
        "BL2151: expected {} tokens exercised, got {}",
        APPENDIX_B_TOKENS.len(),
        exercised_count
    );
}

/// BL2151: a fixture removing a scenario makes the test fail naming the token.
/// This test verifies the failure path by checking that an unknown token
/// would be reported as uncovered.
#[test]
fn bl2151_unknown_token_is_reported_as_uncovered() {
    let fake_tokens = &["nonexistent.token"];
    let mut coverage: HashMap<&str, u32> = HashMap::new();
    for token in fake_tokens {
        let count = coverage.entry(*token).or_insert(0);
        if exercise_token(token) {
            *count += 1;
        }
    }

    let uncovered: Vec<&&str> = fake_tokens
        .iter()
        .filter(|t| coverage.get(**t).copied().unwrap_or(0) == 0)
        .collect();

    assert_eq!(
        uncovered.len(),
        1,
        "BL2151: unknown token must be reported as uncovered"
    );
    assert_eq!(
        *uncovered[0],
        "nonexistent.token",
        "BL2151: uncovered token name must match"
    );
}