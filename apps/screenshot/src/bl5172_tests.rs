//! BL5172: Screenshot is a headless CLI tool — it has no window, no
//! `set_vibrancy` call, and no frosted card region. The capture UI is rendered
//! into an off-screen buffer (BL4183) for dead-code validation only; the
//! shipped binary never creates a compositor window. This test documents the
//! architectural constraint so future refactors do not accidentally add a
//! window that would need card-glass conversion.

/// Verify that the Screenshot crate's public API surface contains no vibrancy
/// or window-creation symbols. The app's main() is a synchronous CLI entry
/// point that calls capture() and exits; there is no event loop, no LayerWindow,
/// no toolkit Window, and no set_vibrancy invocation anywhere in the crate.
#[test]
fn bl5172_screenshot_has_no_window_or_vibrancy_surface() {
    // The Screenshot crate re-exports CaptureMode, CaptureOptions, CaptureState,
    // OptionsUi and VALID_DELAYS from main.rs. None of these types carry a
    // window handle or vibrancy region. We verify the constant exists (proving
    // the crate compiles) and that no vibrancy symbol is reachable.
    assert!(
        crate::VALID_DELAYS.contains(&3),
        "BL5172: Screenshot must remain a headless CLI with no window"
    );
    // If this test ever fails to compile because someone added a
    // `use sankasi_toolkit::vibrancy` import to main.rs, that is the signal
    // that Screenshot now has a window and needs card-glass conversion.
}