//! BL3282: every top bar element a person can press has a spoken name, and for the icon-only ones it is the tooltip's own words (without the shortcut
//! hint). Every element variant is built with every state that changes its words.

use crate::a11y::{describe, describe_live};
use crate::bar::{ConnectivityState, Element};
use crate::privacy::Kind;
use sankasi_toolkit::focus::Role;

fn all_elements() -> Vec<Element> {
    let mut v = vec![
        Element::AppGrid,
        Element::MenuBarTitles { titles: vec![] },
        Element::AppIcon { app_id: "a".into(), label: "Files".into(), icon: "files".into(), running: true, active: false, pinned: true, workspace_count: 0, demands_attention: false, notification_count: 0 },
        // an app icon with no label still has a name
        Element::AppIcon { app_id: "b".into(), label: String::new(), icon: "x".into(), running: false, active: false, pinned: false, workspace_count: 0, demands_attention: false, notification_count: 0 },
        Element::Notifications { unread: 0 },
        Element::Notifications { unread: 3 },
        Element::Capture { active: false },
        Element::Capture { active: true },
        Element::Volume { level: 40, muted: false },
        Element::Volume { level: 0, muted: true },
        Element::Power { battery: false, charging: false, percent: 0, time: String::new(), ac_online: false },
        Element::Power { battery: true, charging: true, percent: 55, time: "1h".into(), ac_online: false },
        Element::Power { battery: true, charging: false, percent: 12, time: String::new(), ac_online: false },
        Element::User,
        Element::ControlCenter,
        Element::DateTime("Thu 18:04".into()),
        Element::KeyboardLayout("US".into()),
        Element::InputMethod("EN".into()),
        Element::ShowDesktop,
        Element::TrayIcon { bus_name: "org.x".into(), icon_name: "nm-applet".into(), title: String::new() },
        Element::TrayIcon { bus_name: "org.y".into(), icon_name: "net".into(), title: "Network".into() },
        Element::OverflowChevron,
        Element::AppOverflow { count: 3 },
    ];
    for c in [ConnectivityState::Connected, ConnectivityState::Limited, ConnectivityState::Offline] {
        for connected in [true, false] {
            v.push(Element::Wifi { connected, ssid: "Home".into(), connectivity: c, tooltip: String::new(), signal_level: 0 });
            v.push(Element::Wifi { connected, ssid: String::new(), connectivity: c, tooltip: "Wi-Fi: Home, strong".into(), signal_level: 0 });
        }
    }
    for k in Kind::ALL {
        v.push(Element::Privacy { kind: k, label: "Microphone in use by Notes".into() });
    }
    v
}

#[test]
fn every_pressable_element_has_a_non_empty_spoken_name_equal_to_its_tooltip_without_the_shortcut() {
    for e in all_elements() {
        let (role, name) = describe_live(&e, Some(80)).unwrap_or_else(|| panic!("{e:?} has no accessible name"));
        assert!(!name.trim().is_empty(), "{e:?}");
        assert_eq!(role, Role::Button, "{e:?} is pressable");
        // the tooltip's first words (before the shortcut) are what the screen reader says, for elements whose name is not a live status line
        let tip = e.tooltip_label();
        let base = tip.split(" \u{2014} ").next().unwrap().trim().to_string();
        assert!(!base.is_empty(), "{e:?}: an empty tooltip");
        if matches!(e, Element::AppGrid | Element::Notifications { .. } | Element::Capture { .. } | Element::User | Element::ControlCenter | Element::ShowDesktop | Element::OverflowChevron | Element::AppOverflow { .. } | Element::AppIcon { .. } | Element::TrayIcon { .. } | Element::Privacy { .. }) {
            assert_eq!(name, base, "{e:?}: the accessible name matches the tooltip");
        }
    }
    // the decoration is silent, on purpose
    assert!(describe(&Element::CentreTitle { app_name: String::new(), window_title: String::new() }).is_none());
}
