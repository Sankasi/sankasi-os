//! BL2629: the top bar's clock follows Settings > Date & Time: the format choice and the custom strftime pattern in desktop.json.
use chrono::TimeZone;
use crate::bar::{clock_text, set_custom_pattern, valid_pattern, ClockFormat, CLOCK_POLL_MS};
use crate::state::{clock_format_in, json_string};
use std::sync::Mutex;

/// The custom pattern is process wide: one test at a time.
static ONE: Mutex<()> = Mutex::new(());

fn at() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc.with_ymd_and_hms(2026, 11, 25, 14, 30, 0).unwrap()
}

fn with_config<R>(json: &str, f: impl FnOnce(crate::bar::ClockFormat) -> R) -> R {
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let r = f(clock_format_in(json));
    set_custom_pattern(None);
    r
}

#[test]
fn bl2629_the_four_formats_are_read_from_desktop_json() {
    assert_eq!(with_config(r#"{"clock_format": "24h", "clock_format_24h": false}"#, |f| f), ClockFormat::TwentyFour, "the choice wins over the boolean");
    assert_eq!(with_config(r#"{"clock_format": "12h", "clock_format_24h": true}"#, |f| f), ClockFormat::Twelve);
    assert_eq!(with_config(r#"{"clock_format": "system", "clock_format_24h": false}"#, |f| f), ClockFormat::Twelve, "system follows the locale's answer");
    assert_eq!(with_config(r#"{"clock_format": "system", "clock_format_24h": true}"#, |f| f), ClockFormat::TwentyFour);
    assert_eq!(with_config(r#"{"clock_format_24h": false}"#, |f| f), ClockFormat::Twelve, "an older file with only the boolean still works");
    // BL5175 (reopened): the owner preference is 12-hour, so with no setting the default is Twelve
    assert_eq!(with_config("{}", |f| f), ClockFormat::Twelve);
}

#[test]
fn bl2629_a_custom_pattern_is_what_the_clock_shows() {
    let json = r#"{"clock_format": "custom", "clock_custom": "%Y-%m-%d %I:%M %p"}"#;
    let (fmt, text) = with_config(json, |f| (f, clock_text(&at(), f)));
    assert_eq!(fmt, ClockFormat::Custom);
    assert_eq!(text, "2026-11-25 02:30 PM", "the pattern of the row's own test");
    let text = with_config(r#"{"clock_format": "custom", "clock_custom": "%a %d %b %H:%M"}"#, |f| clock_text(&at(), f));
    // Custom strftime patterns are user-specified and unaffected by BL4399/BL5144 default format change
    assert_eq!(text, "Wed 25 Nov 14:30");
    // a pattern chrono cannot format never reaches the bar: the 24-hour form instead
    let (fmt, text) = with_config(r#"{"clock_format": "custom", "clock_custom": "%Q broken"}"#, |f| (f, clock_text(&at(), f)));
    assert_ne!(fmt, ClockFormat::Custom);
    // BL5175 (reopened): an invalid custom pattern falls back to the default format, which is 12-hour
    // BL5144: default clock mode is TimeOnly — time only, no date
    assert_eq!(text, "2:30 PM");
    assert!(!valid_pattern("%Q") && !valid_pattern("") && valid_pattern("%H:%M"));
}

#[test]
fn bl2629_a_change_shows_within_500_ms_and_json_strings_read_escapes() {
    assert!(CLOCK_POLL_MS < 500, "the bar looks every {CLOCK_POLL_MS} ms");
    assert_eq!(json_string(r#"{"a": 1, "clock_custom": "x \"y\" \\ z", "b": 2}"#, "clock_custom").as_deref(), Some("x \"y\" \\ z"));
    assert_eq!(json_string(r#"{"clock_format_24h": true}"#, "clock_format"), None, "the longer key is not this one");
    assert_eq!(json_string("{}", "clock_format"), None);
}
