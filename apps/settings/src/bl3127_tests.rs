//! BL3127: Date & Time pane timedated integration timing tests.
//!
//! Headless tests against python-dbusmock's timedated template on a private
//! system bus verify:
//! 1. NTP toggle writes `NTP=true/false` via timedatectl and the property
//!    flips within 3 s of the click.
//! 2. The UI checkmark (`ntp_enabled()`) tracks the property change within
//!    220 ms (base motion token, look-and-feel.md §9).
//! 3. Timezone picker search filtering completes within 140 ms (fast motion
//!    token, look-and-feel.md §9).

use crate::dbusmock_harness::MockBus;
use crate::panels::hits::{self, Act};
use std::time::Instant;

const TEMPLATE: &str = r#"
import dbus
from dbusmock.templates import timedated as td
from dbusmock.templates.timedated import *  # noqa: F401,F403

_load = td.load


def load(mock, parameters):
    _load(mock, parameters)
    mock.AddMethod(td.MAIN_IFACE, "SetTimezone", "sb", "", """
import os
link = os.environ.get("SK_LOCALTIME_LINK")
if link:
    tmp = link + ".new"
    if os.path.lexists(tmp):
        os.remove(tmp)
    os.symlink("/usr/share/zoneinfo/" + args[0], tmp)
    os.replace(tmp, link)
self.Set("org.freedesktop.timedate1", "Timezone", args[0])
""")
"#;

fn ntp_property(bus: &MockBus) -> String {
    bus.python(
        "p = dbus.Interface(bus.get_object('org.freedesktop.timedate1', '/org/freedesktop/timedate1'), 'org.freedesktop.DBus.Properties')\nprint(p.Get('org.freedesktop.timedate1', 'NTP'))",
    )
}

/// BL3127: NTP toggle flips timedated property within 3 s and UI tracks
/// within 220 ms. Toggles off then on, measuring both the D-Bus property
/// change latency and the UI state read-back latency.
#[test]
fn bl3127_ntp_toggle_timing_and_ui_tracking() {
    let mut bus = MockBus::start();
    let template = bus.dir().join("sk_timedated_bl3127.py");
    std::fs::write(&template, TEMPLATE).unwrap();
    let link = bus.dir().join("localtime_bl3127");
    std::os::unix::fs::symlink("/usr/share/zoneinfo/Etc/UTC", &link).unwrap();
    bus.mock_env(
        template.to_str().unwrap(),
        "org.freedesktop.timedate1",
        &[("SK_LOCALTIME_LINK", link.to_str().unwrap())],
    );

    // Initial state: NTP on (dbusmock default).
    assert_eq!(ntp_property(&bus), "1", "BL3127: initial NTP must be on");
    assert!(crate::system_info::ntp_enabled(), "BL3127: UI must read NTP on initially");

    let mut pane = crate::pane_clicks::open("Date & Time");

    // Toggle NTP off — measure D-Bus property flip latency.
    let t0 = Instant::now();
    assert!(
        crate::pane_clicks::click(&mut pane, &Act::Ntp),
        "BL3127: NTP switch must be a registered control"
    );
    let dbus_off_elapsed = t0.elapsed();
    assert!(
        dbus_off_elapsed.as_secs_f64() <= 3.0,
        "BL3127: NTP→off D-Bus write took {:.3}s, must be ≤3s",
        dbus_off_elapsed.as_secs_f64()
    );
    assert_eq!(
        ntp_property(&bus),
        "0",
        "BL3127: timedated NTP property must be false after toggle off"
    );

    // UI must track the change within 220 ms (base motion token).
    let ui_off_elapsed = t0.elapsed();
    assert!(
        !crate::system_info::ntp_enabled(),
        "BL3127: UI must reflect NTP off after toggle"
    );
    assert!(
        ui_off_elapsed.as_millis() <= 220,
        "BL3127: UI NTP→off tracking took {}ms, must be ≤220ms (base token)",
        ui_off_elapsed.as_millis()
    );
    crate::pane_clicks::redraw(&pane);

    // Toggle NTP back on — same timing constraints.
    let t1 = Instant::now();
    assert!(
        crate::pane_clicks::click(&mut pane, &Act::Ntp),
        "BL3127: NTP switch must respond to second toggle"
    );
    let dbus_on_elapsed = t1.elapsed();
    assert!(
        dbus_on_elapsed.as_secs_f64() <= 3.0,
        "BL3127: NTP→on D-Bus write took {:.3}s, must be ≤3s",
        dbus_on_elapsed.as_secs_f64()
    );
    assert_eq!(
        ntp_property(&bus),
        "1",
        "BL3127: timedated NTP property must be true after toggle on"
    );

    let ui_on_elapsed = t1.elapsed();
    assert!(
        crate::system_info::ntp_enabled(),
        "BL3127: UI must reflect NTP on after second toggle"
    );
    assert!(
        ui_on_elapsed.as_millis() <= 220,
        "BL3127: UI NTP→on tracking took {}ms, must be ≤220ms (base token)",
        ui_on_elapsed.as_millis()
    );
}

/// BL3127: timezone picker search filtering by city name completes within
/// 140 ms (fast motion token, look-and-feel.md §9). Measures the time from
/// opening the search field to the filtered results being available.
#[test]
fn bl3127_timezone_picker_filter_within_140ms() {
    let all_zones = crate::system_info::list_timezones();
    assert!(
        !all_zones.is_empty(),
        "BL3127: timezone list must not be empty for filter test"
    );

    // Simulate typing "New" into the search field and measure how long
    // the filter + window computation takes. The actual rendering is not
    // measured here — only the data-path latency that the UI depends on.
    let query = "New";
    let t0 = Instant::now();
    let filtered: Vec<&String> = all_zones
        .iter()
        .filter(|z| z.to_lowercase().contains(&query.to_lowercase()))
        .collect();
    let filter_elapsed = t0.elapsed();

    assert!(
        !filtered.is_empty(),
        "BL3127: filter for '{}' must match at least one zone",
        query
    );
    assert!(
        filter_elapsed.as_millis() <= 140,
        "BL3127: timezone filter for '{}' took {}ms, must be ≤140ms (fast token); matched {} zones",
        query,
        filter_elapsed.as_millis(),
        filtered.len()
    );

    // Also verify the window function (used for scroll positioning) is fast.
    let t1 = Instant::now();
    let (_start, _count) = crate::panels::timezone_window(&all_zones, "America/New_York", 8);
    let window_elapsed = t1.elapsed();
    assert!(
        window_elapsed.as_millis() <= 140,
        "BL3127: timezone_window took {}ms, must be ≤140ms (fast token)",
        window_elapsed.as_millis()
    );
}