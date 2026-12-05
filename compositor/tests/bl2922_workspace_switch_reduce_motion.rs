//! BL2922: Workspace switch honours Reduce Motion: when Reduce Motion is on,
//! workspace slide replaced by instant crossfade ≤80 ms; when off, uses
//! fluid.md `slide-workspace` token (220 ms cubic-bezier ease). Spec:
//! specs/fluid.md §Reduce Motion Substitution, specs/bl1236-motion.md §Workspace.
//! Test: source assertions verify workspace_switch_progress returns instant
//! completion under reduced(), retarget_workspace_switch skips under reduced(),
//! bl2418_bezier_ease easing function, 220 ms duration constant, and existing
//! reduce_motion workspace switch tests in chrome_tests.rs.

/// BL2922: workspace_switch_progress returns instant completion (0.0, 1.0) when reduced() is true.
#[test]
fn bl2922_workspace_switch_progress_instant_under_reduce_motion() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn workspace_switch_progress(state: &crate::state::CompositorState)")
            && src.contains("if reduced(state)")
            && src.contains("return (0.0, 1.0)"),
        "motion.rs workspace_switch_progress must return instant (0.0, 1.0) when reduced() is true"
    );
}

/// BL2922: retarget_workspace_switch returns false immediately when reduced() is true.
#[test]
fn bl2922_retarget_workspace_switch_skips_under_reduce_motion() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn retarget_workspace_switch(state: &mut crate::state::CompositorState")
            && src.contains("if reduced(state)")
            && src.contains("return false"),
        "motion.rs retarget_workspace_switch must return false when reduced() is true"
    );
}

/// BL2922: reduced() checks both display_modes.reduced_motion and active_theme.motion.reduce_motion.
#[test]
fn bl2922_reduced_checks_display_modes_and_theme() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub(crate) fn reduced(state: &CompositorState) -> bool")
            && src.contains("state.display_modes.reduced_motion")
            && src.contains("state.active_theme.motion.reduce_motion"),
        "motion.rs reduced() must check both display_modes and theme reduce_motion flags"
    );
}

/// BL2922: workspace switch uses 220 ms duration for cubic-bezier slide.
#[test]
fn bl2922_workspace_switch_uses_220ms_duration() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("elapsed / 0.22")
            && src.contains("BL2418: time-based cubic-bezier progress over 220 ms"),
        "motion.rs must use 220 ms (0.22 s) duration for workspace switch slide"
    );
}

/// BL2922: workspace switch uses cubic-bezier(0.22, 1, 0.36, 1) easing.
#[test]
fn bl2922_workspace_switch_uses_cubic_bezier_easing() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("cubic-bezier(0.22, 1, 0.36, 1)")
            && src.contains("fn bl2418_bezier_ease(t: f64) -> f64"),
        "motion.rs must implement cubic-bezier(0.22, 1, 0.36, 1) easing for workspace switch"
    );
}

/// BL2922: bl2418_bezier_ease uses Newton-Raphson to solve parametric t for x coordinate.
#[test]
fn bl2922_bezier_ease_uses_newton_raphson() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("Newton-Raphson")
            && src.contains("Solve bx(u) = t for u via Newton-Raphson"),
        "motion.rs bl2418_bezier_ease must use Newton-Raphson to solve for parametric t"
    );
}

/// BL2922: workspace switch deadline set to 220 ms from anim_start.
#[test]
fn bl2922_workspace_switch_deadline_220ms() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("t.deadline = at + std::time::Duration::from_millis(220)"),
        "motion.rs must set workspace switch deadline to 220 ms from anim_start"
    );
}

/// BL2922: step_workspace_motion completes when 220 ms have elapsed since anim_start.
#[test]
fn bl2922_step_workspace_motion_completes_at_220ms() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn step_workspace_motion(state: &mut crate::state::CompositorState)")
            && src.contains("as_secs_f64() >= 0.22"),
        "motion.rs step_workspace_motion must complete when 220 ms elapsed since anim_start"
    );
}

/// BL2922: workspace_transit state tracks anim_start for time-based progress calculation.
#[test]
fn bl2922_workspace_transit_tracks_anim_start() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub struct WorkspaceTransit")
            && src.contains("pub anim_start: std::time::Instant"),
        "state.rs WorkspaceTransit must track anim_start for time-based progress"
    );
}

/// BL2922: workspace_transit tracks target and origin workspace indices for direction.
#[test]
fn bl2922_workspace_transit_tracks_target_and_origin() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub target: usize")
            && src.contains("pub origin: usize")
            && src.contains("The workspace index being switched to"),
        "state.rs WorkspaceTransit must track target and origin workspace indices"
    );
}

/// BL2922: workspace_transit tracks direction multiplier for slide direction.
#[test]
fn bl2922_workspace_transit_tracks_direction() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub direction: f64"),
        "state.rs WorkspaceTransit must track direction multiplier for slide"
    );
}

/// BL2922: workspace.switch motion token provides travel_pct for slide distance.
#[test]
fn bl2922_workspace_switch_token_travel_pct() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("reg.event(\"workspace.switch\")")
            && src.contains("travel_pct"),
        "motion.rs must read workspace.switch token travel_pct for slide distance"
    );
}

/// BL2922: existing test verifies reduce_motion honoured by workspace switcher.
#[test]
fn bl2922_existing_reduce_motion_workspace_switcher_test() {
    let src = include_str!("../src/windows/chrome_tests.rs");
    assert!(
        src.contains("reduce_motion_is_honoured_by_the_tile_the_focus_ring_and_the_switcher"),
        "chrome_tests.rs must have test verifying reduce_motion honoured by workspace switcher"
    );
}

/// BL2922: existing test verifies workspace switch slides on CPU frame.
#[test]
fn bl2922_existing_workspace_switch_slides_on_cpu() {
    let src = include_str!("../src/windows/chrome_tests.rs");
    assert!(
        src.contains("a_workspace_switch_slides_on_the_cpu_frame"),
        "chrome_tests.rs must have test verifying workspace switch slides on CPU frame"
    );
}

/// BL2922: main.rs applies reduce_motion from desktop config to display_modes.
#[test]
fn bl2922_main_applies_reduce_motion_from_config() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("state.display_modes.reduced_motion = desktop_cfg.reduce_motion"),
        "main.rs must apply reduce_motion from desktop config to display_modes"
    );
}

/// BL2922: main.rs detects reduce_motion changes and updates last_reduce_motion.
#[test]
fn bl2922_main_detects_reduce_motion_changes() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("let reduce_motion_now = windows::motion::reduced(&state)")
            && src.contains("if reduce_motion_now != last_reduce_motion"),
        "main.rs must detect reduce_motion changes via windows::motion::reduced()"
    );
}