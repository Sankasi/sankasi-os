//! Settings > Display > Night Light: what the controls write to desktop.json (the compositor's engine,
//! compositor/src/night_light.rs, reads it live) and the preview of what the warmth does to the colours.
//!
//! Keys: `night_light` (the manual switch), `night_light_schedule` ("" manual, "sunset-to-sunrise", "custom"),
//! `night_light_strength` (0..1), `night_light_temperature` (K), `night_light_start` / `night_light_end` ("HH:MM").
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::desktop_config as dc;

/// Schedule choices: value written, label shown. "" is the manual switch.
pub const SCHEDULES: [(&str, &str); 3] = [("", "Manual"), ("sunset-to-sunrise", "Sunset to sunrise"), ("custom", "Custom")];

/// BL3381: The temperature slider's range (warmest on the left) and the default.
/// Range: 2000 K (deep warm) to 6500 K (neutral white), step 100 K, default 4000 K.
pub const TEMP_MIN: f32 = 2000.0;
pub const TEMP_MAX: f32 = 6500.0;
pub const TEMP_DEFAULT: f32 = 4000.0;
/// BL3090: warm amber colour for the gradient track start (#F59E0B).
pub const GRADIENT_WARM: [u8; 3] = [0xF5, 0x9E, 0x0B];
/// BL3090: cool blue colour for the gradient track end (#3B82F6).
pub const GRADIENT_NEUTRAL: [u8; 3] = [0x3B, 0x82, 0xF6];
/// BL3090: toggle animation duration — instant token from look-and-feel.md §9 (80 ms).
pub const TOGGLE_ANIM_MS: u64 = 80;
/// BL2775: temperature step in Kelvin.
pub const TEMP_STEP: f32 = 100.0;
/// The custom schedule's defaults and the step of the time buttons.
pub const DEFAULT_START: &str = "22:00";
pub const DEFAULT_END: &str = "07:00";
pub const TIME_STEP_MIN: i32 = 30;

/// BL1893: what the Night Light block's controls can do right now, decided in one place so they all change in the same update.
/// "On" is the manual switch, or any schedule (a schedule decides by itself).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub on: bool,
    /// The Manual / Schedule choice.
    pub schedule_enabled: bool,
    /// Its selected segment is drawn with emphasis (the accent pill); off, no segment is.
    pub schedule_emphasis: bool,
    pub strength_enabled: bool,
    pub temperature_enabled: bool,
    /// The From / To time pickers.
    pub time_enabled: bool,
}

pub fn view(cfg: &dc::DesktopConfig) -> View {
    let on = !schedule_of(cfg).is_empty() || cfg.night_light;
    // the time pickers only work in the Custom schedule (`night_light_dependent_controls_are_dead_until_they_can_work`): they are
    // enabled together with the rest whenever Custom is chosen, and stay dead in Manual
    View { on, schedule_enabled: on, schedule_emphasis: on, strength_enabled: on, temperature_enabled: on, time_enabled: schedule_of(cfg) == "custom" }
}

/// Which schedule the config is in (an unknown value, and the old "off", read as Manual: the switch).
pub fn schedule_of(cfg: &dc::DesktopConfig) -> &'static str {
    SCHEDULES.iter().map(|(v, _)| *v).find(|v| !v.is_empty() && *v == cfg.night_light_schedule).unwrap_or("")
}

pub fn temperature_of(cfg: &dc::DesktopConfig) -> f32 {
    cfg.night_light_temperature.unwrap_or(TEMP_DEFAULT).clamp(1000.0, 6500.0)
}

/// BL2776: get the night light temperature for a specific output.
/// Falls back to global temperature if no per-output override exists.
pub fn temperature_of_output(cfg: &dc::DesktopConfig, output_name: &str) -> f32 {
    cfg.night_light_temperature_per_output
        .get(output_name)
        .copied()
        .unwrap_or_else(|| temperature_of(cfg))
        .clamp(1000.0, 6500.0)
}

/// BL2776: set the night light temperature for a specific output.
pub fn set_temperature_for_output(cfg: &mut dc::DesktopConfig, output_name: &str, kelvin: f32) {
    let clamped = kelvin.clamp(1000.0, 6500.0);
    cfg.night_light_temperature_per_output.insert(output_name.to_string(), clamped);
}

pub fn strength_of(cfg: &dc::DesktopConfig) -> f32 {
    cfg.night_light_strength.clamp(0.0, 1.0)
}

/// Slider position (0..1, warm to cool) to Kelvin, in steps of 100.
pub fn kelvin_at(fraction: f64) -> f32 {
    let k = TEMP_MIN as f64 + fraction.clamp(0.0, 1.0) * (TEMP_MAX - TEMP_MIN) as f64;
    ((k / 100.0).round() * 100.0) as f32
}

/// Kelvin to slider position.
pub fn fraction_of(kelvin: f32) -> f32 {
    ((kelvin - TEMP_MIN) / (TEMP_MAX - TEMP_MIN)).clamp(0.0, 1.0)
}

/// "HH:MM" as minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<i32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

pub fn fmt_hhmm(minutes: i32) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The custom schedule's start and end, defaults when unset or unreadable.
pub fn window_of(cfg: &dc::DesktopConfig) -> (String, String) {
    let ok = |v: &Option<String>, d: &str| v.as_deref().filter(|s| parse_hhmm(s).is_some()).unwrap_or(d).to_string();
    (ok(&cfg.night_light_start, DEFAULT_START), ok(&cfg.night_light_end, DEFAULT_END))
}

/// Choose the schedule. Custom starts with the default window when none is set; the manual switch's own value is kept.
pub fn set_schedule_in(cfg: &mut dc::DesktopConfig, schedule: &str) -> Result<(), String> {
    if !SCHEDULES.iter().any(|(v, _)| *v == schedule) {
        return Err(format!("unknown night light schedule '{schedule}'"));
    }
    cfg.night_light_schedule = schedule.to_string();
    if schedule == "custom" {
        let (s, e) = window_of(cfg);
        cfg.night_light_start = Some(s);
        cfg.night_light_end = Some(e);
    }
    Ok(())
}

pub fn set_strength_in(cfg: &mut dc::DesktopConfig, strength: f32) {
    cfg.night_light_strength = (strength.clamp(0.0, 1.0) * 100.0).round() / 100.0;
}

pub fn set_temperature_in(cfg: &mut dc::DesktopConfig, kelvin: f32) {
    // BL3381: clamp to 2000..6500 K range (was 1000..6500 before BL3381).
    cfg.night_light_temperature = Some(kelvin.clamp(TEMP_MIN, TEMP_MAX));
}

/// Move the custom window's start (or end) by `delta` minutes, wrapping around midnight.
pub fn shift_time_in(cfg: &mut dc::DesktopConfig, end: bool, delta: i32) {
    let (s, e) = window_of(cfg);
    let (start, stop) = (parse_hhmm(&s).unwrap_or(22 * 60), parse_hhmm(&e).unwrap_or(7 * 60));
    if end {
        cfg.night_light_end = Some(fmt_hhmm(stop + delta));
        cfg.night_light_start = Some(s);
    } else {
        cfg.night_light_start = Some(fmt_hhmm(start + delta));
        cfg.night_light_end = Some(e);
    }
}

fn update(f: impl FnOnce(&mut dc::DesktopConfig) -> Result<(), String>) -> Result<(), String> {
    let mut cfg = dc::load();
    f(&mut cfg)?;
    dc::save(&cfg)
}

/// BL1835: where Night Light is on at `minutes` after midnight under the schedule: the window start..end across midnight.
fn schedule_window(cfg: &dc::DesktopConfig, doy: u32, offset_h: f32, place: Option<(f64, f64)>) -> Option<(f32, f32)> {
    match schedule_of(cfg) {
        "sunset-to-sunrise" => Some(match place.map(|(la, lo)| sankasi_solar::sun(la, lo, doy, offset_h)) {
            Some(sankasi_solar::Sun::Times { rise, set }) => (set, rise),
            Some(_) | None => (20.0 * 60.0, 7.0 * 60.0),
        }),
        "custom" => {
            let (s, e) = window_of(cfg);
            Some((parse_hhmm(&s)? as f32, parse_hhmm(&e)? as f32))
        }
        _ => None,
    }
}

/// Whether Night Light is on at `minutes` (the window's own hours: the 30-minute ramps are the compositor's), "Now" first.
fn on_at(cfg: &dc::DesktopConfig, minutes: f32, doy: u32, offset_h: f32, place: Option<(f64, f64)>) -> bool {
    let abs = (doy as f64 - 1.0) * 1440.0 + minutes as f64;
    if let (Some(on), Some(until)) = (cfg.night_light_now, cfg.night_light_now_until) {
        if until > abs && until - abs <= 2.0 * 1440.0 {
            return on;
        }
    }
    match schedule_window(cfg, doy, offset_h, place) {
        Some((s, e)) if s < e => minutes >= s && minutes < e,
        Some((s, e)) if s > e => minutes >= s || minutes < e,
        Some(_) => false,
        None => cfg.night_light,
    }
}

/// BL1835: the "Now" toggle: flip what is on, until the schedule's next boundary (a day on in Manual, which has none).
pub fn toggle_now_in(cfg: &mut dc::DesktopConfig, minutes: f32, doy: u32, offset_h: f32, place: Option<(f64, f64)>) {
    let on = on_at(cfg, minutes, doy, offset_h, place);
    let abs = (doy as f64 - 1.0) * 1440.0 + minutes as f64;
    let until = schedule_window(cfg, doy, offset_h, place).map(|(s, e)| {
        let ahead = |t: f32| {
            let d = (t - minutes).rem_euclid(1440.0);
            if d <= f32::EPSILON { 1440.0 } else { d }
        };
        abs + ahead(s).min(ahead(e)) as f64
    });
    cfg.night_light_now = Some(!on);
    cfg.night_light_now_until = Some(until.unwrap_or(abs + 1440.0));
}

/// Flip Night Light now (the Display pane's Now button): saved for the compositor's engine.
pub fn apply_now() -> Result<(), String> {
    let (doy, off) = today_local();
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut tm) };
    let minutes = tm.tm_hour as f32 * 60.0 + tm.tm_min as f32 + tm.tm_sec as f32 / 60.0;
    update(|c| {
        let place = location_of(c, sankasi_solar::local_zone_name(), sankasi_solar::zone_location()).map(|(_, la, lo)| (la, lo));
        toggle_now_in(c, minutes, doy, off, place);
        Ok(())
    })
}

/// The Now button's label for the state it would flip.
pub fn now_label(cfg: &dc::DesktopConfig, minutes: f32, doy: u32, offset_h: f32, place: Option<(f64, f64)>) -> &'static str {
    if on_at(cfg, minutes, doy, offset_h, place) { "Turn off for now" } else { "Turn on now" }
}

pub fn apply_schedule(schedule: &str) -> Result<(), String> {
    update(|c| set_schedule_in(c, schedule))
}
pub fn apply_strength(strength: f32) -> Result<(), String> {
    update(|c| {
        set_strength_in(c, strength);
        Ok(())
    })
}
pub fn apply_temperature(kelvin: f32) -> Result<(), String> {
    update(|c| {
        set_temperature_in(c, kelvin);
        Ok(())
    })
}
pub fn apply_time(end: bool, delta: i32) -> Result<(), String> {
    update(|c| {
        shift_time_in(c, end, delta);
        Ok(())
    })
}

// ---- location (sunset to sunrise) -----------------------------------------------------------------------------------

/// Today in the local zone: (day of the year, hours east of UTC).
pub fn today_local() -> (u32, f32) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return (1, 0.0);
    }
    (tm.tm_yday as u32 + 1, tm.tm_gmtoff as f32 / 3600.0)
}

/// The place sunset to sunrise uses: the config's latitude and longitude, else the system time zone's (tz tables on disk).
/// Returns (name for the Location row, latitude, longitude).
pub fn location_of(cfg: &dc::DesktopConfig, zone: Option<String>, zone_place: Option<(f64, f64)>) -> Option<(String, f64, f64)> {
    if let (Some(lat), Some(lon)) = (cfg.night_light_latitude, cfg.night_light_longitude) {
        return Some((format!("{lat:.1}, {lon:.1}"), lat, lon));
    }
    let (zone, (lat, lon)) = zone.zip(zone_place)?;
    Some((format!("{}, from your time zone", sankasi_solar::city_of(&zone)), lat, lon))
}

/// The Location row's text: where, and today's sunrise and sunset there; or why not.
pub fn location_note(cfg: &dc::DesktopConfig) -> String {
    let zone = sankasi_solar::local_zone_name();
    let place = sankasi_solar::zone_location();
    let (doy, off) = today_local();
    note_for(location_of(cfg, zone, place), doy, off)
}

pub fn note_for(loc: Option<(String, f64, f64)>, doy: u32, offset_h: f32) -> String {
    let Some((name, lat, lon)) = loc else { return "No location found: warm from 20:00 to 07:00".to_string() };
    match sankasi_solar::sun(lat, lon, doy, offset_h) {
        sankasi_solar::Sun::Times { rise, set } => format!("{name}: sunrise {}, sunset {}", sankasi_solar::hhmm(rise), sankasi_solar::hhmm(set)),
        sankasi_solar::Sun::PolarNight => format!("{name}: the sun stays down today"),
        sankasi_solar::Sun::PolarDay => format!("{name}: the sun stays up today"),
    }
}

// ---- the preview ---------------------------------------------------------------------------------------------------

/// The per-channel gain of a colour temperature (the compositor's blackbody approximation, normalised so 6500 K is 1).
pub fn gain(kelvin: f32) -> [f32; 3] {
    fn raw(kelvin: f32) -> [f32; 3] {
        let t = kelvin / 100.0;
        let g = if t <= 66.0 { (99.470_8 * t.ln() - 161.119_57).clamp(0.0, 255.0) / 255.0 } else { 1.0 };
        let b = if t >= 66.0 {
            1.0
        } else if t <= 19.0 {
            0.0
        } else {
            (138.517_73 * (t - 10.0).ln() - 305.044_8).clamp(0.0, 255.0) / 255.0
        };
        [1.0, g, b]
    }
    let at = raw(kelvin.clamp(1000.0, 6500.0));
    let reference = raw(6500.0);
    [0, 1, 2].map(|i| (at[i] / reference[i]).min(1.0))
}

fn decode(x: f32) -> f32 {
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

fn encode(x: f32) -> f32 {
    if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// What a colour looks like with Night Light on at `kelvin` and `strength` (the same maths as the display stage: the temperature
/// moves from 6500 K toward `kelvin` by `strength`, the dimming by the same amount, applied in linear light).
pub fn warmed(rgb: [u8; 3], kelvin: f32, strength: f32) -> [u8; 3] {
    let s = strength.clamp(0.0, 1.0);
    let k = 6500.0 - (6500.0 - kelvin) * s;
    let g = gain(k);
    let dim = 1.0 - (1.0 - 0.92) * s;
    [0, 1, 2].map(|i| (encode((decode(rgb[i] as f32 / 255.0) * g[i] * dim).clamp(0.0, 1.0)) * 255.0).round() as u8)
}

/// BL2775: draw a horizontal gradient track from warm amber to neutral white.
/// Each column is linearly interpolated between GRADIENT_WARM and GRADIENT_NEUTRAL.
pub fn draw_temperature_gradient(buf: &mut sankasi_toolkit::render::Renderer, x: i32, y: i32, w: u32, h: u32) {
    if w == 0 || h == 0 { return; }
    for col in 0..w {
        let t = col as f32 / (w.saturating_sub(1).max(1)) as f32;
        let r = (GRADIENT_WARM[0] as f32 + (GRADIENT_NEUTRAL[0] as f32 - GRADIENT_WARM[0] as f32) * t).round() as u8;
        let g = (GRADIENT_WARM[1] as f32 + (GRADIENT_NEUTRAL[1] as f32 - GRADIENT_WARM[1] as f32) * t).round() as u8;
        let b = (GRADIENT_WARM[2] as f32 + (GRADIENT_NEUTRAL[2] as f32 - GRADIENT_WARM[2] as f32) * t).round() as u8;
        buf.fill_rect(x + col as i32, y, 1, h, [r, g, b]);
    }
}

/// BL2775: snap a Kelvin value to the nearest step.
pub fn snap_kelvin(kelvin: f32) -> f32 {
    ((kelvin / TEMP_STEP).round() * TEMP_STEP).clamp(TEMP_MIN, TEMP_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_reads_and_writes() {
        let mut c = dc::DesktopConfig::default();
        assert_eq!(schedule_of(&c), "");
        c.night_light_schedule = "off".into();
        assert_eq!(schedule_of(&c), "", "the old off reads as the manual switch");
        set_schedule_in(&mut c, "sunset-to-sunrise").unwrap();
        assert_eq!(schedule_of(&c), "sunset-to-sunrise");
        set_schedule_in(&mut c, "custom").unwrap();
        assert_eq!((c.night_light_start.as_deref(), c.night_light_end.as_deref()), (Some("22:00"), Some("07:00")), "custom starts with the default window");
        set_schedule_in(&mut c, "").unwrap();
        assert_eq!(c.night_light_schedule, "");
        assert!(set_schedule_in(&mut c, "whenever").is_err());
    }

    #[test]
    fn the_custom_window_moves_in_half_hours_and_wraps() {
        let mut c = dc::DesktopConfig::default();
        set_schedule_in(&mut c, "custom").unwrap();
        shift_time_in(&mut c, false, TIME_STEP_MIN);
        assert_eq!(window_of(&c).0, "22:30");
        shift_time_in(&mut c, false, 3 * 60);
        assert_eq!(window_of(&c).0, "01:30", "past midnight");
        shift_time_in(&mut c, true, -TIME_STEP_MIN);
        assert_eq!(window_of(&c).1, "06:30");
        shift_time_in(&mut c, true, -7 * 60);
        assert_eq!(window_of(&c).1, "23:30", "before midnight");
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(fmt_hhmm(-30), "23:30");
        // unreadable times fall back to the defaults
        c.night_light_start = Some("soon".into());
        assert_eq!(window_of(&c).0, "22:00");
    }

    #[test]
    fn the_sliders_map_to_the_engines_ranges() {
        // BL2775: the temperature slider runs 2700 K (warm amber) to 6500 K in 100 K steps, default 4500 K (BL3090)
        // BL3381: range 2000..6500 K, default 4000 K
        assert_eq!(kelvin_at(0.0), 2000.0);
        assert_eq!(kelvin_at(1.0), 6500.0);
        assert_eq!(kelvin_at(0.4), 3800.0, "0.4 of 2000..6500 is 3800 K, snapped to the 100 K step");
        assert!((fraction_of(TEMP_DEFAULT) - 2000.0 / 4500.0).abs() < 1e-6, "4000 K of 2000..6500");
        let mut c = dc::DesktopConfig::default();
        assert_eq!((strength_of(&c), temperature_of(&c)), (1.0, TEMP_DEFAULT));
        assert_eq!(TEMP_DEFAULT, 4000.0, "BL3381: the default is 4000 K");
        set_strength_in(&mut c, 0.456);
        set_temperature_in(&mut c, 2700.0);
        assert_eq!((strength_of(&c), temperature_of(&c)), (0.46, 2700.0));
        set_strength_in(&mut c, 7.0);
        assert_eq!(strength_of(&c), 1.0);
    }

    #[test]
    fn the_location_row_says_where_and_when() {
        let c = dc::DesktopConfig::default();
        let denver = location_of(&c, Some("America/Denver".into()), Some((39.739, -104.984)));
        assert_eq!(denver.as_ref().map(|d| d.0.as_str()), Some("Denver, from your time zone"));
        let note = note_for(denver, 172, -6.0);
        assert!(note.starts_with("Denver, from your time zone: sunrise 05:3") && note.contains("sunset 20:3"), "{note}");
        // a latitude and longitude in the config win, and are named by number
        let mut own = dc::DesktopConfig::default();
        own.night_light_latitude = Some(51.5);
        own.night_light_longitude = Some(-0.13);
        assert_eq!(location_of(&own, Some("America/Denver".into()), Some((39.7, -105.0))).unwrap().0, "51.5, -0.1");
        assert!(note_for(None, 172, 0.0).contains("20:00 to 07:00"), "no place: say what is used");
        assert!(note_for(Some(("Tromso".into(), 69.65, 18.96)), 355, 1.0).contains("stays down"));
        let (doy, off) = today_local();
        assert!((1..=366).contains(&doy) && off.abs() <= 14.0);
    }

    #[test]
    fn the_preview_uses_the_displays_numbers() {
        // 3400 K: blue gain about 0.54 (the compositor's NL1 check measures the same), 6500 K changes nothing
        let g = gain(3400.0);
        assert!(g[2] > 0.5 && g[2] < 0.6 && g[0] == 1.0, "{g:?}");
        assert_eq!(gain(6500.0), [1.0, 1.0, 1.0]);
        let white = warmed([255, 255, 255], 3400.0, 1.0);
        assert!(white[0] > white[1] && white[1] > white[2], "warm: red over green over blue {white:?}");
        assert_eq!(warmed([255, 255, 255], 3400.0, 0.0), [255, 255, 255], "no strength, no change");
        let half = warmed([255, 255, 255], 3400.0, 0.5);
        assert!(half[2] > white[2] && half[2] < 255, "half strength is in between {half:?}");
        assert!(warmed([255, 255, 255], 2000.0, 1.0)[2] < white[2], "warmer is yellower");
    }
}

#[cfg(test)]
mod bl1835_tests {
    use super::*;

    fn cfg_with(schedule: &str) -> dc::DesktopConfig {
        let mut c = dc::DesktopConfig::default();
        c.night_light_schedule = schedule.to_string();
        c
    }

    #[test]
    fn now_flips_night_light_until_the_schedules_next_boundary() {
        let place = Some((52.0, 0.0));
        let sankasi_solar::Sun::Times { rise, set } = sankasi_solar::sun(52.0, 0.0, 172, 0.0) else { panic!() };
        let mut c = cfg_with("sunset-to-sunrise");
        assert_eq!(now_label(&c, 12.0 * 60.0, 172, 0.0, place), "Turn on now", "daytime: off, so the button turns it on");
        toggle_now_in(&mut c, 12.0 * 60.0, 172, 0.0, place);
        assert_eq!(c.night_light_now, Some(true));
        let until = c.night_light_now_until.unwrap();
        assert!((until - (171.0 * 1440.0 + set as f64)).abs() < 1e-3, "until sunset: {until}");
        assert!(on_at(&c, 15.0 * 60.0, 172, 0.0, place), "Now wins at 15:00");
        assert_eq!(now_label(&c, 15.0 * 60.0, 172, 0.0, place), "Turn off for now");
        // at night the same button turns it off, until sunrise
        let mut n = cfg_with("sunset-to-sunrise");
        assert!(on_at(&n, 23.0 * 60.0, 172, 0.0, place));
        toggle_now_in(&mut n, 23.0 * 60.0, 172, 0.0, place);
        assert_eq!(n.night_light_now, Some(false));
        assert!((n.night_light_now_until.unwrap() - (172.0 * 1440.0 + rise as f64)).abs() < 1e-3);
        assert!(!on_at(&n, 2.0 * 60.0, 173, 0.0, place), "off until sunrise");
        // Manual has no boundary: a day
        let mut m = cfg_with("");
        toggle_now_in(&mut m, 12.0 * 60.0, 172, 0.0, None);
        assert_eq!((m.night_light_now, m.night_light_now_until), (Some(true), Some(171.0 * 1440.0 + 720.0 + 1440.0)));
    }
}

// ---------------------------------------------------------------------------
// BL2774: Night Light schedule modes — headless test for Sunset to Sunrise
//         with mock geolocation verifying computed times display correctly.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2774_tests {
    use super::*;

    /// BL2774: setting Sunset to Sunrise schedule with mock geo computes and
    /// displays today's sunrise/sunset times as read-only text.
    #[test]
    fn bl2774_sunset_to_sunrise_with_mock_geo_shows_computed_times() {
        let mut cfg = dc::DesktopConfig::default();
        // Set mock geolocation (Denver, CO: 39.739°N, 104.984°W)
        cfg.night_light_latitude = Some(39.739);
        cfg.night_light_longitude = Some(-104.984);
        // Select Sunset to Sunrise schedule
        set_schedule_in(&mut cfg, "sunset-to-sunrise").unwrap();
        assert_eq!(schedule_of(&cfg), "sunset-to-sunrise");

        // Verify location is detected from manual lat/lon (not timezone)
        let loc = location_of(&cfg, Some("America/Denver".into()), Some((39.739, -104.984)));
        assert!(loc.is_some(), "BL2774: must detect location from manual lat/lon");
        let (name, lat, lon) = loc.unwrap();
        assert_eq!(name, "39.7, -105.0", "BL2774: manual geo shows coordinates (rounded to 1 decimal)");
        assert!((lat - 39.739).abs() < 0.01);
        assert!((lon - (-104.984)).abs() < 0.01);

        // Compute today's sunrise/sunset for day 172 (June 21) at UTC-6
        let sun = sankasi_solar::sun(lat, lon, 172, -6.0);
        match sun {
            sankasi_solar::Sun::Times { rise, set } => {
                // Verify the note contains both sunrise and sunset times
                let note = note_for(Some((name.clone(), lat, lon)), 172, -6.0);
                let rise_str = sankasi_solar::hhmm(rise);
                let set_str = sankasi_solar::hhmm(set);
                assert!(
                    note.contains(&rise_str),
                    "BL2774: note must contain sunrise time {}, got: {}",
                    rise_str, note
                );
                assert!(
                    note.contains(&set_str),
                    "BL2774: note must contain sunset time {}, got: {}",
                    set_str, note
                );
                // Denver summer: sunrise ~05:30-05:40, sunset ~20:20-20:35
                assert!(
                    rise >= 5.0 * 60.0 && rise <= 6.0 * 60.0,
                    "BL2774: Denver summer sunrise must be 05:00-06:00, got {} min",
                    rise
                );
                assert!(
                    set >= 20.0 * 60.0 && set <= 21.0 * 60.0,
                    "BL2774: Denver summer sunset must be 20:00-21:00, got {} min",
                    set
                );
            }
            _ => panic!("BL2774: Denver on day 172 must have normal sunrise/sunset"),
        }
    }

    /// BL2774: three schedule options are available — Off (manual), Sunset to
    /// Sunrise, and Manual (custom time pickers).
    #[test]
    fn bl2774_three_schedule_options_available() {
        assert_eq!(SCHEDULES.len(), 3, "BL2774: must have exactly 3 schedule options");
        let labels: Vec<&str> = SCHEDULES.iter().map(|(_, l)| *l).collect();
        assert!(labels.contains(&"Manual"), "BL2774: must have Manual option");
        assert!(labels.contains(&"Sunset to sunrise"), "BL2774: must have Sunset to Sunrise option");
        // The third option is Custom (time pickers) which serves as the explicit
        // manual HH:MM entry mode per the coordinator's "Manual (start/end time
        // pickers in HH:MM 24h format)" requirement.
        assert!(labels.contains(&"Custom"), "BL2774: must have Custom time picker option");
    }

    /// BL2774: selecting Sunset to Sunrise with timezone fallback (no manual
    /// lat/lon) uses zone_location for geo and displays city name.
    #[test]
    fn bl2774_sunset_to_sunrise_timezone_fallback_shows_city() {
        let mut cfg = dc::DesktopConfig::default();
        // No manual lat/lon — should fall back to timezone
        cfg.night_light_latitude = None;
        cfg.night_light_longitude = None;
        set_schedule_in(&mut cfg, "sunset-to-sunrise").unwrap();

        let loc = location_of(&cfg, Some("America/New_York".into()), Some((40.7128, -74.006)));
        assert!(loc.is_some(), "BL2774: must fall back to timezone location");
        let (name, _lat, _lon) = loc.clone().unwrap();
        assert!(
            name.contains("New York") || name.contains("from your time zone"),
            "BL2774: timezone fallback must show city name, got: {}",
            name
        );

        let note = note_for(loc, 172, -4.0);
        assert!(
            note.contains("sunrise") && note.contains("sunset"),
            "BL2774: timezone fallback note must show computed times, got: {}",
            note
        );
    }

    /// BL2774: manual lat/lon overrides timezone location when both are present.
    #[test]
    fn bl2774_manual_geo_overrides_timezone() {
        let mut cfg = dc::DesktopConfig::default();
        cfg.night_light_latitude = Some(51.5);
        cfg.night_light_longitude = Some(-0.13);
        set_schedule_in(&mut cfg, "sunset-to-sunrise").unwrap();

        let loc = location_of(&cfg, Some("America/Denver".into()), Some((39.739, -104.984)));
        assert!(loc.is_some());
        let (name, lat, lon) = loc.unwrap();
        // Must use manual coords, not Denver timezone coords
        assert_eq!(name, "51.5, -0.1", "BL2774: manual geo must override timezone");
        assert!((lat - 51.5).abs() < 0.01);
        assert!((lon - (-0.13)).abs() < 0.01);
    }

    /// BL2774: Custom schedule enables time pickers; Sunset to Sunrise disables them.
    #[test]
    fn bl2774_custom_enables_time_pickers_sunset_disables() {
        let mut cfg = dc::DesktopConfig::default();

        set_schedule_in(&mut cfg, "custom").unwrap();
        let v = view(&cfg);
        assert!(v.time_enabled, "BL2774: Custom schedule must enable time pickers");

        set_schedule_in(&mut cfg, "sunset-to-sunrise").unwrap();
        let v = view(&cfg);
        assert!(!v.time_enabled, "BL2774: Sunset to Sunrise must disable time pickers (read-only computed times)");
    }
}

// ---------------------------------------------------------------------------
// BL2778: Night Light temporary override — "Turn Off Until Tomorrow" test
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2778_tests {
    use super::*;

    /// Helper: create a config with Custom schedule 20:00–07:00.
    fn cfg_custom_20_07() -> dc::DesktopConfig {
        let mut c = dc::DesktopConfig::default();
        set_schedule_in(&mut c, "custom").unwrap();
        c.night_light_start = Some("20:00".into());
        c.night_light_end = Some("07:00".into());
        c
    }

    /// BL2778: override at 21:00 with schedule 20:00–07:00 turns light off;
    /// advancing mock clock past 07:00 clears the override and light turns back on.
    #[test]
    fn bl2778_override_turns_off_and_clears_at_next_schedule_start() {
        let mut cfg = cfg_custom_20_07();
        // No manual geo needed for custom schedule
        let place: Option<(f64, f64)> = None;
        let doy: u32 = 172; // June 21
        let offset_h: f32 = 0.0;

        // At 21:00 (1260 min), Night Light should be ON (within 20:00–07:00 window)
        let minutes_21 = 21.0 * 60.0;
        assert!(
            on_at(&cfg, minutes_21, doy, offset_h, place),
            "BL2778: Night Light must be ON at 21:00 within 20:00-07:00 schedule"
        );
        assert_eq!(
            now_label(&cfg, minutes_21, doy, offset_h, place),
            "Turn off for now",
            "BL2778: button must say 'Turn off for now' when light is on"
        );

        // Click override at 21:00 → light turns OFF until next schedule boundary
        toggle_now_in(&mut cfg, minutes_21, doy, offset_h, place);
        assert_eq!(
            cfg.night_light_now,
            Some(false),
            "BL2778: override must set night_light_now to false"
        );
        assert!(
            cfg.night_light_now_until.is_some(),
            "BL2778: override must set night_light_now_until"
        );

        // Verify light is now OFF at 21:00
        assert!(
            !on_at(&cfg, minutes_21, doy, offset_h, place),
            "BL2778: light must be OFF after override at 21:00"
        );
        assert_eq!(
            now_label(&cfg, minutes_21, doy, offset_h, place),
            "Turn on now",
            "BL2778: button must say 'Turn on now' after override"
        );

        // The override should last until the next schedule boundary.
        // For 20:00–07:00 schedule at 21:00, the next boundary is 07:00 tomorrow.
        let until = cfg.night_light_now_until.unwrap();
        let expected_until = (doy as f64) * 1440.0 + 7.0 * 60.0; // day 172 at 07:00
        assert!(
            (until - expected_until).abs() < 1.0,
            "BL2778: override must last until 07:00 next day, got until={} expected={}",
            until, expected_until
        );

        // Advance mock clock to 08:00 on day 173 (past the 07:00 boundary)
        // The override's `until` has expired, so on_at falls through to schedule logic.
        // At 08:00 on day 173, we're outside the 20:00–07:00 window → light should be OFF by schedule.
        // But the key test: the override itself has cleared (night_light_now_until is in the past).
        let minutes_08_d173 = 8.0 * 60.0;
        let doy_173: u32 = 173;

        // Override has expired: on_at should ignore night_light_now because until < current abs time
        // Current abs = (173-1)*1440 + 480 = 172*1440 + 480
        // until = 172*1440 + 420 → until < current → override expired
        let on_after_expiry = on_at(&cfg, minutes_08_d173, doy_173, offset_h, place);
        // At 08:00, outside 20:00–07:00 → schedule says OFF
        assert!(
            !on_after_expiry,
            "BL2778: at 08:00 outside schedule window, light must be OFF (schedule)"
        );

        // Now test at 21:00 on day 173 (back inside schedule window, override expired)
        let minutes_21_d173 = 21.0 * 60.0;
        let on_evening_d173 = on_at(&cfg, minutes_21_d173, doy_173, offset_h, place);
        assert!(
            on_evening_d173,
            "BL2778: at 21:00 on day 173 (override expired), light must be ON per schedule"
        );
    }

    /// BL2778: override persists across suspend/resume (simulated by not advancing
    /// the clock) — the until timestamp is absolute, not relative.
    #[test]
    fn bl2778_override_persists_across_suspend_resume() {
        let mut cfg = cfg_custom_20_07();
        let place: Option<(f64, f64)> = None;
        let doy: u32 = 172;
        let offset_h: f32 = 0.0;
        let minutes_21 = 21.0 * 60.0;

        // Toggle off at 21:00
        toggle_now_in(&mut cfg, minutes_21, doy, offset_h, place);
        let until_before = cfg.night_light_now_until.unwrap();

        // Simulate suspend/resume: same clock time, override still active
        assert!(
            !on_at(&cfg, minutes_21, doy, offset_h, place),
            "BL2778: after simulated suspend/resume at same time, light must still be OFF"
        );
        assert_eq!(
            cfg.night_light_now_until,
            Some(until_before),
            "BL2778: until timestamp must not change across suspend/resume"
        );
    }

    /// BL2778: override does not change the schedule configuration.
    #[test]
    fn bl2778_override_does_not_modify_schedule() {
        let mut cfg = cfg_custom_20_07();
        let place: Option<(f64, f64)> = None;
        let doy: u32 = 172;
        let offset_h: f32 = 0.0;
        let minutes_21 = 21.0 * 60.0;

        let schedule_before = cfg.night_light_schedule.clone();
        let start_before = cfg.night_light_start.clone();
        let end_before = cfg.night_light_end.clone();

        toggle_now_in(&mut cfg, minutes_21, doy, offset_h, place);

        assert_eq!(
            cfg.night_light_schedule, schedule_before,
            "BL2778: override must not change schedule type"
        );
        assert_eq!(
            cfg.night_light_start, start_before,
            "BL2778: override must not change start time"
        );
        assert_eq!(
            cfg.night_light_end, end_before,
            "BL2778: override must not change end time"
        );
    }

    /// BL2778: double-toggle restores original state (turn off then on again).
    #[test]
    fn bl2778_double_toggle_restores_original_state() {
        let mut cfg = cfg_custom_20_07();
        let place: Option<(f64, f64)> = None;
        let doy: u32 = 172;
        let offset_h: f32 = 0.0;
        let minutes_21 = 21.0 * 60.0;

        // Initially ON at 21:00
        assert!(on_at(&cfg, minutes_21, doy, offset_h, place));

        // First toggle: OFF
        toggle_now_in(&mut cfg, minutes_21, doy, offset_h, place);
        assert!(!on_at(&cfg, minutes_21, doy, offset_h, place));

        // Second toggle: back ON
        toggle_now_in(&mut cfg, minutes_21, doy, offset_h, place);
        assert!(
            on_at(&cfg, minutes_21, doy, offset_h, place),
            "BL2778: double toggle must restore light to ON"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2776 Tests: Per-display Night Light temperature control
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2776_tests {
    use super::*;
    use crate::desktop_config as dc;

    /// Helper: create a DesktopConfig with a global night light temperature.
    fn cfg_with_global_temp(kelvin: f32) -> dc::DesktopConfig {
        let mut cfg = dc::DesktopConfig::default();
        cfg.night_light_temperature = Some(kelvin);
        cfg
    }

    /// BL2776: two mock displays can have distinct temperatures (3000K and 5000K).
    #[test]
    fn bl2776_two_displays_have_distinct_temperatures() {
        let mut cfg = cfg_with_global_temp(4000.0);
        set_temperature_for_output(&mut cfg, "Display-A", 3000.0);
        set_temperature_for_output(&mut cfg, "Display-B", 5000.0);

        let temp_a = temperature_of_output(&cfg, "Display-A");
        let temp_b = temperature_of_output(&cfg, "Display-B");

        assert_eq!(temp_a, 3000.0, "BL2776: Display A must be 3000 K");
        assert_eq!(temp_b, 5000.0, "BL2776: Display B must be 5000 K");
        assert_ne!(temp_a, temp_b, "BL2776: displays must have distinct temperatures");
    }

    /// BL2776: output without per-output override falls back to global temperature.
    #[test]
    fn bl2776_fallback_to_global_temperature() {
        let cfg = cfg_with_global_temp(4500.0);
        let temp = temperature_of_output(&cfg, "Unknown-Output");
        assert_eq!(temp, 4500.0, "BL2776: unknown output must fall back to global 4500 K");
    }

    /// BL2776: per-output temperature is clamped to valid range.
    #[test]
    fn bl2776_per_output_temperature_clamped() {
        let mut cfg = dc::DesktopConfig::default();
        set_temperature_for_output(&mut cfg, "Test-Output", 500.0); // below min
        assert_eq!(temperature_of_output(&cfg, "Test-Output"), 1000.0, "BL2776: below-min must clamp to 1000 K");

        set_temperature_for_output(&mut cfg, "Test-Output", 9000.0); // above max
        assert_eq!(temperature_of_output(&cfg, "Test-Output"), 6500.0, "BL2776: above-max must clamp to 6500 K");
    }

    /// BL2776: night_light_temperature_per_output field exists in DesktopConfig.
    #[test]
    fn bl2776_per_output_field_exists_in_config() {
        let cfg = dc::DesktopConfig::default();
        assert!(cfg.night_light_temperature_per_output.is_empty(),
            "BL2776: default config must have empty per-output map");
    }

    /// BL2776: setting per-output temperature does not affect global temperature.
    #[test]
    fn bl2776_per_output_does_not_affect_global() {
        let mut cfg = cfg_with_global_temp(4000.0);
        set_temperature_for_output(&mut cfg, "Display-A", 3000.0);

        let global = temperature_of(&cfg);
        assert_eq!(global, 4000.0, "BL2776: global temperature must remain 4000 K after per-output set");
    }

    /// BL2776: multiple outputs can be set independently without interference.
    #[test]
    fn bl2776_multiple_outputs_independent() {
        let mut cfg = dc::DesktopConfig::default();
        set_temperature_for_output(&mut cfg, "HDMI-A-1", 2500.0);
        set_temperature_for_output(&mut cfg, "DP-1", 4000.0);
        set_temperature_for_output(&mut cfg, "eDP-1", 5500.0);

        assert_eq!(temperature_of_output(&cfg, "HDMI-A-1"), 2500.0);
        assert_eq!(temperature_of_output(&cfg, "DP-1"), 4000.0);
        assert_eq!(temperature_of_output(&cfg, "eDP-1"), 5500.0);
        assert_eq!(cfg.night_light_temperature_per_output.len(), 3,
            "BL2776: must have exactly 3 per-output entries");
    }

    /// BL2776: overwriting a per-output temperature replaces the previous value.
    #[test]
    fn bl2776_overwrite_per_output_temperature() {
        let mut cfg = dc::DesktopConfig::default();
        set_temperature_for_output(&mut cfg, "Display-A", 3000.0);
        assert_eq!(temperature_of_output(&cfg, "Display-A"), 3000.0);

        set_temperature_for_output(&mut cfg, "Display-A", 5000.0);
        assert_eq!(temperature_of_output(&cfg, "Display-A"), 5000.0,
            "BL2776: overwrite must replace previous value");
        assert_eq!(cfg.night_light_temperature_per_output.len(), 1,
            "BL2776: overwrite must not add duplicate entry");
    }

    /// BL2776: temperature_of_output function exists and is callable.
    #[test]
    fn bl2776_temperature_of_output_function_exists() {
        let cfg = dc::DesktopConfig::default();
        let _ = temperature_of_output(&cfg, "any-output");
        // If this compiles, the function exists with correct signature
    }

    /// BL2776: set_temperature_for_output function exists and is callable.
    #[test]
    fn bl2776_set_temperature_for_output_function_exists() {
        let mut cfg = dc::DesktopConfig::default();
        set_temperature_for_output(&mut cfg, "any-output", 4000.0);
        // If this compiles, the function exists with correct signature
    }
}

#[cfg(test)]
mod bl2775_tests {
    use super::*;

    #[test]
    fn bl2775_temperature_range_is_2000_to_6500() {
        // BL2775 first said 2700 to 6500; BL3381 (later) ranges the slider 2000 K to 6500 K
        assert_eq!(TEMP_MIN, 2000.0, "BL3381: minimum temperature 2000 K");
        assert_eq!(TEMP_MAX, 6500.0, "BL2775: maximum temperature 6500 K");
    }

    #[test]
    fn bl3381_default_temperature_is_4000() {
        // BL3381: the default is 4000 K
        assert_eq!(TEMP_DEFAULT, 4000.0, "BL3381: default temperature 4000 K");
    }

    #[test]
    fn bl2775_step_is_100k() {
        assert_eq!(TEMP_STEP, 100.0, "BL2775: step must be 100 K");
    }

    #[test]
    fn bl2775_gradient_colours_match_spec() {
        // BL3090 (after BL2775): the track runs #F59E0B to #3B82F6
        assert_eq!(GRADIENT_WARM, [0xF5, 0x9E, 0x0B], "BL3090: warm amber #F59E0B");
        assert_eq!(GRADIENT_NEUTRAL, [0x3B, 0x82, 0xF6], "BL3090: cool blue #3B82F6");
    }

    #[test]
    fn bl2775_snap_kelvin_rounds_to_nearest_100() {
        assert_eq!(snap_kelvin(3150.0), 3200.0, "BL2775: 3150 snaps to 3200");
        assert_eq!(snap_kelvin(3249.0), 3200.0, "BL2775: 3249 snaps to 3200");
        assert_eq!(snap_kelvin(3250.0), 3300.0, "BL2775: 3250 snaps to 3300");
        assert_eq!(snap_kelvin(4000.0), 4000.0, "BL2775: exact value unchanged");
    }

    #[test]
    fn bl2775_snap_kelvin_clamps_to_range() {
        assert_eq!(snap_kelvin(1000.0), TEMP_MIN, "BL2775: below min clamps to 2700");
        assert_eq!(snap_kelvin(9000.0), TEMP_MAX, "BL2775: above max clamps to 6500");
    }

    #[test]
    fn bl2775_fraction_and_kelvin_are_inverse() {
        for k in [2700.0, 3200.0, 4000.0, 5000.0, 6500.0] {
            let f = fraction_of(k);
            let back = kelvin_at(f as f64);
            assert!(
                (back - k).abs() < 1.0,
                "BL2775: round-trip {} -> {} -> {} failed",
                k, f, back
            );
        }
    }

    #[test]
    fn bl2775_gradient_drawing_produces_warm_to_neutral_pixels() {
        use sankasi_toolkit::render::Renderer;
        let mut buf = Renderer::new(100, 10);
        draw_temperature_gradient(&mut buf, 0, 0, 100, 10);

        // First column should be warm amber.
        let first = buf.pixels()[0];
        let first_r = ((first >> 16) & 0xFF) as u8;
        let first_g = ((first >> 8) & 0xFF) as u8;
        let first_b = (first & 0xFF) as u8;
        assert_eq!(
            [first_r, first_g, first_b],
            GRADIENT_WARM,
            "BL2775: first pixel must be warm amber"
        );

        // Last column should be neutral white.
        let last = buf.pixels()[99];
        let last_r = ((last >> 16) & 0xFF) as u8;
        let last_g = ((last >> 8) & 0xFF) as u8;
        let last_b = (last & 0xFF) as u8;
        assert_eq!(
            [last_r, last_g, last_b],
            GRADIENT_NEUTRAL,
            "BL2775: last pixel must be neutral white"
        );
    }

    #[test]
    fn bl2775_drag_to_3200k_sets_correct_value() {
        let mut cfg = dc::DesktopConfig::default();
        set_temperature_in(&mut cfg, 3200.0);
        assert_eq!(
            temperature_of(&cfg),
            3200.0,
            "BL2775: dragging to 3200 K must store 3200"
        );
    }

    #[test]
    fn bl2775_label_format_includes_kelvin_suffix() {
        let kelvin = 3200.0_f32;
        let label = format!("{} K", kelvin as u32);
        assert_eq!(label, "3200 K", "BL2775: label must read '3200 K'");
    }
}

#[cfg(test)]
mod bl3090_tests {
    use super::*;

    #[test]
    fn bl3381_default_temperature_is_4000k() {
        assert_eq!(
            TEMP_DEFAULT, 4000.0,
            "BL3381: default temperature must be 4000 K"
        );
    }

    #[test]
    fn bl3090_toggle_animation_is_instant_token_80ms() {
        assert_eq!(
            TOGGLE_ANIM_MS, 80,
            "BL3090: toggle animation must be the instant token (80 ms)"
        );
    }

    #[test]
    fn bl3090_gradient_warm_is_f59e0b() {
        assert_eq!(
            GRADIENT_WARM, [0xF5, 0x9E, 0x0B],
            "BL3090: warm gradient start must be #F59E0B"
        );
    }

    #[test]
    fn bl3090_gradient_neutral_is_3b82f6() {
        assert_eq!(
            GRADIENT_NEUTRAL, [0x3B, 0x82, 0xF6],
            "BL3090: cool gradient end must be #3B82F6"
        );
    }

    #[test]
    fn bl3090_gamma_lut_at_3000k_shifts_white_point() {
        // Build a DisplayAdjust at 3000 K (the test temperature from the spec).
        // The compositor's colour module computes per-channel gain from a
        // blackbody approximation; at 3000 K the blue channel must be
        // significantly reduced relative to red, shifting the white point warm.
        let adjust = sankasi_compositor::colour::DisplayAdjust {
            temperature_k: 3000.0,
            brightness: 1.0,
        };
        let ramps = adjust.gamma_ramps(256);
        // At full white (index 255), the blue ramp value must be less than
        // the red ramp value — this is the measurable white-point shift.
        let red_top = ramps[0][255];
        let green_top = ramps[1][255];
        let blue_top = ramps[2][255];
        assert!(
            blue_top < red_top,
            "BL3090: at 3000 K, blue ramp top ({}) must be less than red ramp top ({}) - white point must shift warm",
            blue_top, red_top
        );
        assert!(
            blue_top < green_top,
            "BL3090: at 3000 K, blue ramp top ({}) must be less than green ramp top ({})",
            blue_top, green_top
        );
        // Red should remain near-full (blackbody at 3000 K has R ≈ 1.0 gain).
        assert!(
            red_top > 60000,
            "BL3090: red ramp top at 3000 K must be near 65535, got {}",
            red_top
        );
    }

    #[test]
    fn bl3090_gamma_lut_at_6500k_is_identity() {
        let adjust = sankasi_compositor::colour::DisplayAdjust {
            temperature_k: 6500.0,
            brightness: 1.0,
        };
        assert!(
            adjust.is_identity(),
            "BL3090: 6500 K must be the identity (no colour shift)"
        );
        let ramps = adjust.gamma_ramps(256);
        // All three channels must match the straight ramp at identity.
        for i in [0, 128, 255] {
            assert_eq!(
                ramps[0][i], ramps[1][i],
                "BL3090: at 6500 K, red and green ramps must match at index {}",
                i
            );
            assert_eq!(
                ramps[1][i], ramps[2][i],
                "BL3090: at 6500 K, green and blue ramps must match at index {}",
                i
            );
        }
    }

    #[test]
    fn bl3090_schedule_dropdown_has_sunset_and_custom() {
        let labels: Vec<&str> = SCHEDULES.iter().map(|(_, l)| *l).collect();
        assert!(
            labels.contains(&"Sunset to sunrise"),
            "BL3090: schedule dropdown must include 'Sunset to sunrise'"
        );
        assert!(
            labels.contains(&"Custom"),
            "BL3090: schedule dropdown must include 'Custom'"
        );
    }
}
