/// BL1181: battery time remaining tooltip — headless test asserts the
/// tooltip text shown on battery hover includes the estimated time
/// remaining (discharging) or until full (charging), sourced from UPower.
use super::*;
use crate::bar::{BarLayout, Element};
use std::{fs, os::unix::fs::PermissionsExt};

fn upower_fixture(info: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let command = dir.path().join("upower");
    fs::write(
        &command,
        format!(
            "#!/bin/sh\n\
             [ \"$LC_ALL\" = C ] || exit 3\n\
             case \"$*\" in\n\
             '--show-info /org/freedesktop/UPower/devices/DisplayDevice') cat <<'UP_INFO'\n\
             {info}\n\
             UP_INFO\n\
             ;;\n\
             *) exit 2;;\n\
             esac\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&command, fs::Permissions::from_mode(0o700)).unwrap();
    (dir, command)
}

#[test]
fn bl1181_battery_tooltip_shows_time_remaining_when_discharging() {
    let (_dir, command) = upower_fixture(
        "  battery\n    present: yes\n    state: discharging\n    percentage: 63%\n    time to empty: 2.23333 hours",
    );
    let battery = power_status::read(&command).expect("BL1181: must parse discharging battery");
    assert_eq!(battery.percent, 63);
    assert!(!battery.charging);
    assert_eq!(battery.time, "2h 14m", "BL1181: time remaining must be formatted");

    let mut layout = BarLayout::default();
    layout.elements.push((
        Element::Power {
            battery: true,
            charging: false,
            percent: battery.percent,
            time: battery.time.clone(), ac_online: false
        },
        0.0,
        0.0,
        28.0,
    ));
    let tooltip = layout.elements[0].0.tooltip_label();
    assert_eq!(
        tooltip, "Battery: 63%, 2h 14m remaining",
        "BL1181: discharging tooltip must include time remaining"
    );
    assert!(
        tooltip.contains("remaining"),
        "BL1181: discharging tooltip must say 'remaining'"
    );
}

#[test]
fn bl1181_battery_tooltip_shows_time_until_full_when_charging() {
    let (_dir, command) = upower_fixture(
        "  battery\n    present: yes\n    state: charging\n    percentage: 45%\n    time to empty: 8 hours\n    time to full: 1.5 hours",
    );
    let battery = power_status::read(&command).expect("BL1181: must parse charging battery");
    assert_eq!(battery.percent, 45);
    assert!(battery.charging);
    assert_eq!(battery.time, "1h 30m", "BL1181: time until full must be formatted");

    let mut layout = BarLayout::default();
    layout.elements.push((
        Element::Power {
            battery: true,
            charging: true,
            percent: battery.percent,
            time: battery.time.clone(), ac_online: false
        },
        0.0,
        0.0,
        28.0,
    ));
    let tooltip = layout.elements[0].0.tooltip_label();
    assert_eq!(
        tooltip, "Battery: 45% (charging), 1h 30m until full",
        "BL1181: charging tooltip must include time until full"
    );
    assert!(
        tooltip.contains("until full"),
        "BL1181: charging tooltip must say 'until full'"
    );
}

#[test]
fn bl1181_battery_tooltip_omits_time_when_estimate_unavailable() {
    let (_dir, command) = upower_fixture(
        "  battery\n    present: yes\n    state: fully-charged\n    percentage: 100%",
    );
    let battery = power_status::read(&command).expect("BL1181: must parse fully-charged battery");
    assert_eq!(battery.percent, 100);
    assert!(battery.time.is_empty(), "BL1181: no estimate when fully charged");

    let mut layout = BarLayout::default();
    layout.elements.push((
        Element::Power {
            battery: true,
            charging: false,
            percent: battery.percent,
            time: battery.time.clone(), ac_online: false
        },
        0.0,
        0.0,
        28.0,
    ));
    let tooltip = layout.elements[0].0.tooltip_label();
    assert_eq!(
        tooltip, "Battery: 100%",
        "BL1181: tooltip without estimate must show percentage only"
    );
    assert!(
        !tooltip.contains("remaining") && !tooltip.contains("until full"),
        "BL1181: tooltip must not mention time when estimate is unavailable"
    );
}