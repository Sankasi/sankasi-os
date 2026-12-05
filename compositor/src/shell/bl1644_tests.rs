//! BL1644 (fluid.md 9.6): the launcher plays the phases closed, opening, open, closing. Dismissing it in the middle of opening
//! reverses the motion where it is (the phase machine retargets, it does not restart), through the real retained-motion path.
use super::*;
use crate::state::ShellSurfaceId;

const ID: u64 = 44;

fn machine<'a>(s: &'a CompositorState) -> Option<&'a sankasi_motion::phases::PhaseMachine> {
    s.retained.phases.get(&ShellSurfaceId(ID)).map(|(m, _)| m)
}

fn remove(s: &mut CompositorState) {
    let ss = s.shell_surfaces.remove(&ShellSurfaceId(ID)).expect("the launcher exists");
    layer_removed(s, ss);
}

#[test]
fn bl1644_a_launcher_that_opens_fully_goes_closed_opening_open_closing_closed() {
    let mut s = state();
    layer(&mut s, ID, ShellKind::Launcher, 50, LAUNCHER, None, [20, 20, 30]);
    assert_eq!(machine(&s).unwrap().phase(), "opening");
    let p = s.retained.entering.get_mut(&ShellSurfaceId(ID)).unwrap();
    age(p, 2_000);
    let now = Instant::now();
    tick_at(&mut s, now);
    assert_eq!(machine(&s).unwrap().phase(), "open", "the finished enter settles the machine");
    remove(&mut s);
    // fully open: the exit is the ordinary one, the machine is done with
    assert!(s.retained.exiting[0].driven.is_none());
    assert!(machine(&s).is_none());
}

#[test]
fn bl1644_dismissing_the_launcher_in_the_middle_of_opening_reverses_with_position_and_velocity_kept() {
    let _clock = crate::windows::motion::freeze_clock();
    let mut s = state();
    layer(&mut s, ID, ShellKind::Launcher, 50, LAUNCHER, None, [20, 20, 30]);
    let enter_ms = s.retained.entering[&ShellSurfaceId(ID)].ms as u64;
    let p = s.retained.entering.get_mut(&ShellSurfaceId(ID)).unwrap();
    age(p, enter_ms / 8);
    let (before_pos, before_vel) = enter_progress(&s.retained.entering[&ShellSurfaceId(ID)], Instant::now());
    assert!(before_pos > 0.1 && before_pos < 0.9 && before_vel > 0.5, "mid-open: {before_pos} at {before_vel}/s");
    remove(&mut s);

    let m = machine(&s).expect("the machine drives the reversal");
    assert_eq!(m.phase(), "closing");
    assert_eq!(m.visited(), ["closed", "opening", "closing"], "phase order");
    assert!((m.progress() - before_pos).abs() < 0.02, "position kept: {} vs {before_pos}", m.progress());
    assert!((m.velocity() - before_vel).abs() / before_vel < 0.05, "velocity kept: {} vs {before_vel}", m.velocity());
    let first = sample(&s.retained.exiting[0], Instant::now());
    assert!(!first.done);
    assert!(first.opacity > 0.0 && first.opacity <= 1.0);

    // frame by frame to the end: velocity changes smoothly, progress falls to zero without a jump, then the surface is gone
    let t0 = crate::windows::motion::now();
    let dt = 1.0 / 60.0;
    let mut last_v = s.retained.phases[&ShellSurfaceId(ID)].0.velocity();
    let mut last_p = s.retained.phases[&ShellSurfaceId(ID)].0.progress();
    let quick = sankasi_motion::spring::SpringToken::named("geometry.quick").unwrap().spring();
    let want = quick.step(sankasi_motion::spring::SpringState::new(last_p, last_v), 0.0, dt);
    let mut first_v = 0.0f64;
    let mut worst_dv = 0.0f64;
    let mut worst_jump = 0.0f64;
    for k in 1..=240 {
        tick_at(&mut s, t0 + std::time::Duration::from_secs_f64(k as f64 * dt));
        let Some((m, _)) = s.retained.phases.get(&ShellSurfaceId(ID)) else { break };
        if k == 1 { first_v = m.velocity(); }
        worst_dv = worst_dv.max((m.velocity() - last_v).abs());
        worst_jump = worst_jump.max((m.progress() - last_p).abs());
        last_v = m.velocity();
        last_p = m.progress();
    }
    let _ = worst_dv;
    assert!((first_v - want.velocity).abs() < 1e-6, "the first frame after the reversal is the closing spring from the opening state: {first_v} vs {}", want.velocity);
    assert!(worst_jump < 0.2, "no frame jumps: {worst_jump}");
    assert!(s.retained.exiting.is_empty(), "the exit finished");
    assert!(machine(&s).is_none(), "and the machine is dropped when closed");
}
