//! BL1554 (docs/design/fluid.md 12.5, section 10 Continuity family) asked for a workspace switch that is a `geometry.overview` spring with
//! velocity carried through a reversal. BL2418 then replaced that with the slide the design decided on: 220 ms, cubic-bezier(0.22, 1, 0.36, 1),
//! in the direction of travel, and look-and-feel.md section 9 gives the workspace switch the `base` (220 ms) token and wins over fluid.md
//! (coordinator ruling for BL3284). Four of the old spring tests have therefore failed since BL2418 (the spring stepper is a stub; the
//! integration test could not hold the motion clock either). These are the same questions asked of the shipped slide, on a held motion clock
//! moved by hand: the slide's own curve and length, what a reversal does, what the renderer reads, and that each display keeps its own set.
//! (The velocity carry itself is no longer a requirement of the slide: a reversal restarts the 220 ms ease, BL2418.)

use super::motion::{self, freeze_clock, workspace_switch_progress};
use super::{settle_workspace_transit, switch_workspace};
use crate::output_workspaces;
use crate::state::{CompositorState, OutputConfig};
use std::time::Duration;

fn cfg(name: &str) -> OutputConfig {
    OutputConfig { name: name.into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal }
}

fn state() -> CompositorState {
    let mut s = CompositorState::new(cfg("BL1554-TEST"));
    s.display_modes.reduced_motion = false;
    let _ = s.pane.add_workspace();
    s.pane.switch_workspace(0);
    s
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

const TRAVEL: f64 = 0.12;

#[test]
fn bl1554_a_switch_is_a_220_ms_bezier_slide_in_the_direction_of_travel() {
    let clock = freeze_clock();
    let mut s = state();
    assert!(!motion::reduced(&s), "the test machine's Reduce motion is off, so the slide runs");
    switch_workspace(&mut s, 1);
    let t = s.workspace_transit.as_ref().expect("a switch is in flight");
    assert_eq!((t.origin, t.target, t.direction), (0, 1, 1.0), "forward in the direction of travel");
    assert!(t.deadline.duration_since(t.anim_start) >= ms(220), "the rollback deadline waits for the slide");
    let (offset, alpha) = workspace_switch_progress(&s);
    assert!((alpha - 0.0).abs() < 1e-9 && (offset - TRAVEL).abs() < 1e-9, "at the start the outgoing picture shows ({offset}, {alpha})");
    clock.advance(ms(60));
    let (offset, alpha) = workspace_switch_progress(&s);
    let want = motion::bl2418_bezier_ease(60.0 / 220.0);
    assert!((alpha - want).abs() < 1e-9, "after 60 ms the slide is at {alpha}, the curve says {want}");
    assert!(alpha > 0.1 && alpha < 0.9, "and it is still on its way");
    assert!((offset - TRAVEL * (1.0 - alpha)).abs() < 1e-9, "the offset is the token's 12 % travel scaled by what is left: {offset}");
    assert!(!motion::step_workspace_motion(&mut s), "not done at 60 ms");
    clock.advance(ms(200));
    assert!(motion::step_workspace_motion(&mut s), "the 220 ms slide has run");
    assert_eq!(workspace_switch_progress(&s), (0.0, 1.0), "and shows the new workspace whole");
    settle_workspace_transit(&mut s);
    assert!(s.workspace_transit.is_none());
    assert_eq!(s.pane.active_workspace(), 1, "the new workspace is the active one");
}

#[test]
fn bl1554_the_curve_has_no_overshoot_and_never_goes_backwards() {
    let mut last = 0.0;
    for i in 0..=220 {
        let e = motion::bl2418_bezier_ease(i as f64 / 220.0);
        assert!(e >= last - 1e-12, "the ease went back at {i} ms: {last} -> {e}");
        assert!(e <= 1.0 + 1e-9, "the ease overshoots at {i} ms: {e}");
        last = e;
    }
    assert!((last - 1.0).abs() < 1e-9);
}

#[test]
fn bl1554_a_switch_reversed_at_150_ms_restarts_the_ease_and_the_pane_returns_when_it_has_run() {
    let clock = freeze_clock();
    let mut s = state();
    switch_workspace(&mut s, 1);
    clock.advance(ms(150));
    let (_, mid) = workspace_switch_progress(&s);
    assert!(mid > 0.5 && mid < 1.0, "well into the slide: {mid}");
    // the user switches back to the workspace being left: the real action path
    switch_workspace(&mut s, 0);
    let t = s.workspace_transit.as_ref().expect("the switch was retargeted, not refused");
    assert!(t.returning);
    assert_eq!(s.pane.active_workspace(), 1, "the live workspace stays the new one until the slide has settled back");
    // BL2418: the 220 ms timer restarts from now (the velocity is not carried: look-and-feel.md section 9, fixed tokens, no springs)
    assert_eq!(t.anim_start, motion::now());
    // ...but the picture does not jump: the new ease starts from the slide's current position (coordinator ruling on BL1554)
    let (offset_after, alpha_after) = workspace_switch_progress(&s);
    assert!((alpha_after - mid).abs() < 1e-9, "no jump at the reversal: {mid} -> {alpha_after}");
    assert!((offset_after - TRAVEL * (1.0 - mid)).abs() < 1e-9, "the offset is the same one: {offset_after}");
    // and it heads back to the outgoing picture from there, never beyond either end
    let mut last = alpha_after;
    for step in 1..=11 {
        clock.advance(ms(20));
        let a = workspace_switch_progress(&s).1;
        assert!(a <= last + 1e-9 && (0.0..=1.0).contains(&a), "the returning slide moves one way, inside the range: {last} -> {a} at {} ms", step * 20);
        last = a;
    }
    clock.advance(ms(300));
    assert!(motion::step_workspace_motion(&mut s), "the reversed slide settles");
    settle_workspace_transit(&mut s);
    assert!(s.workspace_transit.is_none());
    assert_eq!(s.pane.active_workspace(), 0, "the pane is back on the workspace the user returned to");
}

#[test]
fn bl1554_a_forward_request_while_returning_sends_the_slide_forward_again() {
    let clock = freeze_clock();
    let mut s = state();
    switch_workspace(&mut s, 1);
    clock.advance(ms(150));
    switch_workspace(&mut s, 0);
    clock.advance(ms(80));
    let before = workspace_switch_progress(&s).1;
    switch_workspace(&mut s, 1);
    let t = s.workspace_transit.as_ref().unwrap();
    assert!(!t.returning, "heading to the new workspace again");
    assert!((workspace_switch_progress(&s).1 - before).abs() < 1e-9, "the second reversal does not jump either");
    clock.advance(ms(300));
    assert!(motion::step_workspace_motion(&mut s));
    settle_workspace_transit(&mut s);
    assert_eq!(s.pane.active_workspace(), 1);
}

#[test]
fn bl1554_reduce_motion_is_a_cut_for_the_slide() {
    // look-and-feel.md section 9 (BL3284): with Reduce motion on there is no slide to measure
    let _clock = freeze_clock();
    let mut s = state();
    s.display_modes.reduced_motion = true;
    switch_workspace(&mut s, 1);
    assert_eq!(workspace_switch_progress(&s), (0.0, 1.0), "the new workspace is shown at once");
}

#[test]
fn bl1554_each_display_keeps_its_own_workspace_set() {
    let mut s = CompositorState::new(cfg("eDP-1"));
    s.display_modes.reduced_motion = false;
    s.register_secondary_output(cfg("HDMI-A-1"), (1920, 0));
    while s.pane.workspaces().len() < 4 {
        super::add_workspace(&mut s);
    }
    // workspaces 0 and 2 belong to output 0, 1 and 3 to output 1
    s.pane.set_workspace_output(0, Some(0));
    s.pane.set_workspace_output(2, Some(0));
    s.pane.set_workspace_output(1, Some(1));
    s.pane.set_workspace_output(3, Some(1));
    let (out0, out1) = (s.outputs[0].id, s.outputs[1].id);
    s.output_workspaces.insert(out0, 0);
    s.output_workspaces.insert(out1, 1);
    assert_eq!(output_workspaces::active(&s, 0), 0);
    assert_eq!(output_workspaces::active(&s, 1), 1);
    assert!(output_workspaces::switch(&mut s, 1, 3));
    assert_eq!(output_workspaces::active(&s, 1), 3, "the second display moved");
    assert_eq!(output_workspaces::active(&s, 0), 0, "the first display did not");
    switch_workspace(&mut s, 2);
    assert_eq!(output_workspaces::active(&s, 0), 2, "display 0 moved");
    assert_eq!(output_workspaces::active(&s, 1), 3, "display 1 keeps its workspace");
    let view0 = output_workspaces::snapshot(&s, 0).unwrap();
    let view1 = output_workspaces::snapshot(&s, 1).unwrap();
    assert_eq!(view0.ids, vec![0, 2], "display 0's workspace set");
    assert_eq!(view1.ids, vec![1, 3], "display 1's workspace set");
}
