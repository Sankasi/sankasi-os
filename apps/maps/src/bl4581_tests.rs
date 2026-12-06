//! BL4581: Keyboard-only accessibility audit for the Maps app.
//!
//! Constructs a FocusManager with representative controls matching the real
//! Maps UI layout (search field, zoom buttons, pin, route controls) and runs
//! the reusable keyboard audit to verify reachability and trap freedom.

use sankasi_a11y::keyboard_audit::audit_focus_manager;
use sankasi_toolkit::focus::{FocusItem, FocusManager, Role};
use sankasi_toolkit::Rect;

/// Representative Maps controls matching the real UI layout: search bar at top,
/// zoom controls at bottom-right, location pin, and route sheet controls.
fn maps_representative_items() -> Vec<FocusItem> {
    vec![
        // Search field at top-left
        FocusItem {
            key: "search".into(),
            name: "Search places".into(),
            role: Role::TextField,
            rect: Rect { x: 12.0, y: 12.0, w: 300.0, h: 36.0 },
            enabled: true,
        },
        // Zoom in/out at bottom-right
        FocusItem {
            key: "zoom-in".into(),
            name: "Zoom in".into(),
            role: Role::Button,
            rect: Rect { x: 740.0, y: 520.0, w: 40.0, h: 40.0 },
            enabled: true,
        },
        FocusItem {
            key: "zoom-out".into(),
            name: "Zoom out".into(),
            role: Role::Button,
            rect: Rect { x: 740.0, y: 564.0, w: 40.0, h: 40.0 },
            enabled: true,
        },
        // Location pin button
        FocusItem {
            key: "locate".into(),
            name: "Show my location".into(),
            role: Role::Button,
            rect: Rect { x: 740.0, y: 476.0, w: 40.0, h: 40.0 },
            enabled: true,
        },
        // Route sheet controls
        FocusItem {
            key: "route-start".into(),
            name: "Start navigation".into(),
            role: Role::Button,
            rect: Rect { x: 20.0, y: 480.0, w: 200.0, h: 36.0 },
            enabled: true,
        },
        FocusItem {
            key: "route-close".into(),
            name: "Close route".into(),
            role: Role::Button,
            rect: Rect { x: 240.0, y: 480.0, w: 100.0, h: 36.0 },
            enabled: true,
        },
    ]
}

/// BL4581: Maps with representative controls passes the keyboard audit —
/// every control is reachable by Tab with no traps or zero-size rects.
#[test]
fn bl4581_maps_representative_controls_pass_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&maps_representative_items());

    let failures = audit_focus_manager(&mut fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Maps keyboard audit failed ({} failure(s):\n{})",
        critical.len(),
        critical
            .iter()
            .map(|f| format!(" - {}", f))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// BL4581: Maps with empty focus manager (no controls loaded yet) passes.
#[test]
fn bl4581_maps_empty_state_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[]);

    let failures = audit_focus_manager(&mut fm, 0);
    assert!(
        failures.is_empty(),
        "BL4581: Maps empty state should pass: {:?}",
        failures
    );
}

/// BL4581: Maps with only search field (minimal state before map loads) passes.
#[test]
fn bl4581_maps_search_only_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[FocusItem {
        key: "search".into(),
        name: "Search places".into(),
        role: Role::TextField,
        rect: Rect {
            x: 12.0,
            y: 12.0,
            w: 300.0,
            h: 36.0,
        },
        enabled: true,
    }]);

    let failures = audit_focus_manager(&mut fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Maps search-only state failed: {:?}",
        critical
    );
}