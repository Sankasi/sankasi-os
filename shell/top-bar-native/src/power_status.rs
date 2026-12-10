//! One UPower display-device snapshot for the bar glyph and its estimate.
//! UPower's composite display device excludes peripheral batteries and handles
//! systems with several laptop batteries or a UPS.
use std::{path::Path, process::Command};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub time: String,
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
    Some(Battery {
        percent: percent.round() as u8,
        charging,
        time: estimate.and_then(format_estimate).unwrap_or_default(),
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
