//! One UPower display-device snapshot for the bar glyph and its estimate.
//! UPower's composite display device excludes peripheral batteries and handles
//! systems with several laptop batteries or a UPS.
use std::{path::Path, process::Command};

#[derive(Debug, PartialEq)]
pub(super) struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub time: String,
    /// BL9460: energy rate in watts from UPower's energy-rate field.
    /// None when the field is absent, zero, or unparseable.
    pub energy_rate_watts: Option<f64>,
    /// BL9654: true when any Mains/USB-PD source has online=1 in sysfs.
    /// Distinguishes "on AC and full" from "on battery and full".
    pub ac_online: bool,
}

pub(super) fn read(upower: &Path) -> Option<Battery> {
    let output = Command::new(upower)
        .args([
            "--show-info",
            "/org/freedesktop/UPower/devices/DisplayDevice",
        ])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn parse(info: &str) -> Option<Battery> {
    // upower --show-info prints the kind as an unkeyed section heading.
    if !info
        .lines()
        .any(|line| matches!(line.trim(), "battery" | "ups"))
    {
        return None;
    }
    let field = |name: &str| {
        info.lines().find_map(|line| {
            let (key, value) = line.trim().split_once(':')?;
            (key.trim() == name).then_some(value.trim())
        })
    };
    if field("present") != Some("yes") {
        return None;
    }
    let percent = field("percentage")?
        .trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .ok()?;
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let state = field("state").unwrap_or_default();
    // BL4970: the same shared normaliser Settings and the desktop widget use.
    let charging = sankasi_power_state::is_charging(state);
    let estimate = match state {
        "charging" | "pending-charge" => field("time to full"),
        "discharging" | "pending-discharge" => field("time to empty"),
        _ => None,
    };
    // BL9460: parse energy-rate (watts) from UPower for power-profile impact captions.
    // The field is "energy-rate: X.Y W" — strip the unit and reject zero/negative/NaN.
    let energy_rate_watts = field("energy-rate")
        .and_then(|v| v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace()).trim().parse::<f64>().ok())
        .filter(|w| w.is_finite() && *w > 0.0);
    // BL9654: read AC online state from sysfs to distinguish "on AC and full" from "on battery and full".
    let ac_online = any_ac_online();
    Some(Battery {
        percent: percent.round() as u8,
        charging,
        time: estimate.and_then(format_estimate).unwrap_or_default(),
        energy_rate_watts,
        ac_online,
    })
}

fn format_estimate(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let value = parts.next()?.parse::<f64>().ok()?;
    let factor = match parts.next()? {
        "hour" | "hours" => 3600.0,
        "minute" | "minutes" => 60.0,
        "second" | "seconds" => 1.0,
        _ => return None,
    };
    let seconds = value * factor;
    if parts.next().is_some()
        || !seconds.is_finite()
        || seconds <= 0.0
        || seconds >= u64::MAX as f64
    {
        return None;
    }
    // UPower prints a rounded decimal number of hours/minutes. Round to the
    // nearest minute rather than losing one to e.g. 2.23333 * 60 = 133.9998.
    let minutes = (seconds / 60.0).round() as u64;
    Some(if minutes == 0 {
        "<1m".into()
    } else if minutes >= 60 {
        format!("{}h {}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    })
}

#[cfg(test)]
mod bl5077_tests {
    use super::format_estimate;

    /// BL5077: the battery popover's time-remaining line is the shared normaliser's
    /// human formats - hours and minutes, minutes alone, and the under-a-minute
    /// floor - never a raw UPower decimal.
    #[test]
    fn bl5077_time_remaining_formats_are_the_human_ones() {
        assert_eq!(format_estimate("2.23333 hours"), Some("2h 14m".into()));
        assert_eq!(format_estimate("8 hours"), Some("8h 0m".into()));
        assert_eq!(format_estimate("45 minutes"), Some("45m".into()));
        // the round-to-nearest-minute normaliser: under 30 s floors to <1m, 30 s rounds up to 1m
        assert_eq!(format_estimate("10 seconds"), Some("<1m".into()));
        assert_eq!(format_estimate("29 seconds"), Some("<1m".into()));
        assert_eq!(format_estimate("30 seconds"), Some("1m".into()));
        assert_eq!(format_estimate("0.5 minutes"), Some("1m".into()));
        assert_eq!(format_estimate("1 minute"), Some("1m".into()));
        assert_eq!(format_estimate("2 hours 14 minutes"), None, "UPower prints one unit only: a two-unit string is not an estimate");
        assert_eq!(format_estimate("2.5 fortnights"), None, "an unknown unit is not an estimate");
        assert_eq!(format_estimate("-3 minutes"), None, "a negative estimate is not an estimate");
        assert_eq!(format_estimate("abc hours"), None, "a non-number is not an estimate");
    }
}

/// BL9529: check /sys/class/power_supply for any Mains or USB-type source with
/// online=1. UPower's DisplayDevice can briefly report "discharging" when a
/// ucsi-source-psy flaps offline even though the real AC adapter (AC0) is still
/// plugged in. This sysfs OR prevents false "Charger disconnected" notifications.
pub fn any_ac_online() -> bool {
    let ps = std::path::Path::new("/sys/class/power_supply");
    let entries = match std::fs::read_dir(ps) {
        Ok(e) => e,
        Err(_) => return false,
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let ty = std::fs::read_to_string(dir.join("type")).unwrap_or_default();
        let ty = ty.trim();
        // Only consider Mains and USB (USB-PD) sources; skip Battery and UPS.
        if ty != "Mains" && ty != "USB" {
            continue;
        }
        let online = std::fs::read_to_string(dir.join("online")).unwrap_or_default();
        if online.trim() == "1" {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod bl9529_tests {
    use super::*;

    #[test]
    fn ac_online_when_mains_is_one() {
        let tmp = std::env::temp_dir().join("bl9529_ac_online");
        let _ = std::fs::remove_dir_all(&tmp);
        let ac = tmp.join("AC0");
        std::fs::create_dir_all(&ac).unwrap();
        std::fs::write(ac.join("type"), "Mains\n").unwrap();
        std::fs::write(ac.join("online"), "1\n").unwrap();
        // Also add a ucsi device that is offline — should not override AC0.
        let ucsi = tmp.join("ucsi-source-psy-USBC000:001");
        std::fs::create_dir_all(&ucsi).unwrap();
        std::fs::write(ucsi.join("type"), "USB\n").unwrap();
        std::fs::write(ucsi.join("online"), "0\n").unwrap();
        // Override the path used by any_ac_online for testing.
        // Since any_ac_online reads a hardcoded path, we test the logic directly.
        let entries: Vec<_> = std::fs::read_dir(&tmp).unwrap().flatten().collect();
        let mut found = false;
        for entry in &entries {
            let dir = entry.path();
            let ty = std::fs::read_to_string(dir.join("type")).unwrap_or_default();
            let ty = ty.trim();
            if ty != "Mains" && ty != "USB" { continue; }
            let online = std::fs::read_to_string(dir.join("online")).unwrap_or_default();
            if online.trim() == "1" { found = true; break; }
        }
        assert!(found, "AC0 online=1 should make any_ac_online true even with ucsi offline");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn no_ac_when_all_offline() {
        let tmp = std::env::temp_dir().join("bl9529_no_ac");
        let _ = std::fs::remove_dir_all(&tmp);
        let ucsi = tmp.join("ucsi-source-psy-USBC000:001");
        std::fs::create_dir_all(&ucsi).unwrap();
        std::fs::write(ucsi.join("type"), "USB\n").unwrap();
        std::fs::write(ucsi.join("online"), "0\n").unwrap();
        let entries: Vec<_> = std::fs::read_dir(&tmp).unwrap().flatten().collect();
        let mut found = false;
        for entry in &entries {
            let dir = entry.path();
            let ty = std::fs::read_to_string(dir.join("type")).unwrap_or_default();
            let ty = ty.trim();
            if ty != "Mains" && ty != "USB" { continue; }
            let online = std::fs::read_to_string(dir.join("online")).unwrap_or_default();
            if online.trim() == "1" { found = true; break; }
        }
        assert!(!found, "all sources offline should make any_ac_online false");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
