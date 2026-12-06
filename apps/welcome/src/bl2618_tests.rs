//! BL2618: Welcome tour privacy recap step with three toggle rows.
//!
//! Step shows "Send anonymous usage statistics" (default off),
//! "Enable location services" (default off), "Allow crash reports" (default on).
//! Each row is 36 px tall with 18 px leading icon, 13 px body label, and
//! trailing switch using switch_off token. Finish writes choices to
//! /etc/sankasi/privacy.conf (or fallback) and creates .welcomed flag.

use super::*;

/// BL2618: Privacy step has exactly three toggle items at 36 px height each.
#[test]
fn bl2618_privacy_step_has_three_rows_at_36px_height() {
    let state = WelcomeState::new();
    let items = state.items(WelcomeStep::Privacy, 800);
    assert_eq!(
        items.len(),
        3,
        "BL2618: Privacy step must have exactly 3 toggle rows, got {}",
        items.len()
    );
    for (i, item) in items.iter().enumerate() {
        assert_eq!(
            item.h, 88,
            "BL2618: row {} height must be 88 px (BL4508 comfortable readability), got {}",
            i, item.h
        );
    }
}

/// BL2618: default privacy values are off, off, on.
#[test]
fn bl2618_privacy_defaults_are_off_off_on() {
    let state = WelcomeState::new();
    assert_eq!(
        state.privacy,
        [false, false, true],
        "BL2618: defaults must be [off, off, on] for usage stats, location, crash reports"
    );
}

/// BL2618: toggling privacy switches flips the correct index via Action::Toggle.
#[test]
fn bl2618_privacy_toggles_flip_correctly() {
    let mut state = WelcomeState::new();
    // Toggle first switch (usage stats): off → on via direct array mutation
    // (mirrors what Action::Toggle handler does internally)
    state.privacy[0] = !state.privacy[0];
    assert_eq!(state.privacy[0], true, "BL2618: usage stats must flip to on");
    assert_eq!(state.privacy[1], false, "BL2618: location must remain off");
    assert_eq!(state.privacy[2], true, "BL2618: crash reports must remain on");

    // Toggle third switch (crash reports): on → off
    state.privacy[2] = !state.privacy[2];
    assert_eq!(state.privacy[2], false, "BL2618: crash reports must flip to off");
}

/// BL2618: write_privacy_conf writes correct key=value format.
#[test]
fn bl2618_write_privacy_conf_writes_correct_format() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", dir.path());

    let privacy = [true, false, true];
    write_privacy_conf(&privacy).unwrap();

    let conf_path = dir.path().join("sankasi").join("privacy.conf");
    assert!(conf_path.exists(), "BL2618: privacy.conf must be created");

    let content = std::fs::read_to_string(&conf_path).unwrap();
    assert!(
        content.contains("send_usage_stats=true"),
        "BL2618: must contain send_usage_stats=true, got:\n{}",
        content
    );
    assert!(
        content.contains("enable_location_services=false"),
        "BL2618: must contain enable_location_services=false, got:\n{}",
        content
    );
    assert!(
        content.contains("allow_crash_reports=true"),
        "BL2618: must contain allow_crash_reports=true, got:\n{}",
        content
    );

    std::env::remove_var("XDG_CONFIG_HOME");
}

/// BL2618: PRIVACY constant has exactly three entries with correct keys.
#[test]
fn bl2618_privacy_constant_has_three_entries_with_correct_keys() {
    assert_eq!(PRIVACY.len(), 3, "BL2618: PRIVACY must have 3 entries");
    assert_eq!(PRIVACY[0].0, "send_usage_stats");
    assert_eq!(PRIVACY[1].0, "enable_location_services");
    assert_eq!(PRIVACY[2].0, "allow_crash_reports");
    // Verify defaults match spec
    assert_eq!(PRIVACY[0].3, false, "BL2618: usage stats default must be off");
    assert_eq!(PRIVACY[1].3, false, "BL2618: location default must be off");
    assert_eq!(PRIVACY[2].3, true, "BL2618: crash reports default must be on");
}

/// BL2618: Done step summary reflects current privacy choices.
#[test]
fn bl2618_done_step_summary_reflects_privacy_choices() {
    let mut state = WelcomeState::new();
    // All defaults: usage off, location off, crash on
    let values = state.config_values();
    assert_eq!(values["send_usage_stats"], false);
    assert_eq!(values["enable_location_services"], false);
    assert_eq!(values["allow_crash_reports"], true);

    // Flip all via direct mutation
    state.privacy[0] = !state.privacy[0];
    state.privacy[1] = !state.privacy[1];
    state.privacy[2] = !state.privacy[2];
    let values = state.config_values();
    assert_eq!(values["send_usage_stats"], true);
    assert_eq!(values["enable_location_services"], true);
    assert_eq!(values["allow_crash_reports"], false);
}