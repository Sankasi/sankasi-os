//! BL2191: Settings keyboard accessibility audit tests.
//!
//! The audit tool lists pane and control for any failure; a fixture pane with
//! an unreachable button fails, and the real nine panes pass.

use crate::bl2191_audit;

/// BL2191: a fixture pane with an unreachable (disabled) button must produce
/// exactly one failure listing the pane and control.
#[test]
fn bl2191_fixture_unreachable_button_fails_audit() {
    let failures = bl2191_audit::audit_fixture_unreachable();
    assert_eq!(
        failures.len(),
        1,
        "BL2191: fixture must produce exactly one failure, got {}: {:?}",
        failures.len(),
        failures
    );
    assert_eq!(failures[0].pane, "Fixture");
    assert_eq!(failures[0].control, "Unreachable Button");
    assert!(
        failures[0].reason.contains("not reachable"),
        "BL2191: failure reason must mention reachability, got: {}",
        failures[0].reason
    );
    // Print the failure for audit log visibility.
    println!("BL2191 fixture failure: {}", failures[0]);
}

/// BL2191: the real Settings panes must all pass the keyboard audit — every
/// interactive control is reachable by Tab in reading order, operable by
/// Space/Enter, has a visible focus ring rect, and produces no keyboard trap.
#[test]
fn bl2191_real_settings_panes_pass_keyboard_audit() {
    let failures = bl2191_audit::audit_all_panes();
    if !failures.is_empty() {
        for f in &failures {
            println!("BL2191 AUDIT FAILURE: {}", f);
        }
    }
    assert!(
        failures.is_empty(),
        "BL2191: real Settings panes must pass keyboard audit ({} failure(s):\n{})",
        failures.len(),
        failures.iter().map(|f| format!("  - {}", f)).collect::<Vec<_>>().join("\n")
    );
}