//! BL4581: Keyboard-only accessibility audit for the Settings app.
//!
//! Wires the existing BL2191 audit infrastructure to the reusable
//! `sankasi_a11y::keyboard_audit::audit_focus_manager` framework, verifying
//! every Settings pane's controls are reachable by Tab with no traps.


use crate::focusnav;
use crate::state::{SettingsState, PANELS};
use sankasi_a11y::keyboard_audit::audit_focus_manager;
use sankasi_toolkit::focus::FocusManager;

/// BL4581: every Settings pane passes the keyboard audit — all controls are
/// reachable by Tab with no traps or zero-size focus rings.
#[test]
fn bl4581_all_settings_panes_pass_keyboard_audit() {
    let size = (1280u32, 800u32);
    let mut all_failures = Vec::new();

    for (pane_index, panel) in PANELS.iter().enumerate() {
        let mut state = SettingsState::new();
        state.set_active_panel(pane_index);

        let mut fm = FocusManager::new();
        focusnav::sync(&mut fm, &state, size);

        // Skip sidebar controls (search + panel labels) to audit only pane content.
        let skip = 1 + state.panel_labels().len();
        let failures = audit_focus_manager(&mut fm, skip);

        let critical: Vec<_> = failures
            .iter()
            .filter(|f| !f.reason.contains("reading order"))
            .collect();

        if !critical.is_empty() {
            for f in &critical {
                all_failures.push(format!("[{}] {}", panel.label(), f));
            }
        }
    }

    assert!(
        all_failures.is_empty(),
        "BL4581: Settings keyboard audit failed ({} failure(s):\n{})",
        all_failures.len(),
        all_failures.join("\n"),
    );
}

/// BL4581: the General pane specifically passes the keyboard audit.
#[test]
fn bl4581_settings_general_pane_passes() {
    let size = (1280u32, 800u32);
    let mut state = SettingsState::new();
    state.set_active_panel(0);

    let mut fm = FocusManager::new();
    focusnav::sync(&mut fm, &state, size);

    let skip = 1 + state.panel_labels().len();
    let failures = audit_focus_manager(&mut fm, skip);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();

    assert!(
        critical.is_empty(),
        "BL4581: Settings General pane failed ({} failure(s):\n{})",
        critical.len(),
        critical.iter().map(|f| format!(" - {}", f)).collect::<Vec<_>>().join("\n"),
    );
}

/// BL4581: Settings at narrow width still passes reachability checks.
#[test]
fn bl4581_settings_narrow_width_passes() {
    let size = (400u32, 800u32);
    let mut state = SettingsState::new();
    state.set_active_panel(0);

    let mut fm = FocusManager::new();
    focusnav::sync(&mut fm, &state, size);

    let skip = 1 + state.panel_labels().len();
    let failures = audit_focus_manager(&mut fm, skip);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();

    assert!(
        critical.is_empty(),
        "BL4581: Settings narrow-width failed ({} failure(s):\n{})",
        critical.len(),
        critical.iter().map(|f| format!(" - {}", f)).collect::<Vec<_>>().join("\n"),
    );
}