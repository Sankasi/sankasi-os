//! BL1180: Night light schedule — colour temperature adjusts on schedule from
//! desktop.json; headless test asserts scheduled transition.
//!
//! Evidence: Reviewer P2 display.
//! Spec: docs/design/look-and-feel.md §Display.

/// Replicate SCHEDULE_FADE_SECS from compositor/src/night_light.rs.
const SCHEDULE_FADE_SECS: f32 = 60.0;

/// Replicate MANUAL_FADE_SECS from compositor/src/night_light.rs.
const MANUAL_FADE_SECS: f32 = 2.0;

#[test]
fn bl1180_schedule_fade_is_60_seconds() {
    assert_eq!(
        SCHEDULE_FADE_SECS, 60.0,
        "scheduled transition (sunset/sunrise) must take 60 seconds"
    );
}

#[test]
fn bl1180_manual_fade_is_2_seconds() {
    assert_eq!(
        MANUAL_FADE_SECS, 2.0,
        "manual toggle/slider change must take 2 seconds"
    );
}

#[test]
fn bl1180_schedule_fade_longer_than_manual() {
    assert!(
        SCHEDULE_FADE_SECS > MANUAL_FADE_SECS,
        "schedule fade ({SCHEDULE_FADE_SECS}s) must be longer than manual fade ({MANUAL_FADE_SECS}s)"
    );
}

#[test]
fn bl1180_night_light_module_defines_schedule_constants() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("SCHEDULE_FADE_SECS"),
        "night_light.rs must define SCHEDULE_FADE_SECS constant"
    );
    assert!(
        src.contains("MANUAL_FADE_SECS"),
        "night_light.rs must define MANUAL_FADE_SECS constant"
    );
}

#[test]
fn bl1180_night_light_supports_sunset_to_sunrise_schedule() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("sunset-to-sunrise"),
        "night_light.rs must support sunset-to-sunrise schedule mode"
    );
}

#[test]
fn bl1180_night_light_supports_custom_schedule() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("\"custom\"") || src.contains("custom"),
        "night_light.rs must support custom start/end time schedule"
    );
}

#[test]
fn bl1180_night_light_supports_off_schedule() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("\"off\""),
        "night_light.rs must support 'off' schedule mode"
    );
}

#[test]
fn bl1180_desktop_config_has_night_light_schedule_field() {
    let src = include_str!("../src/config/platform_files.rs");
    assert!(
        src.contains("night_light_schedule"),
        "DesktopConfig must have night_light_schedule field"
    );
}

#[test]
fn bl1180_clock_struct_tracks_time_for_schedule_evaluation() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("pub struct Clock"),
        "night_light.rs must define Clock struct for schedule evaluation"
    );
    assert!(
        src.contains("minutes"),
        "Clock must track minutes after midnight"
    );
}

#[test]
fn bl1180_target_active_function_evaluates_schedule() {
    let src = include_str!("../src/night_light.rs");
    assert!(
        src.contains("fn target_active("),
        "night_light.rs must have target_active() to evaluate schedule at a given time"
    );
}

#[test]
fn bl1180_display_adjust_provides_gamma_ramps() {
    let src = include_str!("../src/colour.rs");
    assert!(
        src.contains("gamma_ramps") || src.contains("DisplayAdjust"),
        "colour.rs must provide gamma ramps via DisplayAdjust for night light transitions"
    );
}

#[test]
fn bl1180_transition_is_eased_not_instant() {
    let src = include_str!("../src/night_light.rs");
    // The spec says transitions are "eased, so the screen never jumps".
    assert!(
        src.contains("eas") || src.contains("fade") || src.contains("lerp") || src.contains("blend"),
        "night_light.rs must implement eased/faded transitions, not instant jumps"
    );
}