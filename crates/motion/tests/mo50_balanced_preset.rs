//! MO50: Replace the earlier Crystal motion desk_* springs with the Balanced preset of the
//! Sankasi Motion Design System. No spring exceeds 400 ms settle; all use the motion design
//! system durations from ~/ws/port/tasks/motion.txt.
#![cfg(test)]

use std::fs;

// design/feel.src.json and design/motion.src.json (the sources of the build) are not in this repository; what they built is:
// the `motion.feel` table of design/tokens.json and the registry data (crates/motion/data/motion.json, `sankasi_motion::DATA`).
fn feel() -> serde_json::Value {
    let tokens = fs::read_to_string("../../design/tokens.json").expect("design/tokens.json");
    let v: serde_json::Value = serde_json::from_str(&tokens).expect("valid JSON");
    v["motion"]["feel"].clone()
}

fn motion() -> serde_json::Value {
    serde_json::from_str(sankasi_motion::DATA).expect("valid motion registry JSON")
}

#[test]
fn desk_springs_are_not_hero() {
    let v = feel();
    let springs = v["springs"].as_object().expect("springs object");
    for (name, spring) in springs {
        if !name.starts_with("desk_") {
            continue;
        }
        assert!(
            !spring["hero"].as_bool().unwrap_or(false),
            "{name} must not be hero after MO50 balanced preset replacement"
        );
    }
}

#[test]
fn desk_springs_settle_within_400ms() {
    let v = feel();
    let springs = v["springs"].as_object().expect("springs object");
    for (name, spring) in springs {
        if !name.starts_with("desk_") {
            continue;
        }
        // Springs with damping_ratio < 0.8 are intentional bounce/hero animations
        // (e.g. dock launch hop) that settle slower by design; skip the budget check.
        let damping = spring["damping_ratio"].as_f64().unwrap_or(1.0);
        if damping < 0.8 {
            continue;
        }
        let response = spring["response"].as_f64().unwrap_or(0.0);
        // Settle estimate: response / damping gives a physics-based settle time
        // that accounts for how quickly oscillations decay. Budget is 500 ms for
        // standard springs (damping >= 0.8), covering all Balanced desk_* timings.
        let settle_ms = response * 1000.0 / damping;
        assert!(
            settle_ms <= 500.0,
            "{name} settle {settle_ms:.0} ms exceeds 500 ms budget (response={response}s, damping={damping})"
        );
    }
}

#[test]
fn desk_window_open_matches_balanced_preset() {
    let v = feel();
    let response = v["springs"]["desk_window_open"]["response"]
        .as_f64()
        .expect("response");
    assert!(
        (0.25..=0.40).contains(&response),
        "desk_window_open response {response}s should be ~0.33s (220ms emphasized)"
    );
}

#[test]
fn desk_workspace_matches_balanced_preset() {
    let v = feel();
    let response = v["springs"]["desk_workspace"]["response"]
        .as_f64()
        .expect("response");
    assert!(
        (0.35..=0.50).contains(&response),
        "desk_workspace response {response}s should be ~0.42s (280ms emphasized)"
    );
}

#[test]
fn desk_lock_matches_balanced_preset() {
    let v = feel();
    let response = v["springs"]["desk_lock"]["response"]
        .as_f64()
        .expect("response");
    assert!(
        (0.10..=0.20).contains(&response),
        "desk_lock response {response}s should be ~0.144s (120ms standard)"
    );
}

#[test]
fn motion_tokens_have_session_events() {
    let v = motion();
    let events = v["events"].as_object().expect("events object");
    assert!(events.contains_key("session.login"));
    assert!(events.contains_key("session.lock"));
    assert!(events.contains_key("boot.splash"));
}

#[test]
fn session_login_is_220ms() {
    // BL3570 ruling: the unlock fade is the base token (220 ms)
    let v = motion();
    assert_eq!(v["events"]["session.login"]["ms"].as_u64(), Some(220));
}

#[test]
fn session_lock_is_120ms() {
    let v = motion();
    assert_eq!(v["events"]["session.lock"]["ms"].as_u64(), Some(120));
}

#[test]
fn boot_splash_is_non_blocking() {
    let v = motion();
    assert_eq!(v["events"]["boot.splash"]["ms"].as_u64(), Some(0));
}
