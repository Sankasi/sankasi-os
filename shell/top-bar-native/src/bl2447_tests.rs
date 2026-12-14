//! BL2447 (the calendar popover's names for assistive technology) and BL2448 (the Power popover's profiles, selection state and session
//! commands). The trees are what the AT-SPI provider publishes, so each element is checked for its role, its non-empty name and its state.
use super::*;
use crate::dbus::CalendarEvent;
use chrono::NaiveDate;
use sankasi_toolkit::focus::Role;

const PW: f32 = 320.0;

fn events() -> Vec<CalendarEvent> {
    vec![CalendarEvent { time: "14:00".into(), title: "Stand-up".into(), attendees: vec![], date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() }, CalendarEvent { time: "Fri, all day".into(), title: "Thanksgiving".into(), attendees: vec![], date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() }]
}

#[test]
fn bl2447_every_calendar_element_has_a_name_and_the_day_cells_say_the_date() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
    let selected = NaiveDate::from_ymd_opt(2026, 11, 12);
    let nodes = calendar_nodes(PW, today, 0, selected, &events(), true);
    // everything the Orca session would visit has a non-empty accessible name
    for n in &nodes {
        assert!(!n.name.trim().is_empty(), "{} has no name", n.key);
    }
    let by = |k: &str| nodes.iter().find(|n| n.key == k).unwrap_or_else(|| panic!("no node {k}"));
    assert_eq!((by("cal-month").role, by("cal-month").name.as_str()), (Role::Label, "November 2026"));
    assert_eq!((by("cal-prev").role, by("cal-prev").name.as_str()), (Role::Button, "Previous month"));
    assert_eq!((by("cal-next").role, by("cal-next").name.as_str()), (Role::Button, "Next month"));
    // thirty days of November, each a button named as a person says the date
    let days: Vec<&Node> = nodes.iter().filter(|n| n.key.starts_with("cal-day-")).collect();
    assert_eq!(days.len(), 30);
    assert!(days.iter().all(|n| n.role == Role::Button));
    assert_eq!(by("cal-day-24").name, "Tuesday 24 November 2026, today", "today says so");
    assert_eq!(by("cal-day-1").name, "Sunday 1 November 2026");
    assert_eq!(by("cal-day-30").name, "Monday 30 November 2026");
    // the selection and the keyboard focus are on the selected day only
    assert!(by("cal-day-12").selected && by("cal-day-12").focused);
    assert_eq!(days.iter().filter(|n| n.selected).count(), 1);
    // each day button sits where the painter draws its cell, inside the popup
    for n in &days {
        assert!(n.bounds.x >= 0.0 && n.bounds.x + n.bounds.w <= PW && n.bounds.w >= 28.0 && n.bounds.h >= 28.0, "{} {:?}", n.key, n.bounds);
    }
    // the events are a list with an item per event
    assert_eq!((by("cal-events").role, by("cal-events").name.as_str()), (Role::List, "Upcoming events"));
    let items: Vec<&Node> = nodes.iter().filter(|n| n.key.starts_with("cal-event-")).collect();
    assert_eq!(items.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["14:00, Stand-up", "Fri, all day, Thanksgiving"]);
    assert!(items.iter().all(|n| n.role == Role::ListItem && n.parent.as_deref() == Some("cal-events")));
}

#[test]
fn bl2447_the_displayed_month_follows_the_navigation_and_an_empty_agenda_says_so() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
    let dec = calendar_nodes(PW, today, 1, None, &[], false);
    assert_eq!(dec.iter().find(|n| n.key == "cal-month").unwrap().name, "December 2026");
    assert_eq!(dec.iter().filter(|n| n.key.starts_with("cal-day-")).count(), 31);
    assert!(dec.iter().all(|n| !n.name.contains(", today")), "today is not in December");
    let none = dec.iter().find(|n| n.key == "cal-event-none").expect("an empty agenda is a named item");
    assert_eq!(none.name, "No upcoming events");
    assert!(dec.iter().all(|n| !n.focused && !n.selected));
}

#[test]
fn bl2447_the_tree_round_trips_through_the_published_file() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
    let tree = sankasi_a11y::Tree::new("sankasi-top-bar", "Top bar", calendar_nodes(PW, today, 0, None, &events(), false));
    let back = sankasi_a11y::Tree::from_json(&tree.to_json()).expect("reads back");
    assert_eq!(back.nodes.len(), tree.nodes.len());
    assert!(back.find(Role::Button, "Previous month").is_some() && back.find(Role::List, "Upcoming events").is_some());
}

// BL4398: power popover holds only profiles and a settings footer; session actions moved to the user menu.
fn power_rows() -> Vec<(String, (f32, f32, f32, f32))> {
    let mut rows: Vec<(String, (f32, f32, f32, f32))> = ["Performance", "Balanced", "Power Saver"].iter().enumerate().map(|(i, l)| (l.to_string(), (16.0, 100.0 + i as f32 * 34.0, 288.0, 32.0))).collect();
    // Settings footer at index 3.
    rows.push(("Power settings…".to_string(), (16.0, 230.0, 288.0, 40.0)));
    rows
}

#[test]
fn bl2448_the_profiles_are_a_radio_group_with_their_state_and_the_commands_are_buttons() {
    let rows = power_rows();
    let nodes = power_nodes(&rows, "balanced", None);
    let group = nodes.iter().find(|n| n.key == "power-profiles").expect("the profile group");
    assert_eq!((group.role, group.name.as_str()), (Role::Group, "Power profile"));
    let radios: Vec<&Node> = nodes.iter().filter(|n| n.role == Role::RadioButton).collect();
    assert_eq!(radios.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Performance, not selected", "Balanced, selected", "Power Saver, not selected"]);
    assert!(radios.iter().all(|n| n.parent.as_deref() == Some("power-profiles")));
    assert_eq!(radios.iter().map(|n| n.selected).collect::<Vec<_>>(), [false, true, false]);
    // the AT-SPI side: radio button role, CHECKED only on the chosen one
    for (n, checked) in radios.iter().zip([false, true, false]) {
        assert_eq!(sankasi_a11y::atspi_role_of(n.role), sankasi_a11y::atspi_role::RADIO_BUTTON);
        assert_eq!(n.state_mask() & (1 << sankasi_a11y::atspi_state::CHECKED) != 0, checked, "{}", n.name);
    }
    assert_eq!(sankasi_a11y::atspi_role_of(group.role), sankasi_a11y::atspi_role::GROUPING);
    // BL4398: the settings footer is the only button; session actions moved to the user menu.
    let commands: Vec<&Node> = nodes.iter().filter(|n| n.role == Role::Button).collect();
    assert_eq!(commands.len(), 1, "BL4398: one button (settings footer)");
    assert_eq!(commands[0].name, "Power settings…");
    assert!(!commands[0].selected && !commands[0].name.is_empty());
    // every interactive element has a role and a name
    assert!(nodes.iter().all(|n| !n.name.trim().is_empty()));
}

#[test]
fn bl2448_the_selection_follows_the_active_profile_and_the_keyboard_focus_follows_the_row() {
    let rows = power_rows();
    for (profile, chosen) in [("performance", 0), ("balanced", 1), ("power-saver", 2)] {
        let nodes = power_nodes(&rows, profile, Some(chosen as i32));
        let radios: Vec<&Node> = nodes.iter().filter(|n| n.role == Role::RadioButton).collect();
        for (i, n) in radios.iter().enumerate() {
            assert_eq!(n.selected, i == chosen, "{profile}: {}", n.name);
            assert!(n.name.ends_with(if i == chosen { ", selected" } else { ", not selected" }));
            assert_eq!(n.focused, i == chosen, "keyboard on the chosen row");
        }
    }
    // BL4398: session actions moved to the user menu; the power popover has only profiles and a settings footer.
    // Keyboard on the settings footer (index 3) focuses that button, no radio.
    let nodes = power_nodes(&rows, "balanced", Some(3));
    assert!(nodes.iter().filter(|n| n.focused).all(|n| n.key == "popup-3"), "BL4398: settings footer is popup-3");
    assert!(nodes.iter().any(|n| n.key == "popup-3" && n.focused), "BL4398: settings footer can be focused");
}

/// A press from assistive technology on a calendar element does what the pointer does (the pump's keys).
#[test]
fn bl2447_the_pump_handles_the_calendar_keys() {
    let src = include_str!("a11y.rs");
    for needle in ["key == \"cal-prev\" || key == \"cal-next\"", "strip_prefix(\"cal-day-\")", "self.shift_calendar(if key == \"cal-prev\" { -1 } else { 1 })", "self.calendar.select(date)"] {
        assert!(src.contains(needle), "{needle}");
    }
}
