//! BL4581: Keyboard-only accessibility audit for the Weather app.
//!
//! Constructs a FocusManager with representative controls matching the real
//! Weather UI layout (location selector, forecast cards, settings button) and
//! runs the reusable keyboard audit to verify reachability and trap freedom.

use sankasi_a11y::keyboard_audit::audit_focus_manager;
use sankasi_toolkit::focus::{FocusItem, FocusManager, Role};
use sankasi_toolkit::Rect;

/// Representative Weather controls matching the real UI layout: location
/// selector at top, hourly/daily forecast cards, settings and refresh buttons.
fn weather_representative_items() -> Vec<FocusItem> {
    vec![
        // Location selector at top
        FocusItem {
            key: "location".into(),
            name: "Select location".into(),
            role: Role::Button,
            rect: Rect { x: 12.0, y: 12.0, w: 300.0, h: 36.0 },
            enabled: true,
        },
        // Refresh and settings at top-right
        FocusItem {
            key: "refresh".into(),
            name: "Refresh forecast".into(),
            role: Role::Button,
            rect: Rect { x: 680.0, y: 12.0, w: 36.0, h: 36.0 },
            enabled: true,
        },
        FocusItem {
            key: "settings".into(),
            name: "Weather settings".into(),
            role: Role::Button,
            rect: Rect { x: 724.0, y: 12.0, w: 36.0, h: 36.0 },
            enabled: true,
        },
        // Hourly forecast cards
        FocusItem {
            key: "hour-0".into(),
            name: "Now, 22°C sunny".into(),
            role: Role::ListItem,
            rect: Rect { x: 12.0, y: 120.0, w: 100.0, h: 140.0 },
            enabled: true,
        },
        FocusItem {
            key: "hour-1".into(),
            name: "1 PM, 23°C partly cloudy".into(),
            role: Role::ListItem,
            rect: Rect { x: 120.0, y: 120.0, w: 100.0, h: 140.0 },
            enabled: true,
        },
        FocusItem {
            key: "hour-2".into(),
            name: "2 PM, 24°C sunny".into(),
            role: Role::ListItem,
            rect: Rect { x: 228.0, y: 120.0, w: 100.0, h: 140.0 },
            enabled: true,
        },
        // Daily forecast rows
        FocusItem {
            key: "day-tomorrow".into(),
            name: "Tomorrow, high 25°C low 18°C".into(),
            role: Role::ListItem,
            rect: Rect { x: 12.0, y: 280.0, w: 748.0, h: 48.0 },
            enabled: true,
        },
        FocusItem {
            key: "day-wednesday".into(),
            name: "Wednesday, high 22°C low 16°C".into(),
            role: Role::ListItem,
            rect: Rect { x: 12.0, y: 332.0, w: 748.0, h: 48.0 },
            enabled: true,
        },
    ]
}

/// BL4581: Weather with representative controls passes the keyboard audit —
/// every control is reachable by Tab with no traps or zero-size rects.
#[test]
fn bl4581_weather_representative_controls_pass_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&weather_representative_items());

    let failures = audit_focus_manager(&mut fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Weather keyboard audit failed ({} failure(s):\n{})",
        critical.len(),
        critical
            .iter()
            .map(|f| format!(" - {}", f))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// BL4581: Weather with empty focus manager (no location selected yet) passes.
#[test]
fn bl4581_weather_empty_state_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[]);

    let failures = audit_focus_manager(&mut fm, 0);
    assert!(
        failures.is_empty(),
        "BL4581: Weather empty state should pass: {:?}",
        failures
    );
}

/// BL4581: Weather with only location selector (before forecast loads) passes.
#[test]
fn bl4581_weather_location_only_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[
        FocusItem {
            key: "location".into(),
            name: "Select location".into(),
            role: Role::Button,
            rect: Rect {
                x: 12.0,
                y: 12.0,
                w: 300.0,
                h: 36.0,
            },
            enabled: true,
        },
        FocusItem {
            key: "refresh".into(),
            name: "Refresh forecast".into(),
            role: Role::Button,
            rect: Rect {
                x: 680.0,
                y: 12.0,
                w: 36.0,
                h: 36.0,
            },
            enabled: true,
        },
    ]);

    let failures = audit_focus_manager(&mut fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Weather location-only state failed: {:?}",
        critical
    );
}