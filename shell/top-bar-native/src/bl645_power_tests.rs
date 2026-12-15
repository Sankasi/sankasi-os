use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

/// BL1721: write the fixture script atomically (write → chmod → rename) so
/// parallel test forks never see a half-written or non-executable script
/// (ETXTBSY / EACCES). The old write-then-chmod on the final path raced
/// with Command::new in sibling tests sharing the same temp directory
/// layout, causing sporadic None returns from read_upower_battery_with.
fn upower_fixture(info: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let command = dir.path().join("upower");
    let tmp = dir.path().join("upower.tmp");
    fs::write(&tmp, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$0.calls\"\n[ \"$LC_ALL\" = C ] || exit 3\ncase \"$*\" in\n'--enumerate') printf '/org/freedesktop/UPower/devices/DisplayDevice\\n';;\n'--show-info /org/freedesktop/UPower/devices/DisplayDevice') cat <<'UP_INFO'\n{info}\nUP_INFO\n;;\n*) exit 2;;\nesac\n")).unwrap();
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).unwrap();
    fs::rename(&tmp, &command).unwrap();
    // exec of a script written an instant ago can see ETXTBSY while a parallel test's fork still holds the write descriptor (the
    // descriptor is closed in that child at its exec): run it once and try again until it starts, so the test's own call never races
    // (BL2487's neighbour fix, as the files open-with test does). The probe's call line is removed again.
    for tries in 0..200 {
        match std::process::Command::new(&command).arg("--probe").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status() {
            Err(e) if e.raw_os_error() == Some(26) && tries < 199 => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(e) => panic!("the fixture does not start: {e}"),
            Ok(_) => break,
        }
    }
    let _ = fs::remove_file(dir.path().join("upower.calls"));
    (dir, command)
}

#[test]
fn bl645_upower_cli_battery_section_reaches_the_bar() {
    let (_dir, command) = upower_fixture("  power supply: yes\n  battery\n    present: yes\n    state: discharging\n    percentage: 63%\n    time to empty: 2.23333 hours");
    assert_eq!(
        read_upower_battery_with(&command),
        Some((63, false)),
        "UPower prints the kind as a battery section, not a type: property"
    );
}

#[test]
fn bl645_display_snapshot_updates_glyph_tooltip_and_clears_stale_battery() {
    let mut host = HostStatus::default();
    let mut status = SystemStatus::default();
    let mut layout = crate::bar::BarLayout::default();
    layout.elements.push((
        crate::bar::Element::Power {
            battery: false,
            charging: false,
            percent: 0,
            time: String::new(), ac_online: false
        },
        0.0,
        0.0,
        28.0,
    ));
    for (info, icon, tooltip) in [
        ("  battery\n    present: yes\n    state: discharging\n    percentage: 63%\n    time to empty: 2.23333 hours", "battery", "Battery: 63%, 2h 14m remaining"),
        ("  battery\n    present: yes\n    state: charging\n    percentage: 64.6%\n    time to empty: 8 hours\n    time to full: 45 minutes", "battery-charging", "Battery: 65% (charging), 45m until full"),
        ("  ups\n    present: yes\n    state: discharging\n    percentage: 40%\n    time to empty: 1 minute", "battery", "Battery: 40%, 1m remaining"),
        ("  battery\n    present: yes\n    state: fully-charged\n    percentage: 100%\n    time to empty: 2 hours", "battery", "Battery: 100%"),
        ("  battery\n    present: no\n    state: discharging\n    percentage: 0%", "plug", "Power"),
        ("  mouse\n    present: yes\n    percentage: 20%", "plug", "Power"),
    ] {
        let (_dir, command) = upower_fixture(info);
        host.apply_power(power_status::read(&command));
        assert_eq!(fs::read_to_string(command.with_file_name("upower.calls")).unwrap(), "--show-info /org/freedesktop/UPower/devices/DisplayDevice\n", "glyph and estimate must come from a single composite-device query");
        status.apply_host(&host);
        // BL9654: ac_online threads sysfs AC state; defaults to false in existing tests.
        layout.sync_power(status.battery_available, status.battery_charging, status.battery_percent, status.battery_ac_online, &status.battery_time_remaining);
        assert_eq!(crate::bar::power_icon(status.battery_available, status.battery_charging, status.battery_ac_online), icon);
        assert_eq!(layout.elements[0].0.tooltip_label(), tooltip);
    }
    assert!(!status.battery_available);
    assert_eq!(status.battery_percent, 0);
    assert!(status.battery_time_remaining.is_empty());
}

#[test]
fn bl645_invalid_percent_is_not_a_fake_critical_battery_and_bad_estimates_are_hidden() {
    for percent in ["NaN", "inf", "-1", "101", "unknown"] {
        let (_dir, command) = upower_fixture(&format!(
            "  battery\n    present: yes\n    state: discharging\n    percentage: {percent}%"
        ));
        assert!(
            power_status::read(&command).is_none(),
            "invalid percentage {percent}"
        );
    }
    for time in [
        "NaN hours",
        "inf hours",
        "-3 hours",
        "0 minutes",
        "unknown",
        "1e308 hours",
    ] {
        let (_dir, command) = upower_fixture(&format!("  battery\n    present: yes\n    state: discharging\n    percentage: 63%\n    time to empty: {time}"));
        let battery = power_status::read(&command).unwrap();
        assert_eq!(battery.percent, 63);
        assert!(battery.time.is_empty(), "invalid estimate {time}");
    }
    assert!(power_status::read(std::path::Path::new("/absent/upower")).is_none());
}

/// BL1037: power indicator accuracy — battery icon reflects real UPower
/// percentage and charging state. This headless test mocks UPower at
/// exactly 25% charging and asserts the icon variant is "battery-charging"
/// and the parsed percent matches the fixture value.
#[test]
fn bl1037_battery_icon_reflects_25_percent_charging_from_upower() {
    let (_dir, command) = upower_fixture(
        "  battery\n    present: yes\n    state: charging\n    percentage: 25%\n    time to full: 1.5 hours",
    );

    let battery = power_status::read(&command)
        .expect("BL1037: must parse UPower output at 25% charging");

    assert_eq!(
        battery.percent, 25,
        "BL1037: parsed percent must match UPower fixture (got {})",
        battery.percent
    );
    assert!(
        battery.charging,
        "BL1037: charging state must be true when UPower reports 'state: charging'"
    );

    // The bar's power_icon must select the charging variant for a
    // battery that is both available and actively charging.
    // power_icon takes (battery_available, charging). A successful parse
    // means the battery is available (present: yes was checked inside read).
    // BL9654: ac_online threads sysfs AC state; defaults to false in existing tests.
    let icon = crate::bar::power_icon(true, battery.charging, false);
    assert_eq!(
        icon, "battery-charging",
        "BL1037: 25%/charging must produce battery-charging icon, got '{icon}'"
    );

    // Verify the icon differs from both the plain battery and plug
    // variants, confirming distinct glyphs per state.
    assert_ne!(
        icon,
        crate::bar::power_icon(true, false, false),
        "BL1037: charging icon must differ from discharging battery icon"
    );
    assert_ne!(
        icon,
        crate::bar::power_icon(false, false, false),
        "BL1037: charging icon must differ from mains-only plug icon"
    );

    // Tooltip must include the percentage when charging.
    let label = crate::bar::battery_label(true, battery.charging, false, battery.percent);
    assert!(
        label.as_deref() == Some("25%"),
        "BL1037: charging battery label must show '25%', got {:?}",
        label
    );
}
