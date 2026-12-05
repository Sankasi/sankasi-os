//! BL1967: recorded motion conformance clips (docs/design/fluid.md section 23, "motion inconsistency").
//!
//! `data/conformance/traces.json` holds a reference value trace for every time-based Appendix B token: the 0 -> 1 progress of the
//! token sampled every 16 ms on an injected clock. CI replays each token and fails when the sampled curve leaves the stored one by
//! more than the stated tolerance (0.5 percent of the 0 -> 1 range), naming the token and the first deviating sample. A token that
//! is changed on purpose is re-recorded with `cargo test -p sankasi-motion --test bl1967_conformance record -- --ignored --nocapture`
//! (the JSON between the markers is the new file) and the change is reviewed as a diff of the traces.

use sankasi_motion::fluid::{self, Kind};
use sankasi_motion::spring::SpringState;
use serde_json::{json, Value};

/// The sampling step of every trace.
const STEP_MS: f64 = 16.0;
/// Allowed deviation, as a fraction of the 0 -> 1 range.
const TOLERANCE: f64 = 0.005;

const TRACES: &str = include_str!("../data/conformance/traces.json");

/// The injected clock: sample n is taken at n * 16 ms. No wall time is read.
struct InjectedClock;
impl InjectedClock {
    fn at(n: usize) -> f64 {
        n as f64 * STEP_MS
    }
}

/// The progress samples of token `name` (None for a token with no time course: instant, rubber).
fn replay(name: &str) -> Option<Vec<f64>> {
    let t = fluid::token(name)?;
    match &t.kind {
        Kind::Duration { ms, curve } => {
            let curve = sankasi_motion::registry().curve(curve.as_deref().unwrap_or("standard"));
            let n = (ms / STEP_MS).ceil() as usize + 2;
            Some((0..n).map(|i| curve.eval(InjectedClock::at(i) / ms)).collect())
        }
        Kind::Spring { .. } => {
            let spring = t.spring()?;
            let end = (spring.settling_time() * 1000.0).min(2000.0);
            let n = (end / STEP_MS).ceil() as usize + 2;
            Some((0..n).map(|i| spring.value_at(SpringState::at_rest(0.0), 1.0, InjectedClock::at(i) / 1000.0)).collect())
        }
        Kind::Instant | Kind::Rubber { .. } => None,
    }
}

fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Compare `got` with the stored trace of `name`; Err names the token and the first deviating sample.
fn conforms(name: &str, stored: &[f64], got: &[f64]) -> Result<(), String> {
    if stored.len() != got.len() {
        return Err(format!("token {name}: the clip is {} samples long, the stored one {} (a different duration)", got.len(), stored.len()));
    }
    for (i, (a, b)) in stored.iter().zip(got).enumerate() {
        if (a - b).abs() > TOLERANCE {
            return Err(format!(
                "token {name}: first deviating sample is #{i} at {} ms: stored {a:.4}, replayed {b:.4} (tolerance {TOLERANCE} of the range)",
                InjectedClock::at(i)
            ));
        }
    }
    Ok(())
}

fn stored() -> Value {
    serde_json::from_str(TRACES).expect("data/conformance/traces.json parses")
}

fn stored_trace(name: &str) -> Vec<f64> {
    stored()["tokens"][name]
        .as_array()
        .unwrap_or_else(|| panic!("no stored trace for token {name}: record one (see the header of this file)"))
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

#[test]
fn bl1967_geometry_standard_light_fade_and_direct_track_replay_within_tolerance_of_their_stored_clips() {
    for name in ["geometry.standard", "light.fade", "direct.track"] {
        let got = replay(name).unwrap_or_else(|| panic!("{name} has no time course"));
        conforms(name, &stored_trace(name), &got).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn bl1967_every_time_based_appendix_b_token_has_a_stored_clip_that_it_replays() {
    let file = stored();
    assert_eq!(file["step_ms"], STEP_MS);
    assert_eq!(file["tolerance"], TOLERANCE);
    let mut checked = 0;
    for t in fluid::tokens() {
        match replay(&t.name) {
            Some(got) => {
                conforms(&t.name, &stored_trace(&t.name), &got).unwrap_or_else(|e| panic!("{e}"));
                checked += 1;
            }
            None => assert!(file["tokens"].get(&t.name).is_none(), "{} has no time course and so no clip", t.name),
        }
    }
    assert!(checked >= 9, "{checked} clips replayed");
    // and nothing stored for a token that no longer exists
    for k in file["tokens"].as_object().unwrap().keys() {
        assert!(fluid::token(k).is_some(), "stored clip for unknown token {k}");
    }
}

#[test]
fn bl1967_a_curve_that_drifted_fails_with_the_token_name_and_the_first_deviating_sample() {
    let stored = stored_trace("geometry.standard");
    let mut drifted = replay("geometry.standard").unwrap();
    // a token retuned: from sample 5 on it is 1 percent of the range off
    for v in drifted.iter_mut().skip(5) {
        *v += 0.01;
    }
    let e = conforms("geometry.standard", &stored, &drifted).unwrap_err();
    assert!(e.contains("geometry.standard") && e.contains("#5") && e.contains("80 ms"), "{e}");
    // within the tolerance it passes
    let mut near = replay("geometry.standard").unwrap();
    near[5] += 0.004;
    assert!(conforms("geometry.standard", &stored, &near).is_ok());
    // a different duration fails too
    let e = conforms("light.fade", &stored_trace("light.fade"), &replay("light.fade").unwrap()[1..]).unwrap_err();
    assert!(e.contains("light.fade") && e.contains("duration"), "{e}");
}

/// Re-record the clips: prints the file between markers (run with --ignored --nocapture).
#[test]
#[ignore = "re-records data/conformance/traces.json: run with --ignored --nocapture"]
fn record() {
    let mut tokens = serde_json::Map::new();
    for t in fluid::tokens() {
        if let Some(s) = replay(&t.name) {
            tokens.insert(t.name.clone(), json!(s.into_iter().map(round6).collect::<Vec<_>>()));
        }
    }
    let file = json!({
        "about": "BL1967: reference progress traces of the time-based Appendix B motion tokens, 0 to 1, sampled every step_ms on an injected clock; tests/bl1967_conformance.rs replays them",
        "step_ms": STEP_MS,
        "tolerance": TOLERANCE,
        "tokens": tokens,
    });
    println!("BL1967-BEGIN\n{}\nBL1967-END", serde_json::to_string(&file).unwrap());
}
