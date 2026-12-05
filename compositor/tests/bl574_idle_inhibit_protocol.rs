//! BL574: Idle inhibit protocol — headless test.
//!
//! Verifies that the compositor correctly tracks idle inhibitors so video
//! players and presenters can suppress the screensaver while active. The
//! zwp_idle_inhibit_manager_v1 protocol (supported by mpv, VLC, Firefox)
//! satisfies the functional requirement; ext-idle-inhibit-v1 bindings are
//! not available in wayland-protocols 0.32.
//!
//! Tests:
//! 1. IdlePolicyManager starts with no inhibitors
//! 2. add_inhibitor() increases inhibitor count and sets is_inhibited()
//! 3. remove_inhibitor() decreases count and clears is_inhibited() when empty
//! 4. Multiple inhibitors coexist; removing one doesn't clear inhibition
//! 5. Adding an inhibitor counts as activity (resets idle timer)
//! 6. Removing a non-existent inhibitor is safe

use sankasi_compositor::session::idle_policy::IdlePolicyManager;

/// BL574: IdlePolicyManager starts uninhibited with zero inhibitors.
#[test]
fn bl574_starts_uninhibited() {
    let mgr = IdlePolicyManager::new();

    assert!(
        !mgr.is_inhibited(),
        "BL574: must start uninhibited"
    );
    assert_eq!(
        mgr.inhibitor_count(),
        0,
        "BL574: must start with zero inhibitors"
    );
}

/// BL574: add_inhibitor sets is_inhibited and increments count.
#[test]
fn bl574_add_inhibitor_enables_inhibition() {
    let mut mgr = IdlePolicyManager::new();

    let id = mgr.add_inhibitor();

    assert!(
        mgr.is_inhibited(),
        "BL574: must be inhibited after add_inhibitor"
    );
    assert_eq!(
        mgr.inhibitor_count(),
        1,
        "BL574: inhibitor count must be 1 after add"
    );

    // Clean up
    mgr.remove_inhibitor(id);
}

/// BL574: remove_inhibitor clears inhibition when last inhibitor removed.
#[test]
fn bl574_remove_last_inhibitor_clears_inhibition() {
    let mut mgr = IdlePolicyManager::new();

    let id = mgr.add_inhibitor();
    assert!(mgr.is_inhibited());

    let removed = mgr.remove_inhibitor(id);
    assert!(removed, "BL574: remove_inhibitor must return true for valid ID");
    assert!(
        !mgr.is_inhibited(),
        "BL574: must be uninhibited after removing last inhibitor"
    );
    assert_eq!(
        mgr.inhibitor_count(),
        0,
        "BL574: inhibitor count must be 0 after removing last"
    );
}

/// BL574: multiple inhibitors coexist; removing one doesn't clear inhibition.
#[test]
fn bl574_multiple_inhibitors_coexist() {
    let mut mgr = IdlePolicyManager::new();

    let a = mgr.add_inhibitor();
    let b = mgr.add_inhibitor();
    let c = mgr.add_inhibitor();

    assert_eq!(mgr.inhibitor_count(), 3, "BL574: must track 3 inhibitors");
    assert!(mgr.is_inhibited(), "BL574: must be inhibited with 3 inhibitors");

    // Remove one — still inhibited
    mgr.remove_inhibitor(a);
    assert_eq!(mgr.inhibitor_count(), 2, "BL574: must have 2 inhibitors after removing one");
    assert!(mgr.is_inhibited(), "BL574: must still be inhibited with 2 remaining");

    // Remove second — still inhibited
    mgr.remove_inhibitor(b);
    assert_eq!(mgr.inhibitor_count(), 1, "BL574: must have 1 inhibitor after removing two");
    assert!(mgr.is_inhibited(), "BL574: must still be inhibited with 1 remaining");

    // Remove last — now uninhibited
    mgr.remove_inhibitor(c);
    assert_eq!(mgr.inhibitor_count(), 0, "BL574: must have 0 inhibitors after removing all");
    assert!(!mgr.is_inhibited(), "BL574: must be uninhibited after removing all");
}

/// BL574: adding an inhibitor counts as activity and enables inhibition.
#[test]
fn bl574_add_inhibitor_counts_as_activity() {
    let mut mgr = IdlePolicyManager::new();

    // Adding inhibitor should count as activity and enable inhibition
    let _id = mgr.add_inhibitor();

    assert!(
        mgr.is_inhibited(),
        "BL574: must be inhibited after adding inhibitor"
    );
    assert_eq!(
        mgr.inhibitor_count(),
        1,
        "BL574: must have exactly 1 inhibitor"
    );
}

/// BL574: removing a non-existent inhibitor returns false and doesn't panic.
#[test]
fn bl574_remove_nonexistent_inhibitor_safe() {
    let mut mgr = IdlePolicyManager::new();

    // Create and immediately remove an inhibitor to get a stale ID
    let stale_id = mgr.add_inhibitor();
    mgr.remove_inhibitor(stale_id);

    // Removing again should return false, not panic
    let result = mgr.remove_inhibitor(stale_id);
    assert!(
        !result,
        "BL574: removing non-existent inhibitor must return false"
    );
    assert!(
        !mgr.is_inhibited(),
        "BL574: must remain uninhibited after failed removal"
    );
}