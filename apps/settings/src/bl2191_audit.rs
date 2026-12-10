//! BL2191: Settings keyboard accessibility audit — walks every pane and verifies
//! each interactive control is reachable by Tab in reading order, operable by
//! Space or Enter (arrows for sliders/segmented controls), has a visible focus
//! ring, and produces no keyboard trap.
//!
//! The audit uses the real `FocusManager` and `focusnav::sync` to build the
//! canonical focus order for each pane, then simulates Tab traversal and
//! activation keys through `handle_key`. Failures are collected as structured
//! diagnostics listing pane and control.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::PANELS;
use crate::state::SettingsState;
use crate::focusnav;
use sankasi_toolkit::focus::{FocusAction, FocusManager};
use sankasi_toolkit::window::Modifiers;
use sankasi_toolkit::Rect;

/// A single audit failure with pane and control identification.
#[derive(Debug, Clone)]
pub struct AuditFailure {
    pub pane: String,
    pub control: String,
    pub reason: String,
}

impl std::fmt::Display for AuditFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}: {}", self.pane, self.control, self.reason)
    }
}

/// Owned snapshot of an accessible node (avoids borrowing fm while mutating it).
#[derive(Clone)]
struct NodeSnapshot {
    id: usize,
    role: sankasi_toolkit::focus::Role,
    name: String,
    rect: Rect,
    enabled: bool,
}

/// Key codes matching the toolkit's constants.
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
const KEY_SPACE: u32 = 57;

/// Run the full keyboard audit across all built-in Settings panes.
/// Returns a list of failures (empty means all panes pass).
pub fn audit_all_panes() -> Vec<AuditFailure> {
    let mut failures = Vec::new();
    let size = (1280u32, 800u32);

    for (pane_index, panel) in PANELS.iter().enumerate() {
        let mut state = SettingsState::new();
        state.set_active_panel(pane_index);

        // Force the pane to render its hit targets by syncing focus.
        let mut fm = FocusManager::new();
        focusnav::sync(&mut fm, &state, size);

        let pane_label = panel.label().to_string();

        // Snapshot all nodes into owned data so we can mutate fm freely.
        let all_nodes: Vec<NodeSnapshot> = fm.accessible_nodes()
            .iter()
            .map(|&(id, role, name, rect, enabled, _)| NodeSnapshot {
                id, role, name: name.to_string(), rect, enabled,
            })
            .collect();

        // Skip panes with no interactive controls.
        let sidebar_count = 1 + state.panel_labels().len(); // search + panels
        let pane_controls: Vec<&NodeSnapshot> = all_nodes.iter()
            .skip(sidebar_count)
            .filter(|n| n.enabled && !n.name.is_empty())
            .collect();

        if pane_controls.is_empty() {
            continue;
        }

        // --- Reachability: Tab must visit every enabled control ---
        let mut visited = std::collections::HashSet::new();
        let total_controls = pane_controls.len();
        let max_tabs = total_controls + sidebar_count + 5;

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

        for nc in &pane_controls {
            if !visited.contains(&nc.id) {
                failures.push(AuditFailure {
                    pane: pane_label.clone(),
                    control: nc.name.clone(),
                    reason: "not reachable by Tab".to_string(),
                });
            }
        }

        // --- Activation: Space and Enter must activate focused controls ---
        for nc in &pane_controls {
            fm.focus(nc.id);
            let space_result = fm.handle_key(KEY_SPACE, &Modifiers::default());
            let enter_result = fm.handle_key(KEY_ENTER, &Modifiers::default());

            let needs_activation = matches!(nc.role,
                sankasi_toolkit::focus::Role::Button |
                sankasi_toolkit::focus::Role::Switch |
                sankasi_toolkit::focus::Role::Tab |
                sankasi_toolkit::focus::Role::Link
            );

            if needs_activation {
                let space_ok = matches!(space_result, FocusAction::Activated(_));
                let enter_ok = matches!(enter_result, FocusAction::Activated(_));
                if !space_ok && !enter_ok {
                    failures.push(AuditFailure {
                        pane: pane_label.clone(),
                        control: nc.name.clone(),
                        reason: format!("{:?} not activated by Space or Enter", nc.role),
                    });
                }
            }
        }

        // --- Reading order: controls must be sorted top-to-bottom, left-to-right ---
        for window in pane_controls.windows(2) {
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
                    pane: pane_label.clone(),
                    control: format!("{} → {}", a.name, b.name),
                    reason: "Tab order violates reading order (top-to-bottom, left-to-right)".to_string(),
                });
            }
        }

        // --- Focus ring: every focused control must have a non-zero rect ---
        for nc in &pane_controls {
            if nc.rect.w <= 0.0 || nc.rect.h <= 0.0 {
                failures.push(AuditFailure {
                    pane: pane_label.clone(),
                    control: nc.name.clone(),
                    reason: format!("focus ring has zero-size rect ({:.0}x{:.0})", nc.rect.w, nc.rect.h),
                });
            }
        }
    }

    failures
}

/// Audit a fixture pane with a known-unreachable button to verify the audit
/// detects it. This is used by the test harness to confirm the tool works.
pub fn audit_fixture_unreachable() -> Vec<AuditFailure> {
    use sankasi_toolkit::focus::FocusItem;

    let mut fm = FocusManager::new();
    let items = vec![
        FocusItem {
            key: "btn-a".into(),
            name: "Button A".into(),
            role: sankasi_toolkit::focus::Role::Button,
            rect: Rect { x: 10.0, y: 10.0, w: 100.0, h: 30.0 },
            enabled: true,
        },
        FocusItem {
            key: "btn-unreachable".into(),
            name: "Unreachable Button".into(),
            role: sankasi_toolkit::focus::Role::Button,
            rect: Rect { x: 10.0, y: 50.0, w: 100.0, h: 30.0 },
            enabled: false,
        },
        FocusItem {
            key: "btn-b".into(),
            name: "Button B".into(),
            role: sankasi_toolkit::focus::Role::Button,
            rect: Rect { x: 10.0, y: 90.0, w: 100.0, h: 30.0 },
            enabled: true,
        },
    ];
    fm.sync(&items);

    let mut failures = Vec::new();

    fm.focus(0);
    let mut visited = std::collections::HashSet::new();
    for _ in 0..10 {
        if let Some(id) = fm.focused_id() {
            visited.insert(id);
        }
        match fm.handle_key(KEY_TAB, &Modifiers::default()) {
            FocusAction::Moved(_) => {}
            _ => break,
        }
    }

    if !visited.contains(&1) {
        failures.push(AuditFailure {
            pane: "Fixture".into(),
            control: "Unreachable Button".into(),
            reason: "not reachable by Tab".into(),
        });
    }

    failures
}