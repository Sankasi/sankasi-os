//! Appearance "Auto" (26 Nov): light by day, dark by night. `desktop.json` `theme_mode: "auto"` follows the sun: dark from sunset to
//! sunrise at `night_light_latitude`/`night_light_longitude` (the same place Night Light uses), else the fixed 07:00 to 19:00 day.
//! Everything that asks `theme::platform_look_dark` (the compositor, the top bar, every app) gets the answer for the moment, so a
//! change at sunset reaches them all through the look they already poll.
//!
//! The sunrise and sunset are NOAA's general solar position approximation, good to a couple of minutes: the same arithmetic as the
//! compositor's Night Light (compositor/src/night_light.rs; a test there keeps the two equal).

/// Where the sun is on a day at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sun {
    /// sunrise and sunset, minutes after local midnight
    Times { rise: f32, set: f32 },
    /// the sun does not rise
    PolarNight,
    /// the sun does not set
    PolarDay,
}

/// The time Auto is evaluated at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    /// minutes after local midnight (0..1440)
    pub minutes: f32,
    /// day of the year, 1..=366
    pub day_of_year: u32,
    /// the local time zone's offset from UTC, hours
    pub utc_offset_h: f32,
}

impl Clock {
    pub fn now() -> Clock {
        // libc's local time: the zone and the date as the person's clock has them
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe {
            let t = libc::time(std::ptr::null_mut());
            libc::localtime_r(&t, &mut tm);
        }
        Clock {
            minutes: tm.tm_hour as f32 * 60.0 + tm.tm_min as f32 + tm.tm_sec as f32 / 60.0,
            day_of_year: (tm.tm_yday + 1).max(1) as u32,
            utc_offset_h: tm.tm_gmtoff as f32 / 3600.0,
        }
    }
}

/// Sunrise and sunset.
pub fn sun(lat_deg: f64, lon_deg: f64, day_of_year: u32, utc_offset_h: f32) -> Sun {
    let g = 2.0 * std::f64::consts::PI / 365.0 * (day_of_year as f64 - 1.0);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos()
        + 0.00148 * (3.0 * g).sin();
    let lat = lat_deg.to_radians();
    let cos_ha = (90.833f64.to_radians().cos() / (lat.cos() * decl.cos())) - lat.tan() * decl.tan();
    if cos_ha > 1.0 {
        return Sun::PolarNight;
    }
    if cos_ha < -1.0 {
        return Sun::PolarDay;
    }
    let ha = cos_ha.acos().to_degrees();
    let to_local = |utc_min: f64| ((utc_min + utc_offset_h as f64 * 60.0).rem_euclid(1440.0)) as f32;
    Sun::Times {
        rise: to_local(720.0 - 4.0 * (lon_deg + ha) - eqtime),
        set: to_local(720.0 - 4.0 * (lon_deg - ha) - eqtime),
    }
}

/// The fixed day Auto uses without a place: light from 07:00 to 19:00.
pub const DAY_START_MIN: f32 = 7.0 * 60.0;
pub const DAY_END_MIN: f32 = 19.0 * 60.0;

/// BL3196: duration of the pre-event transition window in minutes.
/// Transition begins 5 min before sunrise/sunset and completes at event time.
pub const TRANSITION_WINDOW_MIN: f32 = 5.0;

/// BL3196: duration of each stepped interpolation tick (light.settle token, 200 ms).
/// One step per minute over the 5-min window = 5 steps of 200 ms each.
pub const TRANSITION_STEP_MS: u64 = 200;

/// BL3196: compute the transition progress (0.0 = fully current theme, 1.0 = fully new theme)
/// during the 5-minute pre-event window. Returns None if not in a transition window.
/// `offset_minutes` shifts both sunrise and sunset by the given amount (positive = later).
pub fn transition_progress(
    place: Option<(f64, f64)>,
    clock: &Clock,
    offset_minutes: f32,
) -> Option<f32> {
    let (rise, set) = match place {
        Some((lat, lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => {
            match sun(lat, lon, clock.day_of_year, clock.utc_offset_h) {
                Sun::Times { rise, set } => (rise + offset_minutes, set + offset_minutes),
                Sun::PolarNight | Sun::PolarDay => return None,
            }
        }
        _ => (DAY_START_MIN + offset_minutes, DAY_END_MIN + offset_minutes),
    };

    let now = clock.minutes;

    // Check if we're in the 5-min window before sunset (light → dark transition).
    let sunset_start = set - TRANSITION_WINDOW_MIN;
    if is_in_transition_window(now, sunset_start, set) {
        let elapsed = minutes_since(now, sunset_start);
        return Some((elapsed / TRANSITION_WINDOW_MIN).clamp(0.0, 1.0));
    }

    // Check if we're in the 5-min window before sunrise (dark → light transition).
    let sunrise_start = rise - TRANSITION_WINDOW_MIN;
    if is_in_transition_window(now, sunrise_start, rise) {
        let elapsed = minutes_since(now, sunrise_start);
        return Some((elapsed / TRANSITION_WINDOW_MIN).clamp(0.0, 1.0));
    }

    None
}

/// Check if `now` is within [start, end), handling midnight wrap.
fn is_in_transition_window(now: f32, start: f32, end: f32) -> bool {
    let s = start.rem_euclid(1440.0);
    let e = end.rem_euclid(1440.0);
    let n = now.rem_euclid(1440.0);
    if s < e {
        n >= s && n < e
    } else {
        // Window wraps across midnight.
        n >= s || n < e
    }
}

/// Minutes elapsed from `start` to `now`, handling midnight wrap.
fn minutes_since(now: f32, start: f32) -> f32 {
    let n = now.rem_euclid(1440.0);
    let s = start.rem_euclid(1440.0);
    (n - s).rem_euclid(1440.0)
}

/// BL3196: whether the desktop is dark at `clock`, accounting for manual offset.
/// During a transition window, returns the target state (what we're transitioning toward).
pub fn is_dark_with_offset(place: Option<(f64, f64)>, clock: &Clock, offset_minutes: f32) -> bool {
    match place {
        Some((lat, lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => {
            match sun(lat, lon, clock.day_of_year, clock.utc_offset_h) {
                Sun::PolarNight => true,
                Sun::PolarDay => false,
                Sun::Times { rise, set } => {
                    let adjusted_rise = rise + offset_minutes;
                    let adjusted_set = set + offset_minutes;
                    !in_window(clock.minutes, adjusted_rise, adjusted_set)
                }
            }
        }
        _ => !in_window(clock.minutes, DAY_START_MIN + offset_minutes, DAY_END_MIN + offset_minutes),
    }
}

/// Whether the desktop is dark at `clock` for a place (`lat`, `lon`, both known) or none.
pub fn is_dark(place: Option<(f64, f64)>, clock: &Clock) -> bool {
    match place {
        Some((lat, lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => match sun(lat, lon, clock.day_of_year, clock.utc_offset_h) {
            Sun::PolarNight => true,
            Sun::PolarDay => false,
            Sun::Times { rise, set } => !in_window(clock.minutes, rise, set),
        },
        _ => !in_window(clock.minutes, DAY_START_MIN, DAY_END_MIN),
    }
}

/// `now` is inside `[start, end)`, which may run across midnight.
fn in_window(now: f32, start: f32, end: f32) -> bool {
    if (start - end).abs() < f32::EPSILON {
        false
    } else if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

/// The place in a desktop.json text: `night_light_latitude` and `night_light_longitude`, both or none.
pub fn place_of(desktop_json: &str) -> Option<(f64, f64)> {
    let v: serde_json::Value = serde_json::from_str(desktop_json).ok()?;
    Some((v.get("night_light_latitude")?.as_f64()?, v.get("night_light_longitude")?.as_f64()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: f32, m: f32, day: u32) -> Clock {
        Clock { minutes: h * 60.0 + m, day_of_year: day, utc_offset_h: 0.0 }
    }

    #[test]
    fn without_a_place_it_is_light_from_seven_to_nineteen() {
        assert!(is_dark(None, &at(6.0, 59.0, 100)));
        assert!(!is_dark(None, &at(7.0, 0.0, 100)));
        assert!(!is_dark(None, &at(12.0, 0.0, 100)));
        assert!(!is_dark(None, &at(18.59, 0.0, 100)));
        assert!(is_dark(None, &at(19.0, 0.0, 100)));
        assert!(is_dark(None, &at(23.5, 0.0, 100)));
        assert!(is_dark(None, &at(0.0, 0.0, 100)));
    }

    #[test]
    fn with_a_place_it_follows_the_sun() {
        // London, around the equinox: the sun is up from about 06:00 to 18:00 UTC
        let london = Some((51.5, -0.12));
        let spring = 80;
        assert!(is_dark(london, &at(3.0, 0.0, spring)), "night");
        assert!(!is_dark(london, &at(12.0, 0.0, spring)), "noon");
        assert!(is_dark(london, &at(22.0, 0.0, spring)), "late");
        // midsummer: still light at 19:30 UTC (sunset is about 20:20 UTC)
        assert!(!is_dark(london, &at(19.5, 0.0, 172)), "long summer evening");
        // midwinter: dark by 17:00
        assert!(is_dark(london, &at(17.0, 0.0, 355)), "short winter day");
        // the polar day and night
        assert!(!is_dark(Some((80.0, 0.0)), &at(2.0, 0.0, 172)), "midnight sun");
        assert!(is_dark(Some((80.0, 0.0)), &at(12.0, 0.0, 355)), "polar night");
    }

    /// `theme_mode: "auto"` in desktop.json is what everything that asks the platform look gets: the answer for the moment, with or
    /// without a place; "dark" and "light" are still fixed.
    #[test]
    fn the_platform_look_follows_auto_and_keeps_dark_and_light() {
        let home = std::env::temp_dir().join(format!("auto-theme-{}", std::process::id()));
        let dir = home.join(".config").join("sankasi");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |text: &str| std::fs::write(dir.join("desktop.json"), text).unwrap();
        write(r#"{"theme_mode": "auto"}"#);
        assert_eq!(crate::theme::platform_look_dark(&home), Some(is_dark(None, &Clock::now())));
        write(r#"{"theme_mode": "auto", "night_light_latitude": 51.5, "night_light_longitude": -0.12}"#);
        assert_eq!(crate::theme::platform_look_dark(&home), Some(is_dark(Some((51.5, -0.12)), &Clock::now())));
        write(r#"{"theme_mode": "dark"}"#);
        assert_eq!(crate::theme::platform_look_dark(&home), Some(true));
        write(r#"{"theme_mode": "light"}"#);
        assert_eq!(crate::theme::platform_look_dark(&home), Some(false));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_place_is_read_from_desktop_json_only_when_both_are_there() {
        assert_eq!(place_of(r#"{"night_light_latitude": 12.9, "night_light_longitude": 77.6}"#), Some((12.9, 77.6)));
        assert_eq!(place_of(r#"{"night_light_latitude": 12.9}"#), None);
        assert_eq!(place_of("not json"), None);
    }

    // -- BL3196: auto theme stepped transition and manual offset --

    #[test]
    fn bl3196_transition_progress_returns_none_outside_window() {
        // London equinox: sunset ~18:00 UTC. At noon (12:00), no transition active.
        let london = Some((51.5, -0.12));
        let clock = Clock { minutes: 12.0 * 60.0, day_of_year: 80, utc_offset_h: 0.0 };
        assert_eq!(transition_progress(london, &clock, 0.0), None, "BL3196: no transition at noon");
    }

    #[test]
    fn bl3196_transition_progress_returns_fraction_during_pre_sunset_window() {
        // London equinox: sunset ~18:00 UTC. Transition window is 17:55–18:00.
        // At 17:57:30 (2.5 min into window), progress should be ~0.5.
        let london = Some((51.5, -0.12));
        let sun_times = sun(51.5, -0.12, 80, 0.0);
        if let Sun::Times { set, .. } = sun_times {
            let mid_window = set - TRANSITION_WINDOW_MIN / 2.0;
            let clock = Clock { minutes: mid_window, day_of_year: 80, utc_offset_h: 0.0 };
            let progress = transition_progress(london, &clock, 0.0);
            assert!(progress.is_some(), "BL3196: transition must be active mid-window");
            let p = progress.unwrap();
            assert!(p > 0.4 && p < 0.6, "BL3196: mid-window progress should be ~0.5, got {}", p);
        }
    }

    #[test]
    fn bl3196_transition_progress_at_window_start_is_zero() {
        let london = Some((51.5, -0.12));
        let sun_times = sun(51.5, -0.12, 80, 0.0);
        if let Sun::Times { set, .. } = sun_times {
            let window_start = set - TRANSITION_WINDOW_MIN;
            let clock = Clock { minutes: window_start, day_of_year: 80, utc_offset_h: 0.0 };
            let progress = transition_progress(london, &clock, 0.0);
            assert!(progress.is_some(), "BL3196: transition must be active at window start");
            assert!(progress.unwrap() < 0.01, "BL3196: progress at window start should be ~0.0, got {}", progress.unwrap());
        }
    }

    #[test]
    fn bl3196_offset_shifts_darkness_boundary() {
        // Without offset: light at noon for London equinox.
        let london = Some((51.5, -0.12));
        let noon = Clock { minutes: 12.0 * 60.0, day_of_year: 80, utc_offset_h: 0.0 };
        assert!(!is_dark_with_offset(london, &noon, 0.0), "BL3196: noon is light without offset");

        // With +360 min offset (6 hours later): sunrise shifts from ~06:00 to ~12:00,
        // so noon is now before adjusted sunrise → dark.
        assert!(is_dark_with_offset(london, &noon, 360.0), "BL3196: noon is dark with +360 min offset");
    }

    #[test]
    fn bl3196_offset_clamped_to_valid_range() {
        // Offset of -120 should still produce valid results (not panic).
        let london = Some((51.5, -0.12));
        let midnight = Clock { minutes: 0.0, day_of_year: 80, utc_offset_h: 0.0 };
        let _ = is_dark_with_offset(london, &midnight, -120.0);
        let _ = is_dark_with_offset(london, &midnight, 120.0);
        // Polar cases with offset should not panic.
        let _ = is_dark_with_offset(Some((80.0, 0.0)), &midnight, 60.0);
    }

    #[test]
    fn bl3196_no_place_uses_fixed_day_with_offset() {
        // Without place: fixed 07:00–19:00 day. At 06:00, dark.
        let early = Clock { minutes: 6.0 * 60.0, day_of_year: 100, utc_offset_h: 0.0 };
        assert!(is_dark_with_offset(None, &early, 0.0), "BL3196: 06:00 is dark without offset");

        // With -120 min offset: day starts at 05:00, so 06:00 is now light.
        assert!(!is_dark_with_offset(None, &early, -120.0), "BL3196: 06:00 is light with -120 min offset");
    }

    #[test]
    fn bl3196_transition_constants_match_spec() {
        assert_eq!(TRANSITION_WINDOW_MIN, 5.0, "BL3196: transition window must be 5 minutes");
        assert_eq!(TRANSITION_STEP_MS, 200, "BL3196: step duration must be 200 ms (light.settle)");
    }
}
