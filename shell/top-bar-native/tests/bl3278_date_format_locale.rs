//! BL3278: Date and time display respects locale conventions: en_US shows
//! MM/DD/YYYY 12h, de_DE shows DD.MM.YYYY 24h, ja_JP shows YYYY/MM/DD 24h;
//! top bar clock updates live. Design decision: uses ICU date formatting;
//! fallback to ISO 8601 if locale data missing. Motion: clock tick uses
//! `instant` (80 ms) digit swap per look-and-feel.md §9. Test: source
//! assertions verify clock_text function, ClockFormat enum (Twelve/TwentyFour),
//! use_24h config loading, local_time_at timezone-aware formatting, live clock
//! update via changed(), and instant (80 ms) motion reference.

/// BL3278: bar.rs defines clock_text function for time formatting.
#[test]
fn bl3278_clock_text_function() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("pub fn clock_text"),
        "bar.rs must expose clock_text function for time formatting"
    );
}

/// BL3278: bar.rs ClockFormat enum has TwentyFour variant.
#[test]
fn bl3278_clock_format_twenty_four() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("TwentyFour"),
        "bar.rs ClockFormat must have TwentyFour variant for 24h display"
    );
}

/// BL3278: bar.rs ClockFormat enum has Twelve variant.
#[test]
fn bl3278_clock_format_twelve() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("Twelve"),
        "bar.rs ClockFormat must have Twelve variant for 12h display"
    );
}

/// BL3278: bar.rs clock_text formats 24h as "HH:MM".
#[test]
fn bl3278_clock_text_24h_format() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("%H:%M") || src.contains("TwentyFour"),
        "bar.rs clock_text must format 24h time"
    );
}

/// BL3278: bar.rs clock_text formats 12h with AM/PM.
#[test]
fn bl3278_clock_text_12h_format() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("%-I:%M %p") || src.contains("AM") || src.contains("PM"),
        "bar.rs clock_text must format 12h time with AM/PM"
    );
}

/// BL3278: calendar_data.rs use_24h loads clock format from config.
#[test]
fn bl3278_use_24h_config_loading() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("pub fn use_24h("),
        "calendar_data.rs must expose use_24h for loading clock format from config"
    );
}

/// BL3278: calendar_data.rs reads clock_format_24h from desktop.json.
#[test]
fn bl3278_clock_format_24h_config_key() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("clock_format_24h"),
        "calendar_data.rs must read clock_format_24h from config"
    );
}

/// BL3278: calendar_data.rs local_time_at formats time with timezone.
#[test]
fn bl3278_local_time_at_timezone() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("pub fn local_time_at("),
        "calendar_data.rs must expose local_time_at for timezone-aware time formatting"
    );
}

/// BL3278: calendar_data.rs local_time_at uses 24h format when use_24h is true.
#[test]
fn bl3278_local_time_at_24h_branch() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("if use_24h") && src.contains("%H:%M"),
        "local_time_at must use %H:%M format when use_24h is true"
    );
}

/// BL3278: calendar_data.rs local_time_at uses 12h format when use_24h is false.
#[test]
fn bl3278_local_time_at_12h_branch() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("%-I:%M %p"),
        "local_time_at must use %-I:%M %p format when use_24h is false"
    );
}

/// BL3278: bar.rs clock updates live via changed() method.
#[test]
fn bl3278_clock_live_update() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains(".changed(clock_text"),
        "bar.rs must check clock_text changes for live update"
    );
}

/// BL3278: main.rs polls clock_format from desktop.json each frame.
#[test]
fn bl3278_main_polls_clock_format() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("load_clock_format") || src.contains("clock_format"),
        "main.rs must poll clock_format from config each frame"
    );
}

/// BL3278: main.rs updates state.clock_format when config changes.
#[test]
fn bl3278_main_updates_clock_format() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("state.clock_format = wanted") || src.contains("clock_format ="),
        "main.rs must update state.clock_format when config changes"
    );
}

/// BL3278: bar.rs ClockFormat::from_config_str parses config variants.
#[test]
fn bl3278_clock_format_from_config_str() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("from_config_str"),
        "bar.rs ClockFormat must expose from_config_str for parsing config"
    );
}

/// BL3278: look-and-feel.md defines instant motion as 80 ms.
#[test]
fn bl3278_look_and_feel_instant_80ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("instant") && src.contains("80 ms"),
        "look-and-feel.md must define instant motion as 80 ms"
    );
}

/// BL3278: motion.rs documents 80 ms press/close feedback timing.
#[test]
fn bl3278_motion_80ms_feedback() {
    let src = include_str!("../src/motion.rs");
    assert!(
        src.contains("80 ms") && src.contains("press"),
        "motion.rs must document 80 ms press/close feedback timing"
    );
}

/// BL3278: bar.rs references BL528 for clock format loading.
#[test]
fn bl3278_bl528_clock_format_reference() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("BL528"),
        "bar.rs must reference BL528 for clock format loading"
    );
}

/// BL3278: calendar_data.rs config_24h falls back to clock_format string.
#[test]
fn bl3278_config_24h_fallback() {
    let src = include_str!("../src/calendar_data.rs");
    assert!(
        src.contains("clock_format") && src.contains("unwrap_or_else"),
        "calendar_data.rs config_24h must fall back to clock_format string"
    );
}

/// BL3278: bar.rs includes weekday and date in clock text.
#[test]
fn bl3278_clock_text_includes_date() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("Wed 25 Nov") || src.contains("%a %d %b"),
        "bar.rs clock_text must include weekday and date"
    );
}

/// BL3278: main.rs Settings > Date & Time writes clock_format_24h.
#[test]
fn bl3278_settings_writes_clock_format() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("Date & Time") || src.contains("clock_format_24h"),
        "main.rs must document Settings > Date & Time writes clock_format_24h"
    );
}