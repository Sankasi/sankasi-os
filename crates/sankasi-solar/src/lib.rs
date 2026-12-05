//! Sunrise and sunset from a place and a date (NOAA's general solar position approximation, good to a couple of minutes),
//! and the place of the system's time zone read from the tz database (`/usr/share/zoneinfo/zone.tab` or `zone1970.tab`):
//! Night Light's "sunset to sunrise" needs no location service and no network.

use std::path::Path;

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

/// Sunrise and sunset at (`lat_deg`, `lon_deg`) (north and east positive) on day `day_of_year` (1..=366), in minutes after
/// midnight of a clock `utc_offset_h` hours from UTC.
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
    Sun::Times { rise: to_local(720.0 - 4.0 * (lon_deg + ha) - eqtime), set: to_local(720.0 - 4.0 * (lon_deg - ha) - eqtime) }
}

/// "HH:MM" of minutes after midnight.
pub fn hhmm(minutes: f32) -> String {
    let m = (minutes.round() as i32).rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// An ISO 6709 pair as the tz tables write it: `+DDMM+DDDMM` or `+DDMMSS+DDDMMSS` (latitude then longitude), as degrees.
pub fn parse_iso6709(s: &str) -> Option<(f64, f64)> {
    let b = s.as_bytes();
    // the longitude starts at the second sign
    let split = b.iter().enumerate().skip(1).find(|(_, c)| **c == b'+' || **c == b'-')?.0;
    let (lat, lon) = (&s[..split], &s[split..]);
    let part = |t: &str, deg_digits: usize| -> Option<f64> {
        let sign = if t.starts_with('-') { -1.0 } else { 1.0 };
        let d = &t[1..];
        if !d.bytes().all(|c| c.is_ascii_digit()) || !(d.len() == deg_digits + 2 || d.len() == deg_digits + 4) {
            return None;
        }
        let deg: f64 = d[..deg_digits].parse().ok()?;
        let min: f64 = d[deg_digits..deg_digits + 2].parse().ok()?;
        let sec: f64 = if d.len() == deg_digits + 4 { d[deg_digits + 2..].parse().ok()? } else { 0.0 };
        Some(sign * (deg + min / 60.0 + sec / 3600.0))
    };
    let (la, lo) = (part(lat, 2)?, part(lon, 3)?);
    ((-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo)).then_some((la, lo))
}

/// The coordinates of `zone` (`America/Denver`) in a tz table's text (`zone.tab` or `zone1970.tab`: country codes, coordinates,
/// zone name, comments, tab separated; `#` lines are comments).
pub fn lookup_zone(table: &str, zone: &str) -> Option<(f64, f64)> {
    table.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut f = l.split('\t');
        let (_, coords, name) = (f.next()?, f.next()?, f.next()?);
        (name == zone).then(|| parse_iso6709(coords)).flatten()
    })
}

/// The system's time zone name: `$TZ` (without a leading colon), `/etc/timezone`, or where `/etc/localtime` points.
pub fn local_zone_name() -> Option<String> {
    zone_name_from(std::env::var("TZ").ok().as_deref(), Path::new("/etc/timezone"), Path::new("/etc/localtime"))
}

pub fn zone_name_from(tz_env: Option<&str>, etc_timezone: &Path, etc_localtime: &Path) -> Option<String> {
    let clean = |s: &str| {
        let s = s.trim().trim_start_matches(':');
        (!s.is_empty() && s != "UTC" && s != "Etc/UTC" && s.contains('/') && !s.contains("..")).then(|| s.to_string())
    };
    tz_env
        .and_then(clean)
        .or_else(|| std::fs::read_to_string(etc_timezone).ok().and_then(|t| clean(&t)))
        .or_else(|| {
            let target = std::fs::read_link(etc_localtime).ok()?;
            let t = target.to_string_lossy();
            clean(t.split_once("zoneinfo/").map(|(_, z)| z).unwrap_or(&t))
        })
}

/// The place of the system's time zone, from the tz tables on disk.
pub fn zone_location() -> Option<(f64, f64)> {
    zone_location_in(Path::new("/usr/share/zoneinfo"), &local_zone_name()?)
}

pub fn zone_location_in(dir: &Path, zone: &str) -> Option<(f64, f64)> {
    ["zone.tab", "zone1970.tab"].iter().find_map(|t| lookup_zone(&std::fs::read_to_string(dir.join(t)).ok()?, zone))
}

/// "America/Port_of_Spain" -> "Port of Spain".
pub fn city_of(zone: &str) -> String {
    zone.rsplit('/').next().unwrap_or(zone).replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, h: u32, m: u32, tol: f32) -> bool {
        (a - (h * 60 + m) as f32).abs() <= tol
    }

    /// Sunrise and sunset on 21 June (day 172) and 21 December (day 355) at a few cities against the published almanac
    /// times (to 6 minutes: the approximation's own error plus rounding).
    #[test]
    fn sun_times_match_the_almanac_for_a_few_cities() {
        let t = |lat, lon, doy, off| match sun(lat, lon, doy, off) {
            Sun::Times { rise, set } => (rise, set),
            other => panic!("{other:?}"),
        };
        // Denver, UTC-6 (MDT): 05:32 / 20:31
        let (r, s) = t(39.74, -104.99, 172, -6.0);
        assert!(near(r, 5, 32, 6.0) && near(s, 20, 31, 6.0), "denver {r} {s}");
        // New York, UTC-4 (EDT): 05:25 / 20:31
        let (r, s) = t(40.71, -74.01, 172, -4.0);
        assert!(near(r, 5, 25, 6.0) && near(s, 20, 31, 6.0), "new york {r} {s}");
        // London, UTC+1 (BST): 04:43 / 21:21
        let (r, s) = t(51.51, -0.13, 172, 1.0);
        assert!(near(r, 4, 43, 6.0) && near(s, 21, 21, 6.0), "london {r} {s}");
        // Chennai, UTC+5:30: 05:44 / 18:36
        let (r, s) = t(13.08, 80.27, 172, 5.5);
        assert!(near(r, 5, 44, 6.0) && near(s, 18, 36, 6.0), "chennai {r} {s}");
        // Sydney in its winter, UTC+10: 07:00 / 16:54
        let (r, s) = t(-33.87, 151.21, 172, 10.0);
        assert!(near(r, 7, 0, 6.0) && near(s, 16, 54, 6.0), "sydney {r} {s}");
        // New York in December, UTC-5: 07:17 / 16:32
        let (r, s) = t(40.71, -74.01, 355, -5.0);
        assert!(near(r, 7, 17, 6.0) && near(s, 16, 32, 6.0), "new york december {r} {s}");
        // the poles of the day
        assert_eq!(sun(69.65, 18.96, 172, 2.0), Sun::PolarDay);
        assert_eq!(sun(69.65, 18.96, 355, 1.0), Sun::PolarNight);
    }

    #[test]
    fn iso6709_in_both_forms() {
        let (la, lo) = parse_iso6709("+4042-07400").unwrap();
        assert!((la - 40.7).abs() < 0.01 && (lo + 74.0).abs() < 0.01);
        let (la, lo) = parse_iso6709("+404251-0740023").unwrap();
        assert!((la - 40.714).abs() < 0.001 && (lo + 74.0064).abs() < 0.001);
        let (la, lo) = parse_iso6709("-3352+15113").unwrap();
        assert!((la + 33.867).abs() < 0.01 && (lo - 151.217).abs() < 0.01, "south and east: {la} {lo}");
        assert_eq!(parse_iso6709("nonsense"), None);
        assert_eq!(parse_iso6709("+9999-07400"), None, "latitude out of range");
        assert_eq!(parse_iso6709("+4042"), None);
    }

    #[test]
    fn tz_tables_are_read_by_zone_name() {
        let tab = "# comment\nUS\t+394421-1045903\tAmerica/Denver\tMountain (most areas)\nIN\t+2232+08822\tAsia/Kolkata\n";
        let (la, lo) = lookup_zone(tab, "America/Denver").unwrap();
        assert!((la - 39.739).abs() < 0.01 && (lo + 104.984).abs() < 0.01);
        assert!(lookup_zone(tab, "Asia/Kolkata").is_some());
        assert_eq!(lookup_zone(tab, "Mars/Olympus"), None);
        assert_eq!(city_of("America/Port_of_Spain"), "Port of Spain");
    }

    #[test]
    fn the_zone_name_comes_from_tz_etc_timezone_or_the_localtime_link() {
        let dir = std::env::temp_dir().join(format!("solar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("zoneinfo/Europe")).unwrap();
        let (tz, lt) = (dir.join("timezone"), dir.join("localtime"));
        assert_eq!(zone_name_from(Some(":Asia/Tokyo"), &tz, &lt).as_deref(), Some("Asia/Tokyo"));
        std::fs::write(&tz, "Europe/Paris\n").unwrap();
        assert_eq!(zone_name_from(None, &tz, &lt).as_deref(), Some("Europe/Paris"));
        std::fs::remove_file(&tz).unwrap();
        std::os::unix::fs::symlink("zoneinfo/Europe/Berlin", &lt).unwrap();
        assert_eq!(zone_name_from(None, &tz, &lt).as_deref(), Some("Europe/Berlin"));
        // UTC has no place
        std::fs::remove_file(&lt).unwrap();
        std::os::unix::fs::symlink("../usr/share/zoneinfo/UTC", &lt).unwrap();
        assert_eq!(zone_name_from(None, &tz, &lt), None);
        assert_eq!(zone_name_from(Some("../../etc/passwd"), &tz, &lt), None, "a name cannot climb out of the tz directory");
        // a zone dir with a table
        std::fs::write(dir.join("zone.tab"), "DE\t+5230+01322\tEurope/Berlin\n").unwrap();
        assert!(zone_location_in(&dir, "Europe/Berlin").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hhmm_formats() {
        assert_eq!(hhmm(332.4), "05:32");
        assert_eq!(hhmm(-30.0), "23:30");
    }
}
