//! BL1948: tooltip surfaces never take focus (pass_through). BL2233 supersedes the contact-only shadow BL1948 gave them: tooltips and
//! drag icons draw e2 with both layers (see bl2233_tests).

use super::*;

/// BL1948: non-tooltip namespaces do NOT get the contact-only shadow.
#[test]
fn bl1948_non_tooltip_namespaces_keep_their_elevation() {
    // Notifications keep e3
    let notif = layer_shadow_for(ShellKind::Launcher, "sankasi-notifications", true);
    assert!(notif.is_some());
    assert!(
        notif.unwrap().len() > 1,
        "BL1948: notifications must keep multi-layer elevation, not contact-only"
    );

    // Unknown overlay gets None
    let unknown = layer_shadow_for(ShellKind::Launcher, "some-random-surface", true);
    assert!(
        unknown.is_none(),
        "BL1948: unknown overlay must not get any shadow"
    );
}

/// BL1948: is_tooltip_namespace correctly identifies tooltip and drag-icon
/// namespaces and rejects unrelated ones.
#[test]
fn bl1948_is_tooltip_namespace_classification() {
    // Positive cases
    assert!(is_tooltip_namespace("sankasi-network-tooltip"));
    assert!(is_tooltip_namespace("sankasi-tooltip"));
    assert!(is_tooltip_namespace("my-custom-tooltip-thing"));
    assert!(is_tooltip_namespace("sankasi-drag-icon"));
    assert!(is_tooltip_namespace("sankasi-dnd-icon"));

    // Negative cases
    assert!(!is_tooltip_namespace("sankasi-launcher"));
    assert!(!is_tooltip_namespace("sankasi-notifications"));
    assert!(!is_tooltip_namespace("sankasi-toast"));
    assert!(!is_tooltip_namespace("sankasi-calendar"));
    assert!(!is_tooltip_namespace(""));
}

/// BL1948: a tooltip surface registered via layer_shell gets pass_through=true,
/// so pointer events pass through to the control beneath.
#[test]
fn bl1948_tooltip_surface_is_pass_through() {
    let mut state = crate::state::CompositorState::new(crate::state::OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (800, 600),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });

    // Register a tooltip layer surface
    let id = ShellSurfaceId(9901);
    crate::layer_shell::register_layer_surface(
        &mut state,
        id,
        ShellKind::Launcher,
        crate::state::Rect { x: 100, y: 100, width: 200, height: 40 },
        1,
        0,
        None,
        "sankasi-test-tooltip".into(),
    );

    let ss = state.shell_surfaces.get(&id).expect("tooltip surface registered");
    assert!(
        ss.pass_through,
        "BL1948: tooltip surface must have pass_through=true so pointer events reach controls beneath"
    );
}

/// BL1948: a drag-icon surface also gets pass_through=true.
#[test]
fn bl1948_drag_icon_surface_is_pass_through() {
    let mut state = crate::state::CompositorState::new(crate::state::OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (800, 600),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });

    let id = ShellSurfaceId(9902);
    crate::layer_shell::register_layer_surface(
        &mut state,
        id,
        ShellKind::Launcher,
        crate::state::Rect { x: 200, y: 200, width: 64, height: 64 },
        1,
        0,
        None,
        "sankasi-drag-icon".into(),
    );

    let ss = state.shell_surfaces.get(&id).expect("drag-icon surface registered");
    assert!(
        ss.pass_through,
        "BL1948: drag-icon surface must have pass_through=true"
    );
}

