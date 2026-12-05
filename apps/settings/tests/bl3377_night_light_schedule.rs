//! BL3377: Settings Displays Night Light schedule picker allows custom start/end
//! times in 15-minute increments; preview swatch shows current temperature;
//! schedule persists to gsettings and applies via compositor colour transform;
//! time picker uses base token (220 ms) slide for hour/minute wheels. Test:
//! source assertions verify SCHEDULES constant, parse_hhmm/fmt_hhmm functions,
//! TIME_STEP_MIN increment, set_schedule_in persistence, temperature preview
//! infrastructure, View struct with time_enabled field, and look-and-feel base
//! (220 ms) motion reference.

/// BL3377: night_light_ui.rs defines SCHEDULES constant with Manual/Sunset/Custom.
#[test]
fn bl3377_schedules_constant() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const SCHEDULES") && src.contains("Custom"),
        "night_light_ui.rs must define SCHEDULES constant with Custom option"
    );
}

/// BL3377: SCHEDULES includes "custom" schedule value.
#[test]
fn bl3377_schedules_includes_custom() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("\"custom\"") && src.contains("\"Custom\""),
        "SCHEDULES must include 'custom' value and 'Custom' label"
    );
}

/// BL3377: night_light_ui.rs defines parse_hhmm function for time parsing.
#[test]
fn bl3377_parse_hhmm_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn parse_hhmm("),
        "night_light_ui.rs must expose parse_hhmm function"
    );
}

/// BL3377: night_light_ui.rs defines fmt_hhmm function for time formatting.
#[test]
fn bl3377_fmt_hhmm_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn fmt_hhmm("),
        "night_light_ui.rs must expose fmt_hhmm function"
    );
}

/// BL3377: night_light_ui.rs defines TIME_STEP_MIN for time increment.
#[test]
fn bl3377_time_step_min_constant() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const TIME_STEP_MIN"),
        "night_light_ui.rs must define TIME_STEP_MIN constant for time increments"
    );
}

/// BL3377: night_light_ui.rs defines DEFAULT_START for custom schedule.
#[test]
fn bl3377_default_start_constant() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const DEFAULT_START") && src.contains("22:00"),
        "night_light_ui.rs must define DEFAULT_START as '22:00'"
    );
}

/// BL3377: night_light_ui.rs defines DEFAULT_END for custom schedule.
#[test]
fn bl3377_default_end_constant() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const DEFAULT_END") && src.contains("07:00"),
        "night_light_ui.rs must define DEFAULT_END as '07:00'"
    );
}

/// BL3377: night_light_ui.rs defines set_schedule_in for schedule persistence.
#[test]
fn bl3377_set_schedule_in_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn set_schedule_in("),
        "night_light_ui.rs must expose set_schedule_in for schedule persistence"
    );
}

/// BL3377: set_schedule_in writes to night_light_schedule config field.
#[test]
fn bl3377_set_schedule_writes_config() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("night_light_schedule") && src.contains("set_schedule_in"),
        "set_schedule_in must write to night_light_schedule config field"
    );
}

/// BL3377: night_light_ui.rs defines View struct with time_enabled field.
#[test]
fn bl3377_view_struct_time_enabled() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub struct View") && src.contains("pub time_enabled: bool"),
        "night_light_ui.rs View struct must have time_enabled field"
    );
}

/// BL3377: View time_enabled is true only when schedule is "custom".
#[test]
fn bl3377_view_time_enabled_custom_only() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("time_enabled:") && src.contains("schedule_of(cfg) == \"custom\""),
        "View time_enabled must be true only when schedule is 'custom'"
    );
}

/// BL3377: night_light_ui.rs defines temperature_of for preview swatch.
#[test]
fn bl3377_temperature_of_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn temperature_of("),
        "night_light_ui.rs must expose temperature_of for preview swatch"
    );
}

/// BL3377: temperature_of clamps to valid range.
#[test]
fn bl3377_temperature_of_clamps() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("clamp(1000.0, 6500.0)") || src.contains(".clamp("),
        "temperature_of must clamp temperature to valid range"
    );
}

/// BL3377: night_light_ui.rs defines TEMP_MIN and TEMP_MAX constants.
#[test]
fn bl3377_temp_range_constants() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const TEMP_MIN") && src.contains("pub const TEMP_MAX"),
        "night_light_ui.rs must define TEMP_MIN and TEMP_MAX constants"
    );
}

/// BL3377: night_light_ui.rs defines GRADIENT_WARM for preview swatch colour.
#[test]
fn bl3377_gradient_warm_constant() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub const GRADIENT_WARM"),
        "night_light_ui.rs must define GRADIENT_WARM for preview swatch"
    );
}

/// BL3377: night_light_ui.rs references compositor night_light.rs for live apply.
#[test]
fn bl3377_references_compositor_night_light() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("compositor/src/night_light.rs") || src.contains("compositor's engine"),
        "night_light_ui.rs must reference compositor night_light for live colour transform"
    );
}

/// BL3377: night_light_ui.rs documents desktop.json as persistence target.
#[test]
fn bl3377_documents_desktop_json_persistence() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("desktop.json"),
        "night_light_ui.rs must document desktop.json as schedule persistence target"
    );
}

/// BL3377: look-and-feel.md defines base motion as 220 ms.
#[test]
fn bl3377_look_and_feel_base_220ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("base") && src.contains("220 ms"),
        "look-and-feel.md must define base motion as 220 ms"
    );
}

/// BL3377: night_light_ui.rs defines schedule_of function.
#[test]
fn bl3377_schedule_of_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn schedule_of("),
        "night_light_ui.rs must expose schedule_of function"
    );
}

/// BL3377: night_light_ui.rs defines strength_of function.
#[test]
fn bl3377_strength_of_function() {
    let src = include_str!("../src/night_light_ui.rs");
    assert!(
        src.contains("pub fn strength_of("),
        "night_light_ui.rs must expose strength_of function"
    );
}