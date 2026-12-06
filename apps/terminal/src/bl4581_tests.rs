//! BL4581: Keyboard-only accessibility audit for the Terminal app.
//!
//! Uses the reusable `sankasi_a11y::keyboard_audit::audit_focus_manager` to verify
//! every control registered by `TerminalFocus::sync` is reachable by Tab with no traps.

use crate::config::TermConfig;
use crate::focusnav::TerminalFocus;
use crate::rail;
use crate::tabs::TabManager;
use sankasi_a11y::keyboard_audit::audit_focus_manager;

/// BL4581: the Terminal with one tab and expanded rail passes the keyboard audit.
#[test]
fn bl4581_terminal_single_tab_expanded_rail_passes() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let rail_state = rail::Rail::new(rail::RailMode::Expanded);
    let mut focus = TerminalFocus::default();
    focus.sync(&tabs, &rail_state, &config, (1280, 800));

    let failures = audit_focus_manager(&mut focus.fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Terminal single-tab expanded-rail audit failed ({} failure(s):\n{})",
        critical.len(),
        critical.iter().map(|f| format!(" - {}", f)).collect::<Vec<_>>().join("\n"),
    );
}

/// BL4581: the Terminal with multiple tabs passes the keyboard audit.
#[test]
fn bl4581_terminal_multi_tab_passes() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    tabs.new_tab(&config);
    tabs.new_tab(&config);
    let rail_state = rail::Rail::new(rail::RailMode::Hidden);
    let mut focus = TerminalFocus::default();
    focus.sync(&tabs, &rail_state, &config, (1280, 800));

    let failures = audit_focus_manager(&mut focus.fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Terminal multi-tab audit failed ({} failure(s):\n{})",
        critical.len(),
        critical.iter().map(|f| format!(" - {}", f)).collect::<Vec<_>>().join("\n"),
    );
}

/// BL4581: the Terminal at narrow width still passes reachability checks.
#[test]
fn bl4581_terminal_narrow_width_passes() {
    let config = TermConfig::default();
    let mut tabs = TabManager::new(&config);
    tabs.new_tab(&config);
    let rail_state = rail::Rail::new(rail::RailMode::Hidden);
    let mut focus = TerminalFocus::default();
    focus.sync(&tabs, &rail_state, &config, (400, 600));

    let failures = audit_focus_manager(&mut focus.fm, 0);
    let critical: Vec<_> = failures
        .iter()
        .filter(|f| !f.reason.contains("reading order"))
        .collect();
    assert!(
        critical.is_empty(),
        "BL4581: Terminal narrow-width audit failed ({} failure(s):\n{})",
        critical.len(),
        critical.iter().map(|f| format!(" - {}", f)).collect::<Vec<_>>().join("\n"),
    );
}