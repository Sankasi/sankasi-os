//! Night Light engine: when the display is warmed, how far, and the smooth change between on and off.
//!
//! The shading itself is [`crate::colour::DisplayAdjust`] (a colour temperature and a dimming): the DRM gamma ramps of every
//! output (`set_display_adjust`) and, on the CPU frame paths, [`crate::colour::apply_night_light_pixels`]. This module decides the
//! *amount* of it at a given moment:
//!
//! - `night_light_schedule` `"off"`: never; `"sunset-to-sunrise"`: from sunset to sunrise (computed from
//!   `night_light_latitude`/`night_light_longitude` when both are set, else the fixed 20:00-07:00 window); `"custom"`: between
//!   `night_light_start` and `night_light_end` ("HH:MM", across midnight too), or the `night_light` switch when they are unset;
//!   anything else (including the empty string): the `night_light` switch.
//! - `night_light_strength` (0..1, default 1) scales how far the temperature moves from 6500 K toward `night_light_temperature`
//!   (default 3400 K) and how far the picture dims (to 0.92 at full strength).
//! - A change of the target runs over one minute (the schedule crossing sunset or sunrise) or two seconds (the person flipped
//!   the switch or moved a slider), eased, so the screen never jumps.

use crate::colour::{DisplayAdjust, NIGHT_LIGHT_BRIGHTNESS, NIGHT_LIGHT_KELVIN};
use crate::config::platform_files::DesktopConfig;
use std::time::Instant;

/// The seconds a scheduled change (sunset, sunrise, the custom times) takes.
pub const SCHEDULE_FADE_SECS: f32 = 60.0;
/// The seconds a change the person made (the switch, the strength, the temperature) takes.
pub const MANUAL_FADE_SECS: f32 = 2.0;

/// The time the schedule is evaluated at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    /// minutes after local midnight (0..1440)
    pub minutes: f32,
    /// day of the year, 1..=366
    pub day_of_year: u32,
    /// the local time zone's offset from UTC, hours
    pub utc_offset_h: f32,
    /// the place of the system's time zone (latitude, longitude), from the tz tables; None when it cannot be found
    pub zone: Option<(f64, f64)>,
}

/// The place of the system's time zone, looked up from the tz tables at most every ten minutes.
pub fn zone_place() -> Option<(f64, f64)> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(Instant, Option<(f64, f64)>)>> = Mutex::new(None);
    let mut g = CACHE.lock().ok()?;
    if let Some((at, v)) = *g {
        if at.elapsed().as_secs() < 600 {
            return v;
        }
    }
    let v = sankasi_solar::zone_location();
    *g = Some((Instant::now(), v));
    v
}

impl Clock {
    pub fn now() -> Clock {
        use chrono::{Datelike, Offset, Timelike};
        let t = chrono::Local::now();
        Clock {
            minutes: t.hour() as f32 * 60.0 + t.minute() as f32 + t.second() as f32 / 60.0,
            day_of_year: t.ordinal(),
            utc_offset_h: t.offset().fix().local_minus_utc() as f32 / 3600.0,
            zone: zone_place(),
        }
    }
}

/// "HH:MM" as minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<f32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| (h * 60 + m) as f32)
}

/// `now` is inside `[start, end)`, which may run across midnight.
pub fn in_window(now: f32, start: f32, end: f32) -> bool {
    if (start - end).abs() < f32::EPSILON {
        false
    } else if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

pub use sankasi_solar::{sun, Sun};

/// Whether Night Light should be on at `clock` (the target; the engine eases toward it).
pub fn target_active(cfg: &DesktopConfig, clock: &Clock) -> bool {
    match cfg.night_light_schedule.as_str() {
        "off" => false,
        // the sun's place: the config's latitude and longitude, else the system time zone's, else the fixed window
        "sunset-to-sunrise" => match cfg.night_light_latitude.zip(cfg.night_light_longitude).or(clock.zone) {
            Some((lat, lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => {
                match sun(lat, lon, clock.day_of_year, clock.utc_offset_h) {
                    Sun::PolarNight => true,
                    Sun::PolarDay => false,
                    Sun::Times { rise, set } => in_window(clock.minutes, set, rise),
                }
            }
            _ => in_window(clock.minutes, 20.0 * 60.0, 7.0 * 60.0),
        },
        "custom" => match (
            cfg.night_light_start.as_deref().and_then(parse_hhmm),
            cfg.night_light_end.as_deref().and_then(parse_hhmm),
        ) {
            (Some(s), Some(e)) => in_window(clock.minutes, s, e),
            _ => cfg.night_light,
        },
        _ => cfg.night_light,
    }
}

// ---- BL1835: schedule modes with a linear ramp ------------------------------------------------------------------------

/// The minutes a scheduled change takes: Night Light warms linearly over this long from the start of the window and cools
/// linearly over this long from its end.
pub const RAMP_MINUTES: f32 = 30.0;

/// The place of the system's location service (GeoClue's `where-am-i`). The lookup runs on a thread at most every ten minutes;
/// until it has answered (or when there is no location service) this is None and the time zone's place is used.
pub fn geoclue_place() -> Option<(f64, f64)> {
    use std::sync::Mutex;
    static CACHE: Mutex<(Option<Instant>, Option<(f64, f64)>)> = Mutex::new((None, None));
    let mut g = CACHE.lock().ok()?;
    if g.0.is_none_or(|at| at.elapsed().as_secs() >= 600) {
        g.0 = Some(Instant::now());
        std::thread::spawn(|| {
            let v = ["/usr/libexec/geoclue-2.0/demos/where-am-i", "/usr/lib/geoclue-2.0/demos/where-am-i"]
                .iter()
                .find(|p| std::path::Path::new(p).exists())
                .and_then(|p| std::process::Command::new(p).args(["-t", "3"]).output().ok())
                .and_then(|o| parse_where_am_i(&String::from_utf8_lossy(&o.stdout)));
            if let Ok(mut g) = CACHE.lock() {
                g.1 = v;
            }
        });
    }
    g.1
}

/// The latitude and longitude out of `where-am-i`'s text ("Latitude:    52.123456°").
pub fn parse_where_am_i(out: &str) -> Option<(f64, f64)> {
    let num = |key: &str| {
        out.lines().find_map(|l| {
            let rest = l.trim().strip_prefix(key)?.trim_start();
            rest.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).next()?.parse::<f64>().ok()
        })
    };
    let (lat, lon) = (num("Latitude:")?, num("Longitude:")?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

/// Where the sun is taken from: the manual coordinates in the config, else the location service, else the time zone's place.
pub fn place(cfg: &DesktopConfig, clock: &Clock, geoclue: Option<(f64, f64)>) -> Option<(f64, f64)> {
    cfg.night_light_latitude.zip(cfg.night_light_longitude).or(geoclue).or(clock.zone).filter(|(la, lo)| la.abs() <= 90.0 && lo.abs() <= 180.0)
}

/// The window the schedule is on in, as minutes after midnight (start, end), or Always/Never for polar days and nights.
enum Window {
    Never,
    Always,
    Between(f32, f32),
}

fn window(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) -> Option<Window> {
    match cfg.night_light_schedule.as_str() {
        "sunset-to-sunrise" => Some(match place {
            Some((lat, lon)) => match sun(lat, lon, clock.day_of_year, clock.utc_offset_h) {
                Sun::PolarNight => Window::Always,
                Sun::PolarDay => Window::Never,
                Sun::Times { rise, set } => Window::Between(set, rise),
            },
            None => Window::Between(20.0 * 60.0, 7.0 * 60.0),
        }),
        "custom" => match (cfg.night_light_start.as_deref().and_then(parse_hhmm), cfg.night_light_end.as_deref().and_then(parse_hhmm)) {
            (Some(s), Some(e)) => Some(Window::Between(s, e)),
            _ => None,
        },
        "off" => Some(Window::Never),
        _ => None,
    }
}

/// How warm the schedule alone wants the display, 0 to 1: 0 before the window, a straight line to 1 over [`RAMP_MINUTES`] from
/// its start, 1 inside it, and a straight line back to 0 over [`RAMP_MINUTES`] from its end. The manual switch is 0 or 1.
pub fn schedule_amount(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) -> f32 {
    let Some(w) = window(cfg, clock, place) else { return if cfg.night_light { 1.0 } else { 0.0 } };
    match w {
        Window::Never => 0.0,
        Window::Always => 1.0,
        Window::Between(start, end) => {
            let since_start = (clock.minutes - start).rem_euclid(1440.0);
            let since_end = (clock.minutes - end).rem_euclid(1440.0);
            if in_window(clock.minutes, start, end) {
                (since_start / RAMP_MINUTES).min(1.0)
            } else if since_end < RAMP_MINUTES {
                1.0 - since_end / RAMP_MINUTES
            } else {
                0.0
            }
        }
    }
}

/// The clock on one line, minutes since the start of the year (the unit of `night_light_now_until`).
pub fn abs_minutes(clock: &Clock) -> f64 {
    (clock.day_of_year as f64 - 1.0) * 1440.0 + clock.minutes as f64
}

/// The next schedule boundary (the window's start or end), on the same line as [`abs_minutes`]. None for Manual and Off.
pub fn next_boundary(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) -> Option<f64> {
    let Window::Between(start, end) = window(cfg, clock, place)? else { return None };
    let ahead = |t: f32| {
        let d = (t - clock.minutes).rem_euclid(1440.0);
        if d <= f32::EPSILON { 1440.0 } else { d }
    };
    Some(abs_minutes(clock) + ahead(start).min(ahead(end)) as f64)
}

/// What "Now" says at `clock`: Some(on) until its boundary has passed.
pub fn now_override(cfg: &DesktopConfig, clock: &Clock) -> Option<bool> {
    let (on, until) = (cfg.night_light_now?, cfg.night_light_now_until?);
    let left = until - abs_minutes(clock);
    // a year's wrap leaves a boundary far ahead of the clock: that one is over
    (left > 0.0 && left <= 2.0 * 1440.0).then_some(on)
}

/// Flip Night Light now: the opposite of what is on, until the next schedule boundary.
pub fn toggle_now(cfg: &mut DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) {
    let on_now = amount(cfg, clock, place) > 0.5;
    cfg.night_light_now = Some(!on_now);
    cfg.night_light_now_until = next_boundary(cfg, clock, place).or(Some(abs_minutes(clock) + 1440.0));
}

/// How warm the display is wanted at `clock`, 0 to 1: "Now" wins until the next boundary, else the schedule.
pub fn amount(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) -> f32 {
    match now_override(cfg, clock) {
        Some(true) => 1.0,
        Some(false) => 0.0,
        None => schedule_amount(cfg, clock, place),
    }
}

/// The amount the compositor's loop shades by at `clock`: "Now" fades in over [`MANUAL_FADE_SECS`]; a schedule with a window
/// ramps linearly (the ramp is its smoothing, so it is returned as it is); Manual and anything else keeps the engine's eased
/// fade toward on or off.
pub fn live_progress(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>, night: &mut NightLight, force: bool, now: Instant) -> f32 {
    if let Some(on) = now_override(cfg, clock) {
        night.set_target(on, MANUAL_FADE_SECS);
        night.tick(now);
        return night.eased();
    }
    if window(cfg, clock, place).is_some() && matches!(cfg.night_light_schedule.as_str(), "sunset-to-sunrise" | "custom") {
        let a = schedule_amount(cfg, clock, place);
        night.follow(a, now);
        return a;
    }
    night.set_target(target_active(cfg, clock), if force { MANUAL_FADE_SECS } else { SCHEDULE_FADE_SECS });
    night.tick(now);
    night.eased()
}

/// The colour temperature the display shows at `clock` (6500 K when Night Light is off).
pub fn temperature_k(cfg: &DesktopConfig, clock: &Clock, place: Option<(f64, f64)>) -> f32 {
    adjust(cfg, amount(cfg, clock, place)).temperature_k
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// What the display applies with Night Light at `progress` (0 off .. 1 fully on, as eased by [`NightLight::eased`]); the
/// person's own brightness applies throughout.
pub fn adjust(cfg: &DesktopConfig, progress: f32) -> DisplayAdjust {
    let strength = cfg.night_light_strength.clamp(0.0, 1.0);
    let f = progress.clamp(0.0, 1.0) * strength;
    let user = cfg.display_brightness.clamp(0.1, 1.0);
    let kelvin = cfg.night_light_temperature.unwrap_or(NIGHT_LIGHT_KELVIN).clamp(1000.0, 6500.0);
    DisplayAdjust {
        temperature_k: 6500.0 - (6500.0 - kelvin) * f,
        brightness: ((1.0 - (1.0 - NIGHT_LIGHT_BRIGHTNESS) * f) * user).clamp(0.1, 1.0),
    }
}

/// The running amount of Night Light: 0 (off) to 1 (fully on), moving toward its target at a set pace.
#[derive(Debug, Clone)]
pub struct NightLight {
    value: f32,
    target: f32,
    secs: f32,
    last: Instant,
}

impl NightLight {
    /// Starts at its target, no fade (a session starting at night is warm at once).
    pub fn new(active: bool, now: Instant) -> NightLight {
        let v = if active { 1.0 } else { 0.0 };
        NightLight { value: v, target: v, secs: SCHEDULE_FADE_SECS, last: now }
    }

    /// Take the amount as it is (the schedule's own ramp supplies the smoothing).
    pub fn follow(&mut self, amount: f32, now: Instant) {
        self.value = amount.clamp(0.0, 1.0);
        self.target = self.value;
        self.last = now;
    }

    /// Aim at on or off; moves over `secs`. The same target again changes nothing.
    pub fn set_target(&mut self, active: bool, secs: f32) {
        let t = if active { 1.0 } else { 0.0 };
        if (t - self.target).abs() > f32::EPSILON {
            self.target = t;
            self.secs = secs.max(0.01);
        }
    }

    /// Move toward the target for the time passed since the last call.
    pub fn tick(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last).as_secs_f32();
        self.last = now;
        let step = dt / self.secs;
        if self.value < self.target {
            self.value = (self.value + step).min(self.target);
        } else {
            self.value = (self.value - step).max(self.target);
        }
        if (self.value - self.target).abs() < 1e-4 {
            self.value = self.target; // float sums of the steps land a hair short
        }
    }

    /// Whether it is still moving.
    pub fn moving(&self) -> bool {
        (self.value - self.target).abs() > f32::EPSILON
    }

    /// The amount to shade by, eased.
    pub fn eased(&self) -> f32 {
        smoothstep(self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn cfg(json: &str) -> DesktopConfig {
        serde_json::from_str(json).unwrap()
    }
    fn at(h: f32, m: f32) -> Clock {
        Clock { minutes: h * 60.0 + m, day_of_year: 172, utc_offset_h: 0.0, zone: None }
    }

    #[test]
    fn hhmm_parses_and_windows_cross_midnight() {
        assert_eq!(parse_hhmm("21:30"), Some(1290.0));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("7"), None);
        assert!(in_window(23.0 * 60.0, 22.0 * 60.0, 6.0 * 60.0));
        assert!(in_window(2.0 * 60.0, 22.0 * 60.0, 6.0 * 60.0));
        assert!(!in_window(12.0 * 60.0, 22.0 * 60.0, 6.0 * 60.0));
        assert!(in_window(10.0, 5.0, 20.0) && !in_window(30.0, 5.0, 20.0));
        assert!(!in_window(5.0, 5.0, 5.0), "an empty window is never on");
    }

    #[test]
    fn schedules() {
        assert!(!target_active(&cfg(r#"{"night_light": true, "night_light_schedule": "off"}"#), &at(23.0, 0.0)));
        assert!(target_active(&cfg(r#"{"night_light_schedule": "sunset-to-sunrise"}"#), &at(21.0, 0.0)));
        assert!(!target_active(&cfg(r#"{"night_light_schedule": "sunset-to-sunrise"}"#), &at(12.0, 0.0)));
        let custom = cfg(r#"{"night_light_schedule": "custom", "night_light_start": "22:00", "night_light_end": "06:30"}"#);
        assert!(target_active(&custom, &at(23.0, 0.0)) && target_active(&custom, &at(6.0, 0.0)));
        assert!(!target_active(&custom, &at(6.0, 31.0)) && !target_active(&custom, &at(15.0, 0.0)));
        // custom without times, and the empty schedule: the switch
        assert!(target_active(&cfg(r#"{"night_light_schedule": "custom", "night_light": true}"#), &at(12.0, 0.0)));
        assert!(target_active(&cfg(r#"{"night_light": true}"#), &at(12.0, 0.0)));
        assert!(!target_active(&cfg(r#"{}"#), &at(12.0, 0.0)));
    }

    #[test]
    fn sun_times_match_known_places() {
        // Denver (39.74, -104.99), 21 June (day 172), UTC-6: sunrise about 05:32, sunset about 20:31 local
        let Sun::Times { rise, set } = sun(39.74, -104.99, 172, -6.0) else { panic!("no sun times") };
        assert!((rise - (5.0 * 60.0 + 32.0)).abs() < 6.0, "sunrise {rise}");
        assert!((set - (20.0 * 60.0 + 31.0)).abs() < 6.0, "sunset {set}");
        // Tromso (69.65, 18.96) at midsummer: the sun does not set; at midwinter (day 355) it does not rise
        assert_eq!(sun(69.65, 18.96, 172, 2.0), Sun::PolarDay);
        assert_eq!(sun(69.65, 18.96, 355, 1.0), Sun::PolarNight);
    }

    /// The system time zone's place is the default location: Denver's June sunset is 20:31, so 20:15 is still day there, but the
    /// fixed 20:00 window (no place) already calls it night.
    #[test]
    fn the_time_zones_place_is_the_default_location() {
        let c = cfg(r#"{"night_light_schedule": "sunset-to-sunrise"}"#);
        let denver = Some((39.739, -104.984));
        let clock = |h: f32, zone| Clock { minutes: h * 60.0, day_of_year: 172, utc_offset_h: -6.0, zone };
        assert!(target_active(&c, &clock(20.25, None)), "no place: the fixed 20:00 window");
        assert!(!target_active(&c, &clock(20.25, denver)), "Denver: still light at 20:15 in June");
        assert!(target_active(&c, &clock(21.0, denver)));
        assert!(target_active(&c, &clock(4.0, denver)) && !target_active(&c, &clock(8.0, denver)));
        // the config's own latitude and longitude win over the zone's
        let own = cfg(r#"{"night_light_schedule": "sunset-to-sunrise", "night_light_latitude": 51.5, "night_light_longitude": -0.13}"#);
        let london = |h: f32| Clock { minutes: h * 60.0, day_of_year: 172, utc_offset_h: 1.0, zone: denver };
        assert!(!target_active(&own, &london(20.5)), "London's June sunset is 21:21");
        assert!(target_active(&own, &london(21.5)));
    }

    #[test]
    fn located_schedule_follows_the_sun() {
        let c = cfg(r#"{"night_light_schedule": "sunset-to-sunrise", "night_light_latitude": 39.74, "night_light_longitude": -104.99}"#);
        let clock = |h: f32| Clock { minutes: h * 60.0, day_of_year: 172, utc_offset_h: -6.0, zone: None };
        assert!(!target_active(&c, &clock(19.5)), "still light at 19:30 in a Denver June");
        assert!(target_active(&c, &clock(21.0)));
        assert!(target_active(&c, &clock(4.0)));
        assert!(!target_active(&c, &clock(8.0)));
    }

    #[test]
    fn adjust_scales_with_strength_and_progress() {
        let c = cfg(r#"{"night_light": true}"#);
        assert!(adjust(&c, 0.0).is_identity());
        let full = adjust(&c, 1.0);
        assert_eq!(full.temperature_k, NIGHT_LIGHT_KELVIN);
        assert!((full.brightness - NIGHT_LIGHT_BRIGHTNESS).abs() < 1e-6);
        let half = adjust(&c, 0.5);
        assert!(half.temperature_k > NIGHT_LIGHT_KELVIN && half.temperature_k < 6500.0);
        let weak = adjust(&cfg(r#"{"night_light_strength": 0.5}"#), 1.0);
        assert!((weak.temperature_k - (6500.0 + NIGHT_LIGHT_KELVIN) / 2.0).abs() < 1.0);
        assert!(adjust(&cfg(r#"{"night_light_strength": 0.0}"#), 1.0).is_identity());
        // strength out of range is clamped; a custom temperature is honoured
        assert!(adjust(&cfg(r#"{"night_light_strength": 7.0, "night_light_temperature": 2700.0}"#), 1.0).temperature_k == 2700.0);
        // the person's brightness applies with night light off
        assert!((adjust(&cfg(r#"{"display_brightness": 0.6}"#), 0.0).brightness - 0.6).abs() < 1e-6);
    }

    /// the test machine NL1: only the strength changed in desktop.json; the display must follow at once (the engine holds no copy of it).
    #[test]
    fn a_strength_change_alone_changes_what_the_display_gets() {
        let full = cfg(r#"{"night_light": true}"#);
        let half = cfg(r#"{"night_light": true, "night_light_strength": 0.5}"#);
        let nl = NightLight::new(true, Instant::now());
        assert_eq!(target_active(&full, &at(12.0, 0.0)), target_active(&half, &at(12.0, 0.0)), "the schedule says the same");
        let (a, b) = (adjust(&full, nl.eased()), adjust(&half, nl.eased()));
        assert_ne!(a, b, "same target, new strength: new amount");
        // the full-strength blue gain of 3400 K is about 0.54, half strength about 0.82, off 1.0
        let (ga, gb) = (a.gain()[2], b.gain()[2]);
        assert!(ga > 0.5 && ga < 0.6, "full strength {ga}");
        assert!(gb > 0.78 && gb < 0.86, "half strength {gb}");
    }

    #[test]
    fn the_blue_channel_drops_smoothly_over_a_minute() {
        let c = cfg(r#"{"night_light": true}"#);
        let t0 = Instant::now();
        let mut nl = NightLight::new(false, t0);
        nl.set_target(true, SCHEDULE_FADE_SECS);
        let blue_at = |nl: &NightLight| {
            let mut px = [200u8, 200, 200, 255];
            crate::colour::apply_night_light_pixels(&mut px, &adjust(&c, nl.eased()));
            px[2]
        };
        let mut last = blue_at(&nl);
        assert_eq!(last, 200, "starts untouched");
        for s in 1..=60 {
            nl.tick(t0 + Duration::from_secs(s));
            let b = blue_at(&nl);
            assert!(b <= last, "blue never rises while warming ({last} -> {b} at {s} s)");
            assert!(last - b < 12, "no jump bigger than 12 levels in a second ({last} -> {b} at {s} s)");
            last = b;
        }
        assert!(!nl.moving());
        assert!(last < 160, "after a minute the blue is well down (200 -> {last})");
        // and back
        nl.set_target(false, MANUAL_FADE_SECS);
        nl.tick(t0 + Duration::from_secs(63));
        assert_eq!(blue_at(&nl), 200);
    }

    #[test]
    fn a_session_starting_at_night_is_warm_at_once() {
        let nl = NightLight::new(true, Instant::now());
        assert_eq!(nl.eased(), 1.0);
        assert!(!nl.moving());
    }

    /// Appearance Auto (sankasi_ui::auto_theme) takes the sun from the same arithmetic as Night Light: the two must agree.
    #[test]
    fn auto_appearance_and_night_light_see_the_same_sun() {
        for (lat, lon, day, off) in [(51.5, -0.12, 80u32, 0.0f32), (12.9, 77.6, 172, 5.5), (-33.9, 151.2, 355, 10.0), (80.0, 0.0, 172, 0.0)] {
            let a = sun(lat, lon, day, off);
            let b = sankasi_ui::auto_theme::sun(lat, lon, day, off);
            match (a, b) {
                (Sun::Times { rise: r1, set: s1 }, sankasi_ui::auto_theme::Sun::Times { rise: r2, set: s2 }) => {
                    assert!((r1 - r2).abs() < 1e-3 && (s1 - s2).abs() < 1e-3, "{lat},{lon},{day}");
                }
                (Sun::PolarDay, sankasi_ui::auto_theme::Sun::PolarDay) | (Sun::PolarNight, sankasi_ui::auto_theme::Sun::PolarNight) => {}
                (x, y) => panic!("{lat},{lon},{day}: {x:?} vs {y:?}"),
            }
        }
    }

    // ---- BL1835 ------------------------------------------------------------------------------------------------------

    fn sunset_cfg() -> DesktopConfig {
        cfg(r#"{"night_light_schedule":"sunset-to-sunrise","night_light_latitude":52.0,"night_light_longitude":0.0,"night_light_temperature":3400.0}"#)
    }

    #[test]
    fn bl1835_sunset_ramps_linearly_over_30_minutes_and_sunrise_ramps_back() {
        let cfg = sunset_cfg();
        let noon = at(12.0, 0.0);
        let place = place(&cfg, &noon, None);
        assert_eq!(place, Some((52.0, 0.0)), "the manual coordinates are the place");
        let Sun::Times { rise, set } = sun(52.0, 0.0, 172, 0.0) else { panic!("the sun rises and sets at 52 N in June") };
        let t = |m: f32| temperature_k(&cfg, &Clock { minutes: m, ..noon }, place);
        assert!((t(set - 1.0) - 6500.0).abs() < 0.5, "sunset minus 1 minute: {}", t(set - 1.0));
        assert!((t(set + 15.0) - 4950.0).abs() < 0.5, "sunset plus 15 minutes is halfway: {}", t(set + 15.0));
        assert!((t(set + 31.0) - 3400.0).abs() < 0.5, "sunset plus 31 minutes is full: {}", t(set + 31.0));
        // linear: a quarter of the way is a quarter of the temperature travel
        assert!((t(set + 7.5) - (6500.0 - 3100.0 * 0.25)).abs() < 0.5);
        // and back after sunrise
        assert!((t(rise - 1.0) - 3400.0).abs() < 0.5);
        assert!((t(rise + 15.0) - 4950.0).abs() < 0.5, "{}", t(rise + 15.0));
        assert!((t(rise + 31.0) - 6500.0).abs() < 0.5);
        // the engine's live progress is the ramp itself (linear), not an eased fade
        let mut night = NightLight::new(false, Instant::now());
        let p = live_progress(&cfg, &Clock { minutes: set + 15.0, ..noon }, place, &mut night, false, Instant::now());
        assert!((p - 0.5).abs() < 1e-4, "{p}");
    }

    #[test]
    fn bl1835_custom_hours_ramp_the_same_way_and_off_never_warms() {
        let custom = cfg(r#"{"night_light_schedule":"custom","night_light_start":"22:00","night_light_end":"06:00","night_light_temperature":3400.0}"#);
        let t = |m: f32| temperature_k(&custom, &at(0.0, m), None);
        assert!((t(21.0 * 60.0 + 59.0) - 6500.0).abs() < 0.5);
        assert!((t(22.0 * 60.0 + 15.0) - 4950.0).abs() < 0.5);
        assert!((t(22.0 * 60.0 + 31.0) - 3400.0).abs() < 0.5);
        assert!((t(6.0 * 60.0 + 15.0) - 4950.0).abs() < 0.5);
        let off = cfg(r#"{"night_light_schedule":"off","night_light":true}"#);
        assert_eq!(schedule_amount(&off, &at(23.0, 0.0), None), 0.0, "Off never warms, whatever the switch says");
    }

    #[test]
    fn bl1835_now_wins_until_the_next_boundary_in_both_directions() {
        let mut cfg = sunset_cfg();
        let noon = at(12.0, 0.0);
        let place = place(&cfg, &noon, None);
        let Sun::Times { rise, set } = sun(52.0, 0.0, 172, 0.0) else { panic!() };
        let t = |cfg: &DesktopConfig, m: f32| temperature_k(cfg, &Clock { minutes: m, ..noon }, place);
        assert!((t(&cfg, 12.0 * 60.0) - 6500.0).abs() < 0.5, "daytime: off");
        // Now at noon: on, until sunset
        toggle_now(&mut cfg, &noon, place);
        assert_eq!(cfg.night_light_now, Some(true));
        assert!((t(&cfg, 15.0 * 60.0) - 3400.0).abs() < 0.5, "Now wins at 15:00");
        assert!((t(&cfg, set - 1.0) - 3400.0).abs() < 0.5, "and until the boundary");
        assert!(t(&cfg, set + 0.5) > 6400.0, "after sunset the schedule decides again, from the start of its ramp: {}", t(&cfg, set + 0.5));
        // Now at night turns it off until sunrise
        let mut cfg = sunset_cfg();
        let night = Clock { minutes: 23.0 * 60.0, ..noon };
        assert!((temperature_k(&cfg, &night, place) - 3400.0).abs() < 0.5);
        toggle_now(&mut cfg, &night, place);
        assert_eq!(cfg.night_light_now, Some(false));
        let after_midnight = Clock { minutes: 2.0 * 60.0, day_of_year: 173, ..noon };
        assert!((temperature_k(&cfg, &after_midnight, place) - 6500.0).abs() < 0.5, "Now off wins before sunrise");
        let past_rise = Clock { minutes: rise + 1.0, day_of_year: 173, ..noon };
        assert!(temperature_k(&cfg, &past_rise, place) < 3600.0, "after sunrise the schedule decides: it cools from full");
    }

    #[test]
    fn bl1835_the_place_is_manual_then_geoclue_then_the_time_zone_and_where_am_i_is_parsed() {
        let clock = Clock { zone: Some((1.0, 2.0)), ..at(12.0, 0.0) };
        let none = cfg(r#"{"night_light_schedule":"sunset-to-sunrise"}"#);
        assert_eq!(place(&none, &clock, Some((10.0, 20.0))), Some((10.0, 20.0)), "geoclue before the zone");
        assert_eq!(place(&none, &clock, None), Some((1.0, 2.0)), "the zone's place is the fallback");
        assert_eq!(place(&sunset_cfg(), &clock, Some((10.0, 20.0))), Some((52.0, 0.0)), "manual coordinates win");
        let out = "Client object: /org/freedesktop/GeoClue2/Client/1\nNew location:\nLatitude:    52.123456\u{b0}\nLongitude:   -1.234567\u{b0}\nAccuracy:    100.000000 meters\n";
        assert_eq!(parse_where_am_i(out), Some((52.123456, -1.234567)));
        assert_eq!(parse_where_am_i("nothing here"), None);
    }
}
