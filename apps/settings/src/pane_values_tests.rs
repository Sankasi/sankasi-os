use super::*;

fn at(h: u32, mi: u32) -> Moment {
    // Sunday 29 November 2026
    Moment { year: 2026, month: 11, day: 29, hour: h, minute: mi, second: 7, weekday: 0, yday: 333, zone: "UTC".into(), utc_offset_secs: 0 }
}

#[test]
fn bl2626_the_sliders_have_their_ranges_steps_and_defaults() {
    assert_eq!((POINTER_SPEED.min, POINTER_SPEED.max, POINTER_SPEED.step, POINTER_SPEED.default), (0.1, 3.0, 0.1, 1.0));
    assert_eq!((DOUBLE_CLICK_MS.min, DOUBLE_CLICK_MS.max, DOUBLE_CLICK_MS.step), (200.0, 800.0, 50.0));
    assert_eq!(POINTER_SPEED.positions(), 30);
    assert_eq!(DOUBLE_CLICK_MS.positions(), 13);
    assert_eq!(POINTER_SPEED.quantize(2.54), 2.5);
    assert_eq!(POINTER_SPEED.quantize(0.0), 0.1, "below the range");
    assert_eq!(POINTER_SPEED.quantize(9.0), 3.0, "above the range");
    assert_eq!(POINTER_SPEED.quantize(f64::NAN), 1.0, "not a number: the default");
    assert_eq!(POINTER_SPEED.quantize(0.30000000000000004), 0.3, "no drift");
    assert_eq!(DOUBLE_CLICK_MS.quantize(412.0), 400.0);
    assert_eq!(DOUBLE_CLICK_MS.quantize(430.0), 450.0);
    assert_eq!(DOUBLE_CLICK_MS.quantize(5000.0), 800.0);
}

#[test]
fn bl2626_pointer_speed_scales_motion_in_proportion() {
    let speed = POINTER_SPEED.quantize(2.5);
    assert_eq!(speed, 2.5);
    assert_eq!(scale_motion(4.0, -2.0, speed), (10.0, -5.0));
    let (a, b) = (scale_motion(10.0, 10.0, 1.0), scale_motion(10.0, 10.0, 2.5));
    assert!((b.0 / a.0 - 2.5).abs() < 1e-9 && (b.1 / a.1 - 2.5).abs() < 1e-9, "2.5 moves 2.5 times as far as 1.0");
    // libinput's own offset: flat at 1.0, fastest at 3.0, slowest at 0.1
    assert_eq!(libinput_offset(1.0), 0.0);
    assert_eq!(libinput_offset(3.0), 1.0);
    assert!((libinput_offset(0.1) + 1.0).abs() < 1e-9);
    assert!(libinput_offset(2.0) > 0.0 && libinput_offset(0.5) < 0.0);
}

#[test]
fn bl2626_disable_while_typing_ignores_the_touchpad_for_a_moment_after_a_key() {
    let t0 = Instant::now();
    let mut g = TypingGuard::new(true);
    assert!(g.touch_allowed(t0), "no key yet");
    g.key(t0);
    assert!(!g.touch_allowed(t0 + Duration::from_millis(100)), "typing: the touch is ignored");
    // BL3114 shortened the hold from 500 ms to 300 ms
    assert!(!g.touch_allowed(t0 + Duration::from_millis(299)));
    assert!(g.touch_allowed(t0 + Duration::from_millis(300)), "300 ms after the last key it works again");
    g.key(t0 + Duration::from_millis(600));
    assert!(!g.touch_allowed(t0 + Duration::from_millis(700)), "each key starts the hold again");
    let mut off = TypingGuard::new(false);
    off.key(t0);
    assert!(off.touch_allowed(t0 + Duration::from_millis(10)), "switched off: always allowed");
}

#[test]
fn bl2629_the_clock_format_choices_and_their_patterns() {
    assert_eq!(ClockFormat::ALL.map(|f| f.label()), ["System default", "24-hour", "12-hour AM/PM", "Custom"]);
    for f in ClockFormat::ALL {
        assert_eq!(ClockFormat::from_id(f.id()), f);
    }
    assert_eq!(ClockFormat::from_id("junk"), ClockFormat::System);
    assert_eq!(ClockFormat::H24.pattern("", false), "%H:%M");
    assert_eq!(ClockFormat::H12.pattern("", true), "%I:%M %p");
    assert_eq!(ClockFormat::Custom.pattern("%a %d %b %H:%M", true), "%a %d %b %H:%M");
    assert_eq!(ClockFormat::System.pattern("", true), "%H:%M");
    assert_eq!(ClockFormat::System.pattern("", false), "%I:%M %p");
}

#[test]
fn bl2629_strftime_gives_the_preview_of_a_custom_pattern() {
    assert_eq!(preview("%a %d %b %H:%M", &at(14, 5)).unwrap(), "Sun 29 Nov 14:05", "the row's example");
    assert_eq!(preview("%Y-%m-%d %I:%M %p", &at(14, 5)).unwrap(), "2026-11-29 02:05 PM", "the row's test pattern");
    assert_eq!(preview("%I:%M %p", &at(0, 9)).unwrap(), "12:09 AM", "midnight is 12 AM");
    assert_eq!(preview("%I %p", &at(12, 0)).unwrap(), "12 PM", "noon is 12 PM");
    assert_eq!(preview("%A %B %e, %y %j %% %T %z", &at(9, 30)).unwrap(), "Sunday November 29, 26 333 % 09:30:07 +0000");
    assert!(preview("%Q", &at(1, 1)).unwrap_err().contains("%Q"), "an unknown specifier is named");
    assert!(preview("", &at(1, 1)).is_err() && preview("abc %", &at(1, 1)).is_err());
}

#[test]
fn bl2629_the_preview_is_recomputed_300_ms_after_the_last_keystroke() {
    let t0 = Instant::now();
    let mut d = Debounce::default();
    assert!(!d.due(t0), "nothing typed");
    d.typed(t0);
    assert!(!d.due(t0 + Duration::from_millis(299)));
    d.typed(t0 + Duration::from_millis(200));
    assert!(!d.due(t0 + Duration::from_millis(499)), "a keystroke starts the wait again");
    assert!(d.due(t0 + Duration::from_millis(500)));
    assert!(!d.due(t0 + Duration::from_millis(900)), "due once");
    assert_eq!(PREVIEW_DEBOUNCE, Duration::from_millis(300));
}

#[test]
fn bl2629_the_ntp_server_field_takes_host_names() {
    assert_eq!(DEFAULT_NTP_SERVER, "pool.ntp.org");
    for ok in ["pool.ntp.org", "time.example.com", "10.10.0.1", "ntp-1.local"] {
        assert!(valid_ntp_server(ok), "{ok}");
    }
    for bad in ["", " ", "a b", "-x.org", "x..org", "ntp://x", "x_y.org"] {
        assert!(!valid_ntp_server(bad), "{bad:?}");
    }
}

#[test]
fn bl2629_a_local_moment_has_the_zone_offset_it_reports() {
    let m = Moment::local(1_800_000_000);
    assert!(m.month >= 1 && m.month <= 12 && m.day >= 1 && m.hour < 24 && m.weekday < 7);
    assert_eq!(strftime("%F", &m).unwrap().len(), 10);
}

// ---- BL3114: Three-segment sensitivity and DWT 300 ms re-enable ----------------------------------------

use super::{SensitivitySegment, SEGMENT_SNAP_MS, DWT_REENABLE_MS};

/// BL3114: three segments exist in order Low, Medium, High.
#[test]
fn bl3114_sensitivity_segments_are_low_medium_high() {
    assert_eq!(SensitivitySegment::ALL.len(), 3);
    assert_eq!(SensitivitySegment::ALL[0], SensitivitySegment::Low);
    assert_eq!(SensitivitySegment::ALL[1], SensitivitySegment::Medium);
    assert_eq!(SensitivitySegment::ALL[2], SensitivitySegment::High);
}

/// BL3114: each segment maps to a distinct multiplier (Low < Medium < High).
#[test]
fn bl3114_segment_multipliers_are_ordered() {
    let low = SensitivitySegment::Low.multiplier();
    let med = SensitivitySegment::Medium.multiplier();
    let high = SensitivitySegment::High.multiplier();
    assert!(low < med, "BL3114: Low ({low}) must be less than Medium ({med})");
    assert!(med < high, "BL3114: Medium ({med}) must be less than High ({high})");
    assert_eq!(med, 1.0, "BL3114: Medium must be 1.0 (default)");
}

/// BL3114: from_continuous maps values to the correct segment.
#[test]
fn bl3114_from_continuous_maps_correctly() {
    assert_eq!(SensitivitySegment::from_continuous(0.1), SensitivitySegment::Low);
    assert_eq!(SensitivitySegment::from_continuous(0.5), SensitivitySegment::Low);
    assert_eq!(SensitivitySegment::from_continuous(0.74), SensitivitySegment::Low);
    assert_eq!(SensitivitySegment::from_continuous(0.75), SensitivitySegment::Medium);
    assert_eq!(SensitivitySegment::from_continuous(1.0), SensitivitySegment::Medium);
    assert_eq!(SensitivitySegment::from_continuous(1.49), SensitivitySegment::Medium);
    assert_eq!(SensitivitySegment::from_continuous(1.5), SensitivitySegment::High);
    assert_eq!(SensitivitySegment::from_continuous(2.0), SensitivitySegment::High);
    assert_eq!(SensitivitySegment::from_continuous(3.0), SensitivitySegment::High);
}

/// BL3114: segment index round-trips correctly.
#[test]
fn bl3114_segment_index_round_trips() {
    for seg in SensitivitySegment::ALL {
        assert_eq!(SensitivitySegment::from_index(seg.index()), seg);
    }
}

/// BL3114: segment snap duration is 80 ms per look-and-feel.md §9 instant token.
#[test]
fn bl3114_segment_snap_is_80ms() {
    assert_eq!(SEGMENT_SNAP_MS, 80, "BL3114: segment snap must be 80 ms (instant token)");
}

/// BL3114: DWT re-enable delay is 300 ms.
#[test]
fn bl3114_dwt_reenable_is_300ms() {
    assert_eq!(DWT_REENABLE_MS, 300, "BL3114: touchpad must re-enable within 300 ms after typing stops");
}

/// BL3114: TypingGuard default hold is 300 ms so touchpad re-enables within spec.
#[test]
fn bl3114_typing_guard_default_hold_is_300ms() {
    use std::time::Duration;
    let g = TypingGuard::new(true);
    assert_eq!(g.hold, Duration::from_millis(300), "BL3114: TypingGuard hold must be 300 ms");
}

/// BL3114: touchpad re-enables exactly at 300 ms after last key press.
#[test]
fn bl3114_touchpad_reenables_at_300ms_after_typing() {
    use std::time::{Duration, Instant};
    let mut g = TypingGuard::new(true);
    let t0 = Instant::now();
    g.key(t0);
    // At 299 ms: still blocked.
    assert!(!g.touch_allowed(t0 + Duration::from_millis(299)), "BL3114: touchpad must be blocked at 299 ms");
    // At 300 ms: re-enabled.
    assert!(g.touch_allowed(t0 + Duration::from_millis(300)), "BL3114: touchpad must re-enable at 300 ms");
}

/// BL3114: disabled DWT always allows touch regardless of recent key presses.
#[test]
fn bl3114_disabled_dwt_allows_touch_immediately() {
    use std::time::Instant;
    let mut g = TypingGuard::new(false);
    let t0 = Instant::now();
    g.key(t0);
    assert!(g.touch_allowed(t0), "BL3114: disabled DWT must allow touch immediately after key press");
}

/// BL3114: each segment has a non-empty human-readable label.
#[test]
fn bl3114_segment_labels_are_non_empty() {
    for seg in SensitivitySegment::ALL {
        assert!(!seg.label().is_empty(), "BL3114: {:?} label must not be empty", seg);
    }
}

// ── BL3379: Mouse acceleration toggle and curve slider ──────────────────────

use crate::pane_values::{
    accel_preview_cursor_distance, accel_profile_name, ACCEL_FACTOR, ACCEL_PREVIEW_FAST_MS,
    ACCEL_PREVIEW_PHYSICAL_PX,
};

#[test]
fn bl3379_accel_factor_range_is_0_to_2_step_0_1() {
    assert_eq!(ACCEL_FACTOR.min, 0.0, "BL3379: min must be 0.0");
    assert_eq!(ACCEL_FACTOR.max, 2.0, "BL3379: max must be 2.0");
    assert_eq!(ACCEL_FACTOR.step, 0.1, "BL3379: step must be 0.1");
    assert_eq!(ACCEL_FACTOR.default, 1.0, "BL3379: default must be 1.0");
}

#[test]
fn bl3379_preview_fast_token_is_140ms() {
    assert_eq!(
        ACCEL_PREVIEW_FAST_MS, 140,
        "BL3379: preview animation must use fast token (140 ms)"
    );
}

#[test]
fn bl3379_preview_physical_px_is_378() {
    assert_eq!(
        ACCEL_PREVIEW_PHYSICAL_PX, 378.0,
        "BL3379: reference physical movement must be 378 px (10 cm at 96 dpi)"
    );
}

#[test]
fn bl3379_factor_0_5_travels_half_distance_vs_factor_1_0() {
    let d_half = accel_preview_cursor_distance(0.5, true, 1.0);
    let d_full = accel_preview_cursor_distance(1.0, true, 1.0);
    assert!(
        (d_half - d_full / 2.0).abs() < 1.0,
        "BL3379: factor 0.5 must travel half the distance of factor 1.0 ({} vs {})",
        d_half,
        d_full
    );
}

#[test]
fn bl3379_factor_2_0_travels_double_distance_vs_factor_1_0() {
    let d_double = accel_preview_cursor_distance(2.0, true, 1.0);
    let d_full = accel_preview_cursor_distance(1.0, true, 1.0);
    assert!(
        (d_double - d_full * 2.0).abs() < 1.0,
        "BL3379: factor 2.0 must travel double the distance of factor 1.0 ({} vs {})",
        d_double,
        d_full
    );
}

#[test]
fn bl3379_disabled_accel_ignores_factor() {
    let d_low = accel_preview_cursor_distance(0.1, false, 1.0);
    let d_high = accel_preview_cursor_distance(2.0, false, 1.0);
    assert!(
        (d_low - d_high).abs() < f64::EPSILON,
        "BL3379: disabled accel must ignore factor ({} vs {})",
        d_low,
        d_high
    );
}

#[test]
fn bl3379_accel_profile_adaptive_when_enabled() {
    assert_eq!(
        accel_profile_name(true),
        "adaptive",
        "BL3379: enabled accel must use 'adaptive' profile"
    );
}

#[test]
fn bl3379_accel_profile_flat_when_disabled() {
    assert_eq!(
        accel_profile_name(false),
        "flat",
        "BL3379: disabled accel must use 'flat' profile"
    );
}

#[test]
fn bl3379_quantize_snaps_to_0_1_steps() {
    assert_eq!(ACCEL_FACTOR.quantize(0.55), 0.6, "BL3379: 0.55 must snap to 0.6");
    assert_eq!(ACCEL_FACTOR.quantize(1.04), 1.0, "BL3379: 1.04 must snap to 1.0");
    assert_eq!(ACCEL_FACTOR.quantize(0.0), 0.0, "BL3379: 0.0 must stay 0.0");
    assert_eq!(ACCEL_FACTOR.quantize(2.0), 2.0, "BL3379: 2.0 must stay 2.0");
    assert_eq!(ACCEL_FACTOR.quantize(3.0), 2.0, "BL3379: 3.0 must clamp to 2.0");
    assert_eq!(ACCEL_FACTOR.quantize(-1.0), 0.0, "BL3379: -1.0 must clamp to 0.0");
}
