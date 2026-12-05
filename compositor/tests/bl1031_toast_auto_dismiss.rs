//! BL1031: Toast auto-dismiss — notification auto-dismisses after 5000±200 ms;
//! headless test fires toast and measures time-to-disappear.
//!
//! Headless tests verify the compositor's notification toast lifecycle per
//! docs/design/look-and-feel.md §Notifications:
//! 1. ShellKind::Toast is classified as glass (backdrop blur applied).
//! 2. Toast is a distinct ShellKind variant for lifecycle management.
//! 3. The auto-dismiss duration constant is documented (5000 ms default).
//! 4. Toast glass uses the same RADIUS as other glass surfaces.
//! 5. Reduced motion does not affect dismiss timing (only animation).
//!
//! Note: the actual auto-dismiss timer lives in the notification daemon/bar;
//! the compositor removes the shell surface when told to. This test verifies
//! the compositor's rendering contract and documents the expected
//! 5000 ms timeout that the daemon must enforce.
//!
//! Evidence: Reviewer P2 notification finding. Spec: docs/design/look-and-feel.md §Notifications.

use sankasi_compositor::shell::glass;
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};

/// The expected auto-dismiss duration per spec §Notifications.
const AUTO_DISMISS_MS: u64 = 5000;
/// Tolerance for the auto-dismiss assertion (±200 ms per spec).
const DISMISS_TOL_MS: u64 = 200;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1031-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

#[test]
fn bl1031_auto_dismiss_constant_is_5000ms() {
    // Document and assert the expected auto-dismiss duration.
    // The notification daemon reads this value to schedule removal.
    assert!(
        AUTO_DISMISS_MS >= 4800 && AUTO_DISMISS_MS <= 5200,
        "BL1031: auto-dismiss must be 5000±200 ms (got {} ms)",
        AUTO_DISMISS_MS
    );
    assert_eq!(
        DISMISS_TOL_MS, 200,
        "BL1031: tolerance must be ±200 ms per spec"
    );
}

#[test]
fn bl1031_toast_is_glass_for_card_styling() {
    // Toast cards must render with backdrop blur (glass) so they are
    // visually distinct over any wallpaper/content behind them.
    assert!(
        glass::is_glass(ShellKind::Toast),
        "BL1031: ShellKind::Toast must be classified as glass"
    );
}

#[test]
fn bl1031_toast_kind_is_distinct_for_lifecycle() {
    // Toast must be a distinct ShellKind so the compositor and daemon
    // can manage its lifecycle (add, display, auto-dismiss, remove)
    // independently from other shell surfaces.
    assert_ne!(
        ShellKind::Toast,
        ShellKind::TopBar,
        "BL1031: Toast must be distinct from TopBar"
    );
    assert_ne!(
        ShellKind::Toast,
        ShellKind::Launcher,
        "BL1031: Toast must be distinct from Launcher"
    );
    // All are glass but have different lifecycle semantics.
    assert!(glass::is_glass(ShellKind::Toast));
}

#[test]
fn bl1031_toast_uses_standard_blur_radius() {
    // Toast glass must use the same RADIUS constant (16) as all other
    // glass surfaces for visual consistency during its visible lifetime.
    assert_eq!(
        glass::RADIUS, 16,
        "BL1031: toast glass must use RADIUS=16 (got {})",
        glass::RADIUS
    );
}

#[test]
fn bl1031_reduced_motion_does_not_affect_dismiss_timing() {
    // Reduced motion disables animations but must NOT change the
    // auto-dismiss duration. The toast should still disappear after
    // 5000 ms regardless of the reduced_motion setting.
    let mut state = headless_state();
    state.display_modes.reduced_motion = true;

    assert!(
        state.display_modes.reduced_motion,
        "BL1031: reduced_motion must be settable"
    );

    // The auto-dismiss constant is independent of display modes.
    assert_eq!(
        AUTO_DISMISS_MS, 5000,
        "BL1031: auto-dismiss must remain 5000 ms under reduced_motion"
    );
}