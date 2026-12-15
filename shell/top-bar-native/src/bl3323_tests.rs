//! BL3323: top-bar battery menu accessibility — announcement format, >24 h time filter, radio checked state.

use super::{describe_live, over_24h};
use crate::bar::Element;
use sankasi_toolkit::focus::Role;

/// BL3323: over_24h returns false for times under 24 hours.
#[test]
fn bl3323_over_24h_false_for_short_times() {
    assert!(!over_24h("1h 30m"));
    assert!(!over_24h("23h 59m"));
    assert!(!over_24h("45m"));
    assert!(!over_24h("<1m"));
}

/// BL3323: over_24h returns true for times at or above 24 hours.
#[test]
fn bl3323_over_24h_true_for_long_times() {
    assert!(over_24h("24h 0m"));
    assert!(over_24h("25h 0m"));
    assert!(over_24h("48h 30m"));
    assert!(over_24h("1440m"));
}

/// BL3323: battery announcement uses "<N>% battery" format without charging/discharging.
#[test]
fn bl3323_battery_announcement_format() {
    let power = |charging: bool, percent: u8, time: &str| Element::Power { battery: true, charging, percent, time: time.into(), ac_online: false };
    assert_eq!(describe_live(&power(true, 87, "1h 30m"), None).unwrap().1, "87% battery, 1h 30m estimated");
    assert_eq!(describe_live(&power(false, 63, "2h 14m"), None).unwrap().1, "63% battery, 2h 14m estimated");
    assert_eq!(describe_live(&power(false, 5, ""), None).unwrap().1, "5% battery");
    // Charging vs discharging does not change the announcement text.
    assert_eq!(
        describe_live(&power(true, 50, "3h 0m"), None).unwrap().1,
        describe_live(&power(false, 50, "3h 0m"), None).unwrap().1
    );
}

/// BL3323: time remaining is omitted when it exceeds 24 hours.
#[test]
fn bl3323_time_omitted_when_over_24h() {
    let power = |percent: u8, time: &str| Element::Power { battery: true, charging: false, percent, time: time.into(), ac_online: false };
    assert_eq!(describe_live(&power(90, "25h 0m"), None).unwrap().1, "90% battery");
    assert_eq!(describe_live(&power(40, "24h 0m"), None).unwrap().1, "40% battery");
    // Just under 24 h still shows the time.
    assert_eq!(describe_live(&power(40, "23h 59m"), None).unwrap().1, "40% battery, 23h 59m estimated");
}

/// BL3323: every battery element is a button a screen reader can reach.
#[test]
fn bl3323_battery_role_is_button() {
    let e = Element::Power { battery: true, charging: true, percent: 50, time: "1h 0m".into(), ac_online: false };
    assert_eq!(describe_live(&e, None).unwrap().0, Role::Button);
}
