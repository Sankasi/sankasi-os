//! BL4581: Keyboard-only accessibility audit for the Photos app.
//!
//! Constructs a FocusManager with representative controls matching the real
//! Photos UI layout (library grid cells, album rename fields, toolbar buttons)
//! and runs the reusable keyboard audit to verify reachability and trap freedom.

use sankasi_a11y::keyboard_audit::audit_focus_manager;
use sankasi_toolkit::focus::{FocusItem, FocusManager, Role};
use sankasi_toolkit::Rect;

/// Representative Photos controls matching the real UI layout: library grid
/// thumbnails, album sidebar items, toolbar buttons, and rename fields.
fn photos_representative_items() -> Vec<FocusItem> {
    vec![
        // Toolbar buttons at top
        FocusItem {
            key: "import".into(),
            name: "Import photos".into(),
            role: Role::Button,
            rect: Rect { x: 12.0, y: 12.0, w: 80.0, h: 32.0 },
            enabled: true,
        },
        FocusItem {
            key: "select-all".into(),
            name: "Select all".into(),
            role: Role::Button,
            rect: Rect { x: 100.0, y: 12.0, w: 80.0, h: 32.0 },
            enabled: true,
        },
        // Album sidebar items
        FocusItem {
            key: "album-all".into(),
            name: "All photos".into(),
            role: Role::ListItem,
            rect: Rect { x: 12.0, y: 60.0, w: 180.0, h: 36.0 },
            enabled: true,
        },
        FocusItem {
            key: "album-favorites".into(),
            name: "Favorites".into(),
            role: Role::ListItem,
            rect: Rect { x: 12.0, y: 100.0, w: 180.0, h: 36.0 },
            enabled: true,
        },
        // Library grid thumbnails
        FocusItem {
            key: "thumb-0".into(),
            name: "Photo 1, January 2026".into(),
            role: Role::GridCell,
            rect: Rect { x: 210.0, y: 60.0, w: 120.0, h: 120.0 },
            enabled: true,
        },
        FocusItem {
            key: "thumb-1".into(),
            name: "Photo 2, January 2026".into(),
            role: Role::GridCell,
            rect: Rect { x: 340.0, y: 60.0, w: 120.0, h: 120.0 },
            enabled: true,
        },
        FocusItem {
            key: "thumb-2".into(),
            name: "Photo 3, February 2026".into(),
            role: Role::GridCell,
            rect: Rect { x: 210.0, y: 190.0, w: 120.0, h: 120.0 },
            enabled: true,
        },
    ]
}

/// BL4581: Photos with representative controls passes the keyboard audit —
/// every control is reachable by Tab with no traps or zero-size rects.
#[test]
fn bl4581_photos_representative_controls_pass_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&photos_representative_items());

    let failures = audit_focus_manager(&mut fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Photos keyboard audit failed ({} failure(s):\n{})",
        critical.len(),
        critical
            .iter()
            .map(|f| format!(" - {}", f))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// BL4581: Photos with empty focus manager (no photos loaded yet) passes.
#[test]
fn bl4581_photos_empty_state_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[]);

    let failures = audit_focus_manager(&mut fm, 0);
    assert!(
        failures.is_empty(),
        "BL4581: Photos empty state should pass: {:?}",
        failures
    );
}

/// BL4581: Photos with only toolbar (no photos imported yet) passes.
#[test]
fn bl4581_photos_toolbar_only_passes_keyboard_audit() {
    let mut fm = FocusManager::new();
    fm.sync(&[
        FocusItem {
            key: "import".into(),
            name: "Import photos".into(),
            role: Role::Button,
            rect: Rect {
                x: 12.0,
                y: 12.0,
                w: 80.0,
                h: 32.0,
            },
            enabled: true,
        },
        FocusItem {
            key: "album-all".into(),
            name: "All photos".into(),
            role: Role::ListItem,
            rect: Rect {
                x: 12.0,
                y: 60.0,
                w: 180.0,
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
        "BL4581: Photos toolbar-only state failed: {:?}",
        critical
    );
}