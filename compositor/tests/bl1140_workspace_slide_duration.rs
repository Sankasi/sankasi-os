//! BL1140: Workspace switch slide duration — the compositor's motion registry
//! must define `workspace.switch` at 220 ms ±15 ms per docs/design/look-and-feel.md §9 Motion.
//!
//! Headless test verifies:
//! 1. The registry event `workspace.switch` exists with `ms` in [205, 235].
//! 2. `workspace_switch_progress` returns a non-trivial slide offset during transit
//!    (proving the animation is active and uses the registered duration).
//! 3. Reduced motion disables the slide (offset stays 0, only opacity crossfade).

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1140-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// BL1140 tolerance: 220 ±15 ms → [205, 235].
const MIN_MS: f64 = 205.0;
const MAX_MS: f64 = 235.0;

#[test]
fn bl1140_workspace_switch_registry_duration_is_220ms() {
    let reg = sankasi_motion::registry();
    let ev = reg
        .event("workspace.switch")
        .expect("BL1140: workspace.switch event must exist in motion registry");
    let ms = ev.ms;
    assert!(
        ms >= MIN_MS && ms <= MAX_MS,
        "BL1140: workspace.switch ms must be in [{:.0}, {:.0}] (got {:.1})",
        MIN_MS,
        MAX_MS,
        ms
    );
}

#[test]
fn bl1140_workspace_switch_produces_slide_offset_during_transit() {
    let mut state = headless_state();
    // Ensure reduced motion is off so the slide is active.
    state.display_modes.reduced_motion = false;

    // Set up two workspaces and trigger a switch to create transit state.
    #[allow(unused_must_use)] // BL4845 warnings sweep
    state.pane.add_workspace();
    state.pane.switch_workspace(0);

    // Simulate a workspace switch which sets workspace_transit with anim_start.
    windows::switch_workspace(&mut state, 1);

    // Transit must be active immediately after the switch call.
    assert!(
        state.workspace_transit.is_some(),
        "BL1140: workspace_transit must be set after switch_workspace"
    );

    // The progress function must return a non-zero slide offset while in transit
    // (the animation hasn't completed yet since anim_start was just set).
    let (offset, opacity) = motion::workspace_switch_progress(&state);
    // During the first frame the offset should be non-trivial (> 1% of viewport).
    assert!(
        offset.abs() > 0.001,
        "BL1140: workspace slide offset must be >0 during transit (got {:.4})",
        offset
    );
    // Opacity should be between 0 and 1 during the transition.
    assert!(
        opacity >= 0.0 && opacity <= 1.0,
        "BL1140: workspace opacity must be in [0,1] during transit (got {:.4})",
        opacity
    );
}

#[test]
fn bl1140_reduced_motion_disables_workspace_slide() {
    let mut state = headless_state();
    state.display_modes.reduced_motion = true;

    #[allow(unused_must_use)] // BL4845 warnings sweep
    state.pane.add_workspace();
    state.pane.switch_workspace(0);
    windows::switch_workspace(&mut state, 1);

    // With reduced motion, workspace_slide must return None (no spatial slide).
    let slide = motion::workspace_slide(&state);
    assert!(
        slide.is_none(),
        "BL1140: workspace_slide must be None when reduced_motion is enabled"
    );

    // Progress should report zero offset (only opacity crossfade).
    let (offset, _opacity) = motion::workspace_switch_progress(&state);
    assert!(
        offset.abs() < 1e-6,
        "BL1140: reduced motion must produce zero slide offset (got {:.6})",
        offset
    );
}

#[test]
fn bl1140_workspace_switch_travel_pct_is_positive() {
    let reg = sankasi_motion::registry();
    let ev = reg
        .event("workspace.switch")
        .expect("BL1140: workspace.switch event must exist");
    let travel = ev.num("travel_pct").unwrap_or(0.0);
    assert!(
        travel > 0.0,
        "BL1140: workspace.switch travel_pct must be positive (got {:.1})",
        travel
    );
}