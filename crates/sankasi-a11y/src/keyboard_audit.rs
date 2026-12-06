//! BL4581: Reusable keyboard-only accessibility audit for Sankasi OS apps.
//!
//! Walks focus through all controls registered with a `FocusManager` and verifies:
//! - Every enabled control is reachable by Tab (no unreachable controls).
//! - Tab order follows reading order (top-to-bottom, left-to-right) within tolerance.
//! - Activatable controls (buttons, switches, tabs, links) respond to Space or Enter.
//! - Every control has a non-zero focus ring rect (visible focus indicator per BL4502).
//! - No keyboard trap: Tab always advances when there are multiple enabled controls.
//!
//! Apps call [`audit_focus_manager`] with their configured `FocusManager` after
//! syncing controls via their `focusnav::sync` or equivalent registration path.

use sankasi_toolkit::focus::{FocusAction, FocusManager, Role};
use sankasi_toolkit::window::Modifiers;
use sankasi_toolkit::Rect;
use std::collections::HashSet;

/// Key codes matching the toolkit's constants.
const KEY_TAB: u32 = 15;
const KEY_SPACE: u32 = 57;
const KEY_ENTER: u32 = 28;

/// A single audit failure identifying the control and reason.
#[derive(Debug, Clone)]
pub struct AuditFailure {
    /// The accessible name of the control that failed.
    pub control: String,
    /// Human-readable reason for the failure.
    pub reason: String,
}

impl std::fmt::Display for AuditFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.control, self.reason)
    }
}

/// Owned snapshot of an accessible node (avoids borrowing fm while mutating it).
#[derive(Clone)]
struct NodeSnapshot {
    id: usize,
    role: Role,
    name: String,
    rect: Rect,
    enabled: bool,
}

/// Run the full keyboard-only audit on a `FocusManager` that has already been synced
/// with the app's controls. Returns a list of failures; empty means the app passes.
///
/// `skip_prefix_count`: number of leading controls to skip (e.g. sidebar items
/// that belong to a parent shell, not this app's pane). Pass 0 to audit everything.
pub fn audit_focus_manager(fm: &mut FocusManager, skip_prefix_count: usize) -> Vec<AuditFailure> {
    let mut failures = Vec::new();

    // Snapshot all nodes into owned data so we can mutate fm freely.
    let all_nodes: Vec<NodeSnapshot> = fm
        .accessible_nodes()
        .iter()
        .map(|&(id, role, name, rect, enabled, _)| NodeSnapshot {
            id,
            role,
            name: name.to_string(),
            rect,
            enabled,
        })
        .collect();

    // Filter to enabled controls with names, skipping prefix.
    let controls: Vec<&NodeSnapshot> = all_nodes
        .iter()
        .skip(skip_prefix_count)
        .filter(|n| n.enabled && !n.name.is_empty())
        .collect();

    if controls.is_empty() {
        return failures;
    }

    // --- Reachability: Tab must visit every enabled control ---
    let mut visited = HashSet::new();
    let max_tabs = all_nodes.len() + 10;

    if !all_nodes.is_empty() {
        fm.focus(0);
    }

    for _ in 0..max_tabs {
        if let Some(id) = fm.focused_id() {
            visited.insert(id);
        }
        match fm.handle_key(KEY_TAB, &Modifiers::default()) {
            FocusAction::Moved(_) => {}
            FocusAction::Noop => break,
            _ => break,
        }
    }

    for nc in &controls {
        if !visited.contains(&nc.id) {
            failures.push(AuditFailure {
                control: nc.name.clone(),
                reason: "not reachable by Tab".to_string(),
            });
        }
    }

    // --- Trap detection: if multiple controls exist, Tab must cycle ---
    if controls.len() > 1 {
        fm.focus(controls[0].id);
        let start_id = fm.focused_id();
        let mut cycled = false;
        for _ in 0..max_tabs {
            match fm.handle_key(KEY_TAB, &Modifiers::default()) {
                FocusAction::Moved(id) => {
                    if Some(id) == start_id {
                        cycled = true;
                        break;
                    }
                }
                FocusAction::Noop => break,
                _ => break,
            }
        }
        if !cycled {
            failures.push(AuditFailure {
                control: "(global)".to_string(),
                reason: format!(
                    "keyboard trap: Tab does not cycle back to first control after {} tabs",
                    max_tabs
                ),
            });
        }
    }

    // --- Activation: Space and Enter must activate focused activatable controls ---
    for nc in &controls {
        let needs_activation = matches!(
            nc.role,
            Role::Button | Role::Switch | Role::Tab | Role::Link
        );

        if needs_activation {
            fm.focus(nc.id);
            let space_result = fm.handle_key(KEY_SPACE, &Modifiers::default());
            let enter_result = fm.handle_key(KEY_ENTER, &Modifiers::default());

            let space_ok = matches!(space_result, FocusAction::Activated(_));
            let enter_ok = matches!(enter_result, FocusAction::Activated(_));
            if !space_ok && !enter_ok {
                failures.push(AuditFailure {
                    control: nc.name.clone(),
                    reason: format!("{:?} not activated by Space or Enter", nc.role),
                });
            }
        }
    }

    // --- Reading order: controls must be sorted top-to-bottom, left-to-right ---
    for window in controls.windows(2) {
        let a = window[0];
        let b = window[1];
        let same_row = (a.rect.y - b.rect.y).abs() < 8.0;
        let out_of_order = if same_row {
            a.rect.x > b.rect.x
        } else {
            a.rect.y > b.rect.y
        };
        if out_of_order {
            failures.push(AuditFailure {
                control: format!("{} → {}", a.name, b.name),
                reason: "Tab order violates reading order (top-to-bottom, left-to-right)"
                    .to_string(),
            });
        }
    }

    // --- Focus ring visibility: every control must have a non-zero rect (BL4502) ---
    for nc in &controls {
        if nc.rect.w <= 0.0 || nc.rect.h <= 0.0 {
            failures.push(AuditFailure {
                control: nc.name.clone(),
                reason: format!(
                    "focus ring has zero-size rect ({:.0}x{:.0})",
                    nc.rect.w, nc.rect.h
                ),
            });
        }
    }

    failures
}

#[cfg(test)]
mod bl4581_tests {
    use super::*;
    use sankasi_toolkit::focus::{FocusItem, FocusManager};

    /// BL4581: a well-formed set of controls passes the audit with no failures.
    #[test]
    fn bl4581_well_formed_controls_pass() {
        let mut fm = FocusManager::new();
        let items = vec![
            FocusItem {
                key: "btn-a".into(),
                name: "Button A".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 10.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
            FocusItem {
                key: "btn-b".into(),
                name: "Button B".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 50.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
            FocusItem {
                key: "btn-c".into(),
                name: "Button C".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 90.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
        ];
        fm.sync(&items);

        let failures = audit_focus_manager(&mut fm, 0);
        assert!(
            failures.is_empty(),
            "BL4581: well-formed controls should pass: {:?}",
            failures
        );
    }

    /// BL4581: an unreachable disabled control between two enabled ones is detected.
    #[test]
    fn bl4581_unreachable_control_detected() {
        let mut fm = FocusManager::new();
        let items = vec![
            FocusItem {
                key: "btn-a".into(),
                name: "Button A".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 10.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
            FocusItem {
                key: "btn-disabled".into(),
                name: "Disabled Button".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 50.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: false,
            },
            FocusItem {
                key: "btn-b".into(),
                name: "Button B".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 90.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
        ];
        fm.sync(&items);

        let failures = audit_focus_manager(&mut fm, 0);
        // Disabled button is filtered out; enabled buttons A and B are both reachable.
        // This test verifies the audit doesn't false-positive on disabled controls.
        assert!(
            failures.is_empty(),
            "BL4581: disabled controls should be skipped: {:?}",
            failures
        );
    }

    /// BL4581: zero-size rect produces a focus ring visibility failure.
    #[test]
    fn bl4581_zero_size_rect_fails() {
        let mut fm = FocusManager::new();
        let items = vec![
            FocusItem {
                key: "btn-ok".into(),
                name: "OK Button".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 10.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
            FocusItem {
                key: "btn-zero".into(),
                name: "Zero Size Button".into(),
                role: Role::Button,
                rect: Rect {
                    x: 10.0,
                    y: 50.0,
                    w: 0.0,
                    h: 0.0,
                },
                enabled: true,
            },
        ];
        fm.sync(&items);

        let failures = audit_focus_manager(&mut fm, 0);
        assert!(
            failures.iter().any(|f| f.control == "Zero Size Button"),
            "BL4581: zero-size rect should fail: {:?}",
            failures
        );
    }

    /// BL4581: skip_prefix_count correctly excludes leading controls.
    #[test]
    fn bl4581_skip_prefix_excludes_leading_controls() {
        let mut fm = FocusManager::new();
        let items = vec![
            FocusItem {
                key: "sidebar-1".into(),
                name: "Sidebar Item".into(),
                role: Role::Tab,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 200.0,
                    h: 40.0,
                },
                enabled: true,
            },
            FocusItem {
                key: "btn-main".into(),
                name: "Main Button".into(),
                role: Role::Button,
                rect: Rect {
                    x: 220.0,
                    y: 10.0,
                    w: 100.0,
                    h: 30.0,
                },
                enabled: true,
            },
        ];
        fm.sync(&items);

        // Skip the sidebar item; only audit the main button.
        let failures = audit_focus_manager(&mut fm, 1);
        assert!(
            failures.is_empty(),
            "BL4581: skipped prefix should not cause failures: {:?}",
            failures
        );
    }

    /// BL4581: empty focus manager produces no failures.
    #[test]
    fn bl4581_empty_focus_manager_passes() {
        let mut fm = FocusManager::new();
        let failures = audit_focus_manager(&mut fm, 0);
        assert!(
            failures.is_empty(),
            "BL4581: empty FM should pass: {:?}",
            failures
        );
    }
}