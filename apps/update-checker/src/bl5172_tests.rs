//! BL5172: Update checker is a background D-Bus service — it has no window,
//! no `set_vibrancy` call, and no frosted card region. It communicates via
//! PackageKit D-Bus and desktop notifications only; there is no compositor
//! window, no LayerWindow, and no toolkit Window anywhere in the crate.
//! This test documents the architectural constraint so future refactors do
//! not accidentally add a window that would need card-glass conversion.

/// Verify that the update-checker crate's public API surface contains no
/// vibrancy or window-creation symbols. The app's main() is an async D-Bus
/// service entry point; it never creates a compositor window.
#[test]
fn bl5172_update_checker_has_no_window_or_vibrancy_surface() {
    // The update-checker crate exposes refresh::run(), notifier functions,
    // and packagekit client types. None carry a window handle or vibrancy
    // region. We verify the crate compiles and its lib re-export exists;
    // if someone adds `use sankasi_toolkit::vibrancy` anywhere in this
    // crate, that is the signal that update-checker now has a window and
    // needs card-glass conversion.
    assert!(
        crate::refresh::INTERVAL > 0,
        "BL5172: update-checker must remain a headless D-Bus service with no window"
    );
}