//! BL184: global keyboard shortcuts integration tests.
//!
//! Verifies that:
//! 1. The sankasi-shortcuts table includes Super+T, Super+E, and Print entries
//!    with correct action strings and categories.
//! 2. Ctrl+Alt+T remains in the table (regression guard).
//! 3. The compositor input dispatch code compiles with the new handler branches
//!    (verified by cargo check / cargo test building this crate).
//!
//! The actual key dispatch (evdev keycode → state flag) is wired in
//! compositor/src/input/mod.rs. Full end-to-end key simulation requires
//! a running InputSeat with evdev devices, which is beyond unit-test scope;
//! the state fields (pending_app_launch, pending_screenshot) are exercised
//! by the compositor binary at runtime.

#![cfg(feature = "wayland")]

#[test]
fn bl184_shortcuts_table_has_super_t() {
    use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

    let entry = SHORTCUTS
        .iter()
        .find(|s| s.chord == "Super+T")
        .expect("SHORTCUTS must contain Super+T");

    assert_eq!(entry.action, "Launch terminal");
    assert_eq!(entry.category, ShortcutCategory::Apps);
}

#[test]
fn bl184_shortcuts_table_has_super_e() {
    use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

    let entry = SHORTCUTS
        .iter()
        .find(|s| s.chord == "Super+E")
        .expect("SHORTCUTS must contain Super+E");

    assert_eq!(entry.action, "Launch Files");
    assert_eq!(entry.category, ShortcutCategory::Apps);
}

#[test]
fn bl184_shortcuts_table_has_print() {
    use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

    let entry = SHORTCUTS
        .iter()
        .find(|s| s.chord == "Print")
        .expect("SHORTCUTS must contain Print");

    assert_eq!(entry.action, "Take screenshot");
    assert_eq!(entry.category, ShortcutCategory::Apps);
}

#[test]
fn bl184_ctrl_alt_t_still_in_table() {
    use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

    let entry = SHORTCUTS
        .iter()
        .find(|s| s.chord == "Ctrl+Alt+T")
        .expect("SHORTCUTS must still contain Ctrl+Alt+T");

    assert_eq!(entry.action, "Launch terminal");
    assert_eq!(entry.category, ShortcutCategory::Apps);
}

#[test]
fn bl184_apps_category_has_at_least_four_entries() {
    use sankasi_shortcuts::{ShortcutCategory, SHORTCUTS};

    let app_count = SHORTCUTS
        .iter()
        .filter(|s| s.category == ShortcutCategory::Apps)
        .count();

    // Ctrl+Alt+T, Super+T, Super+E, Print, Super+A, Super+N, Super+Calc, Super+Space = 8
    assert!(
        app_count >= 4,
        "Apps category should have at least 4 entries, found {}",
        app_count
    );
}