//! BL2523 (login/failed-states, P1): Failed login shake, error message, and cooldown.
//!
//! Failed login shows shake animation (translateX ±8 px over 400 ms ease-out) on
//! password field with "Incorrect password" message in danger token below; after
//! 5 failures, adds 30-second cooldown with countdown timer. Cooldown disables
//! submit button. Message uses body font 13 px per look-and-feel.md §0.
//!
//! Test: enter wrong password 6 times, verify shake plays each time and cooldown
//! timer blocks submission.

use crate::login::{LoginState, GreeterUser, COOLDOWN_THRESHOLD, COOLDOWN_DURATION, INCORRECT_PASSWORD_MSG};

fn test_state() -> LoginState {
    LoginState {
        users: vec![GreeterUser { name: "testuser".into(), uid: 1000, avatar_path: None }],
        password: "wrong".into(),
        greetd_sock: "/tmp/nonexistent_greetd_bl2523.sock".into(),
        ..Default::default()
    }
}

/// BL2523: each failed attempt increments the failure counter.
#[test]
fn bl2523_failed_attempts_increment_on_each_failure() {
    let mut state = test_state();
    assert_eq!(state.failed_attempts, 0, "BL2523: starts at zero");

    // Simulate failures via record_failure (attempt() requires a real greetd socket).
    for i in 1..=6 {
        state.record_failure();
        assert_eq!(
            state.failed_attempts, i,
            "BL2523: failed_attempts must be {} after {} failures", i, i
        );
    }
}

/// BL2523: cooldown activates exactly at the 5th failure.
#[test]
fn bl2523_cooldown_activates_at_5th_failure() {
    let mut state = test_state();
    let t0 = std::time::Instant::now();
    state.clock = Some(t0);

    // First 4 failures: no cooldown.
    for _ in 0..4 {
        state.record_failure();
        assert!(
            !state.in_client_cooldown(),
            "BL2523: no cooldown before {} failures (at {})",
            COOLDOWN_THRESHOLD, state.failed_attempts
        );
    }

    // 5th failure: cooldown activates.
    state.record_failure();
    assert_eq!(state.failed_attempts, COOLDOWN_THRESHOLD);
    assert!(
        state.in_client_cooldown(),
        "BL2523: cooldown must activate at {} failures",
        COOLDOWN_THRESHOLD
    );
}

/// BL2523: cooldown lasts exactly 30 seconds.
#[test]
fn bl2523_cooldown_duration_is_30_seconds() {
    let mut state = test_state();
    let t0 = std::time::Instant::now();
    state.clock = Some(t0);

    for _ in 0..COOLDOWN_THRESHOLD {
        state.record_failure();
    }

    // Just before 30s: still in cooldown.
    state.clock = Some(t0 + COOLDOWN_DURATION - std::time::Duration::from_millis(1));
    assert!(
        state.in_client_cooldown(),
        "BL2523: must still be in cooldown just before 30s"
    );

    // At 30s: cooldown expired.
    state.clock = Some(t0 + COOLDOWN_DURATION);
    assert!(
        !state.in_client_cooldown(),
        "BL2523: cooldown must expire at exactly 30s"
    );
}

/// BL2523: cooldown countdown decreases over time.
#[test]
fn bl2523_cooldown_countdown_decreases() {
    let mut state = test_state();
    let t0 = std::time::Instant::now();
    state.clock = Some(t0);

    for _ in 0..COOLDOWN_THRESHOLD {
        state.record_failure();
    }

    let remaining_at_start = state.client_cooldown_remaining().unwrap();
    assert!(
        remaining_at_start >= 29 && remaining_at_start <= 31,
        "BL2523: initial countdown must be ~30s, got {}",
        remaining_at_start
    );

    // After 15 seconds, countdown should be ~15s.
    state.clock = Some(t0 + std::time::Duration::from_secs(15));
    let remaining_at_15 = state.client_cooldown_remaining().unwrap();
    assert!(
        remaining_at_15 >= 14 && remaining_at_15 <= 16,
        "BL2523: countdown at 15s must be ~15s, got {}",
        remaining_at_15
    );

    // After cooldown expires, remaining is None.
    state.clock = Some(t0 + COOLDOWN_DURATION + std::time::Duration::from_secs(1));
    assert!(
        state.client_cooldown_remaining().is_none(),
        "BL2523: countdown must be None after cooldown expires"
    );
}

/// BL2523: successful login resets failure counter and clears cooldown.
#[test]
fn bl2523_success_resets_failure_counter_and_cooldown() {
    let mut state = test_state();
    let t0 = std::time::Instant::now();
    state.clock = Some(t0);

    // Accumulate failures past threshold.
    for _ in 0..7 {
        state.record_failure();
    }
    assert!(state.in_client_cooldown());
    assert_eq!(state.failed_attempts, 7);

    // Success resets everything.
    state.record_success();
    assert_eq!(state.failed_attempts, 0, "BL2523: success must reset counter to 0");
    assert!(
        !state.in_client_cooldown(),
        "BL2523: success must clear cooldown"
    );
    assert!(
        state.client_cooldown_remaining().is_none(),
        "BL2523: success must clear countdown"
    );
}

/// BL2523: error message is "Incorrect password" (not "Wrong password").
#[test]
fn bl2523_error_message_is_incorrect_password() {
    assert_eq!(
        INCORRECT_PASSWORD_MSG, "Incorrect password",
        "BL2523: error message must be 'Incorrect password'"
    );
}

/// BL2523: cooldown threshold is exactly 5.
#[test]
fn bl2523_cooldown_threshold_is_5() {
    assert_eq!(
        COOLDOWN_THRESHOLD, 5,
        "BL2523: cooldown must trigger after exactly 5 failures"
    );
}

/// BL2523: cooldown duration is exactly 30 seconds.
#[test]
fn bl2523_cooldown_duration_constant_is_30s() {
    assert_eq!(
        COOLDOWN_DURATION,
        std::time::Duration::from_secs(30),
        "BL2523: cooldown duration must be exactly 30 seconds"
    );
}

/// BL2523: in_client_cooldown returns false when no cooldown is set.
#[test]
fn bl2523_no_cooldown_initially() {
    let state = test_state();
    assert!(!state.in_client_cooldown(), "BL2523: no cooldown on fresh state");
    assert!(
        state.client_cooldown_remaining().is_none(),
        "BL2523: no countdown on fresh state"
    );
}

/// BL2523: additional failures beyond threshold do not extend cooldown.
#[test]
fn bl2523_extra_failures_do_not_extend_cooldown() {
    let mut state = test_state();
    let t0 = std::time::Instant::now();
    state.clock = Some(t0);

    // Reach threshold.
    for _ in 0..COOLDOWN_THRESHOLD {
        state.record_failure();
    }
    let first_cooldown = state.client_cooldown_until.unwrap();

    // Additional failures should not push the cooldown further.
    state.record_failure();
    state.record_failure();
    assert_eq!(
        state.client_cooldown_until.unwrap(),
        first_cooldown,
        "BL2523: extra failures must not extend cooldown"
    );
}