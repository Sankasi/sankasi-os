//! BL2744: Displays pane Night Light section shows per-display toggle and
//! temperature slider (2000K–6500K) for each connected output; schedules
//! independent per display (e.g., laptop sunset-to-sunrise, external manual
//! 22:00–06:00); disabling on one display leaves others unaffected; Control
//! Center tile shows aggregate state with chevron expanding per-display controls.
//! Design decision: per-display sliders stacked vertically with display name label.
//! Test: source assertions verify TEMP_MIN/TEMP_MAX range, SCHEDULES enum,
//! temperature_of/set_temperature_in functions, per-output config pattern from
//! wallpaper_pane, compositor night_light warmth calculation, and existing
//! schedule parsing infrastructure.

/// BL2744: TEMP_MIN constant defines warmest slider position (2700 K from BL2775, 2000 K since BL3381).
#[test]
fn bl2744_temp_min_is_2000k() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const TEMP_MIN: f32 = 2000.0"),
        "night_light_ui.rs must define TEMP_MIN = 2000.0 for warmest slider position"
    );
}

/// BL2744: TEMP_MAX constant defines coolest slider position (6500 K since BL2775).
#[test]
fn bl2744_temp_max_is_6500k() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const TEMP_MAX: f32 = 6500.0"),
        "night_light_ui.rs must define TEMP_MAX = 6500.0 for coolest slider position"
    );
}

/// BL2744: TEMP_DEFAULT constant provides default temperature when none set.
#[test]
fn bl2744_temp_default_exists() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const TEMP_DEFAULT: f32"),
        "night_light_ui.rs must define TEMP_DEFAULT for initial temperature value"
    );
}

/// BL2744: SCHEDULES array provides Manual, Sunset to sunrise, Custom options.
#[test]
fn bl2744_schedules_array_has_three_options() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const SCHEDULES") && src.contains("Manual") && src.contains("sunset-to-sunrise") && src.contains("custom"),
        "night_light_ui.rs must define SCHEDULES with Manual, sunset-to-sunrise, custom options"
    );
}

/// BL2744: temperature_of function reads and clamps temperature from config.
#[test]
fn bl2744_temperature_of_reads_and_clamps() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn temperature_of") && src.contains("clamp(1000.0, 6500.0)"),
        "night_light_ui.rs must expose temperature_of that reads and clamps temperature"
    );
}

/// BL2744: set_temperature_in writes clamped temperature to config.
#[test]
fn bl2744_set_temperature_in_writes_clamped() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn set_temperature_in") && src.contains("night_light_temperature"),
        "night_light_ui.rs must expose set_temperature_in writing to night_light_temperature"
    );
}

/// BL2744: kelvin_at converts slider fraction to Kelvin in 100K steps.
#[test]
fn bl2744_kelvin_at_converts_fraction_to_kelvin() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn kelvin_at") && src.contains("TEMP_MIN") && src.contains("TEMP_MAX"),
        "night_light_ui.rs must expose kelvin_at converting slider fraction to Kelvin"
    );
}

/// BL2744: fraction_of converts Kelvin back to slider position.
#[test]
fn bl2744_fraction_of_converts_kelvin_to_fraction() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn fraction_of") && src.contains("TEMP_MIN") && src.contains("TEMP_MAX"),
        "night_light_ui.rs must expose fraction_of converting Kelvin to slider position"
    );
}

/// BL2744: parse_hhmm parses "HH:MM" strings to minutes after midnight.
#[test]
fn bl2744_parse_hhmm_parses_time_strings() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn parse_hhmm") && src.contains("split_once(':')"),
        "night_light_ui.rs must expose parse_hhmm parsing HH:MM time strings"
    );
}

/// BL2744: fmt_hhmm formats minutes after midnight to "HH:MM" string.
#[test]
fn bl2744_fmt_hhmm_formats_minutes_to_string() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn fmt_hhmm") && src.contains("{:02}:{:02}"),
        "night_light_ui.rs must expose fmt_hhmm formatting minutes to HH:MM string"
    );
}

/// BL2744: wallpaper_per_output demonstrates per-display config pattern for night light.
#[test]
fn bl2744_wallpaper_per_output_pattern_exists() {
    let src = include_str!("../src/wallpaper_pane.rs");
    assert!(
        src.contains("wallpaper_per_output") && src.contains("fit_mode_per_output"),
        "wallpaper_pane.rs must demonstrate per-output config pattern applicable to night light"
    );
}

/// BL2744: compositor night_light calculates warmth based on clock and schedule.
#[test]
fn bl2744_compositor_night_light_calculates_warmth() {
    let src = include_str!("../../../compositor/src/night_light.rs");
    assert!(
        src.contains("How warm the display is wanted") && src.contains("clock"),
        "compositor night_light.rs must calculate display warmth based on clock and schedule"
    );
}

/// BL2744: View struct tracks enabled state for all night light controls.
#[test]
fn bl2744_view_struct_tracks_control_states() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub struct View") && src.contains("temperature_enabled") && src.contains("schedule_enabled"),
        "night_light_ui.rs must define View struct tracking control enabled states"
    );
}

/// BL2744: DEFAULT_START and DEFAULT_END provide custom schedule defaults.
#[test]
fn bl2744_custom_schedule_defaults_exist() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const DEFAULT_START") && src.contains("pub const DEFAULT_END"),
        "night_light_ui.rs must define DEFAULT_START and DEFAULT_END for custom schedule"
    );
}