//! BL2157: Date & Time against systemd-timedated's D-Bus API as implemented by python-dbusmock (its `timedated` template, not the real
//! daemon) on a private system bus (`dbusmock_harness`). Settings' real `timedatectl` runs against it. The mock keeps its properties
//! only, so a small wrapper template does what the real daemon also does on SetTimezone: re-point the zone link (here a private
//! `localtime` link, not /etc/localtime). The shell clock and the calendar read the zone through libc's tz database exactly as
//! `date` does, so the clock check runs `date` with TZ pointing at that link: it is not the compositor's own clock widget.
use crate::dbusmock_harness::MockBus;
use crate::panels::hits::{self, Act};

const TEMPLATE: &str = r#"
import dbus
from dbusmock.templates import timedated as td
from dbusmock.templates.timedated import *  # noqa: F401,F403

_load = td.load


def load(mock, parameters):
    _load(mock, parameters)
    mock.AddMethod(td.MAIN_IFACE, "SetTimezone", "sb", "", """
import os
link = os.environ["SK_LOCALTIME_LINK"]
tmp = link + ".new"
if os.path.lexists(tmp):
    os.remove(tmp)
os.symlink("/usr/share/zoneinfo/" + args[0], tmp)
os.replace(tmp, link)
self.Set("org.freedesktop.timedate1", "Timezone", args[0])
""")
"#;

fn property(bus: &MockBus, name: &str) -> String {
    bus.python(&format!(
        "p = dbus.Interface(bus.get_object('org.freedesktop.timedate1', '/org/freedesktop/timedate1'), 'org.freedesktop.DBus.Properties')\nprint(p.Get('org.freedesktop.timedate1', '{name}'))"
    ))
}

/// What the clock and the calendar show at `epoch` in the zone the link points at: UTC offset and the day of the month.
fn clock_at(link: &std::path::Path, epoch: i64) -> (String, String) {
    let out = std::process::Command::new("date")
        .env_clear()
        .env("TZ", format!(":{}", link.display()))
        .args(["-d", &format!("@{epoch}"), "+%z %d"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (off, day) = text.split_once(' ').unwrap();
    (off.into(), day.into())
}

#[test]
fn bl2157_date_time_pane_sets_the_dbusmock_timedated_zone_and_ntp_and_the_clock_follows() {
    let mut bus = MockBus::start();
    let template = bus.dir().join("sk_timedated.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    let link = bus.dir().join("localtime");
    std::os::unix::fs::symlink("/usr/share/zoneinfo/Etc/UTC", &link).unwrap();
    bus.mock_env(template.to_str().unwrap(), "org.freedesktop.timedate1", &[("SK_LOCALTIME_LINK", link.to_str().unwrap())]);
    assert_eq!(property(&bus, "Timezone"), "Etc/Utc");

    let mut pane = crate::pane_clicks::open("Date & Time");
    // 2026-11-28 23:30 UTC: still the 28th in New York, already the 29th in Kolkata
    let epoch = 1_795_908_600;
    assert_eq!(clock_at(&link, epoch), ("+0000".into(), "28".into()));

    // choosing America/New_York in the pane changes timedated's property, and with it the clock offset and today's date
    hits::perform(&Act::Timezone("America/New_York".into())).expect("set-timezone through timedatectl");
    assert_eq!(property(&bus, "Timezone"), "America/New_York");
    assert_eq!(crate::system_info::timezone(), "America/New_York", "the pane reads the zone back from timedated");
    assert_eq!(clock_at(&link, epoch), ("-0500".into(), "28".into()));
    crate::pane_clicks::redraw(&pane);

    hits::perform(&Act::Timezone("Asia/Kolkata".into())).expect("set-timezone through timedatectl");
    assert_eq!(property(&bus, "Timezone"), "Asia/Kolkata");
    assert_eq!(crate::system_info::timezone(), "Asia/Kolkata");
    assert_eq!(clock_at(&link, epoch), ("+0530".into(), "29".into()), "the calendar's today cell moves to the 29th");
    crate::pane_clicks::redraw(&pane);

    // the NTP switch toggles the service state and reads it back
    assert_eq!(property(&bus, "NTP"), "1");
    assert!(crate::system_info::ntp_enabled());
    assert!(crate::pane_clicks::click(&mut pane, &Act::Ntp), "the NTP switch is a registered control");
    assert_eq!(property(&bus, "NTP"), "0");
    assert!(!crate::system_info::ntp_enabled());
    crate::pane_clicks::redraw(&pane);
    assert!(crate::pane_clicks::click(&mut pane, &Act::Ntp));
    assert_eq!(property(&bus, "NTP"), "1");
    assert!(crate::system_info::ntp_enabled());
}
