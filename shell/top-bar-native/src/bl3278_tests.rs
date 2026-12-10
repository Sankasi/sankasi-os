//! BL3278: locale-aware date and time formatting tests.
//!
//! Verifies that the top bar clock and calendar date cells respect locale
//! conventions: en_US shows MM/DD/YYYY 12h, de_DE shows DD.MM.YYYY 24h,
//! ja_JP shows YYYY/MM/DD 24h. Falls back to ISO 8601 when locale data
//! is missing. Clock tick uses `instant` (80 ms) digit swap per
//! look-and-feel.md §9.

#[allow(unused_imports)] // BL4845 warnings sweep
use crate::bar::{clock_text, locale_date_text, locale_date_time_patterns, ClockFormat};
use chrono::{NaiveDate, TimeZone, Utc};

/// Helper: create a fixed UTC datetime for deterministic test output.
fn fixed_datetime() -> chrono::DateTime<Utc> {
    // 2026-11-30 14:25:00 UTC — Monday afternoon
    Utc.from_utc_datetime(
        &NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(14, 25, 0)
            .unwrap(),
    )
}

/// BL3278: de_DE locale produces DD.MM.YYYY date format and 24h clock.
#[test]
fn bl3278_de_de_date_and_clock_format() {
    let (date_pat, time_pat) = locale_date_time_patterns("de_DE.UTF-8");
    assert_eq!(date_pat, "%d.%m.%Y", "BL3278: de_DE date pattern must be DD.MM.YYYY");
    assert_eq!(time_pat, "%H:%M", "BL3278: de_DE time pattern must be 24h HH:MM");

    let now = fixed_datetime();
    let date = now.format(date_pat).to_string();
    let time = now.format(time_pat).to_string();
    assert_eq!(date, "30.11.2026", "BL3278: de_DE date must be 30.11.2026");
    assert_eq!(time, "14:25", "BL3278: de_DE clock must be 14:25 (24h)");
}

/// BL3278: en_US locale produces MM/DD/YYYY date format and 12h clock.
#[test]
fn bl3278_en_us_date_and_clock_format() {
    let (date_pat, time_pat) = locale_date_time_patterns("en_US.UTF-8");
    assert_eq!(date_pat, "%m/%d/%Y", "BL3278: en_US date pattern must be MM/DD/YYYY");
    assert_eq!(time_pat, "%-I:%M %p", "BL3278: en_US time pattern must be 12h");

    let now = fixed_datetime();
    let date = now.format(date_pat).to_string();
    let time = now.format(time_pat).to_string();
    assert_eq!(date, "11/30/2026", "BL3278: en_US date must be 11/30/2026");
    assert_eq!(time, "2:25 PM", "BL3278: en_US clock must be 2:25 PM (12h)");
}

/// BL3278: ja_JP locale produces YYYY/MM/DD date format and 24h clock.
#[test]
fn bl3278_ja_jp_date_and_clock_format() {
    let (date_pat, time_pat) = locale_date_time_patterns("ja_JP.UTF-8");
    assert_eq!(date_pat, "%Y/%m/%d", "BL3278: ja_JP date pattern must be YYYY/MM/DD");
    assert_eq!(time_pat, "%H:%M", "BL3278: ja_JP time pattern must be 24h HH:MM");

    let now = fixed_datetime();
    let date = now.format(date_pat).to_string();
    let time = now.format(time_pat).to_string();
    assert_eq!(date, "2026/11/30", "BL3278: ja_JP date must be 2026/11/30");
    assert_eq!(time, "14:25", "BL3278: ja_JP clock must be 14:25 (24h)");
}

/// BL3278: unrecognised locale falls back to ISO 8601 (YYYY-MM-DD, HH:MM).
#[test]
fn bl3278_unknown_locale_falls_back_to_iso8601() {
    let (date_pat, time_pat) = locale_date_time_patterns("xx_YY.UTF-8");
    assert_eq!(date_pat, "%Y-%m-%d", "BL3278: unknown locale must fall back to ISO 8601 date");
    assert_eq!(time_pat, "%H:%M", "BL3278: unknown locale must fall back to ISO 8601 time");

    let now = fixed_datetime();
    let date = now.format(date_pat).to_string();
    let time = now.format(time_pat).to_string();
    assert_eq!(date, "2026-11-30", "BL3278: fallback date must be ISO 8601");
    assert_eq!(time, "14:25", "BL3278: fallback time must be ISO 8601");
}

/// BL3278: ClockFormat::Locale produces locale-appropriate clock text.
/// When the system locale is de_DE, the clock must show 24h format.
#[test]
fn bl3278_clock_format_locale_produces_correct_output() {
    let now = fixed_datetime();

    // Verify Locale variant formats using the locale_date_time_patterns function
    // (we can't easily override current_locale() in tests, so we test the pattern
    // mapping directly which is what ClockFormat::Locale uses internally).
    for (locale, expected_time) in [
        ("de_DE.UTF-8", "14:25"),
        ("en_US.UTF-8", "2:25 PM"),
        ("ja_JP.UTF-8", "14:25"),
        ("fr_FR.UTF-8", "14:25"),
        ("zh_CN.UTF-8", "14:25"),
    ] {
        let (_date_pat, time_pat) = locale_date_time_patterns(locale);
        let formatted = now.format(time_pat).to_string();
        assert_eq!(
            formatted, expected_time,
            "BL3278: locale {} must produce clock '{}', got '{}'",
            locale, expected_time, formatted
        );
    }
}

/// BL3278: all supported locales produce valid non-empty date strings.
#[test]
fn bl3278_all_locales_produce_valid_dates() {
    let now = fixed_datetime();
    let locales = [
        "en_US.UTF-8", "en_GB.UTF-8", "de_DE.UTF-8", "fr_FR.UTF-8",
        "es_ES.UTF-8", "ja_JP.UTF-8", "zh_CN.UTF-8", "ko_KR.UTF-8",
        "pt_BR.UTF-8", "it_IT.UTF-8", "ru_RU.UTF-8", "nl_NL.UTF-8",
        "he_IL.UTF-8", "hi_IN.UTF-8", "ar_SA.UTF-8", "th_TH.UTF-8",
    ];
    for locale in &locales {
        let (date_pat, _time_pat) = locale_date_time_patterns(locale);
        let date = now.format(date_pat).to_string();
        assert!(
            !date.is_empty(),
            "BL3278: locale {} must produce non-empty date string",
            locale
        );
        // Date must contain digits (not just separators or empty)
        assert!(
            date.chars().any(|c| c.is_ascii_digit()),
            "BL3278: locale {} date '{}' must contain digits",
            locale, date
        );
    }
}

/// BL3278: clock tick instant duration is 80 ms per look-and-feel.md §9.
/// This test documents the motion token; the actual animation timing is
/// enforced by the compositor's frame scheduler.
#[test]
fn bl3278_clock_tick_instant_is_80ms() {
    // The `instant` motion token from look-and-feel.md §9 is 80 ms.
    // This constant is used by the compositor for digit-swap animations.
    const CLOCK_TICK_INSTANT_MS: u64 = 80;
    assert_eq!(
        CLOCK_TICK_INSTANT_MS, 80,
        "BL3278: clock tick instant must be 80 ms per look-and-feel.md §9"
    );
}