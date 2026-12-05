//! BL1629: a display change keeps the physical speed of running animations. A 360 ms slide on a 60 Hz virtual output is
//! switched to 144 Hz by a real output-management apply 120 ms in; every presented frame stays on the 60 Hz reference curve.
use crate::output_management::{apply_pending, PendingApply};
use crate::state::{CompositorState, OutputConfig};
use crate::windows::motion::{freeze_clock, now};
use sankasi_motion::transition::{Pose, Transition};
use sankasi_motion::{registry, Mode, Plan};
use std::time::Duration;

fn slide(start_ms: f64) -> Transition {
    let plan = Plan { event: "window.open".into(), mode: Mode::Full, duration_ms: 360.0, curve: registry().curve("standard") };
    let from = Pose::new(0.0, 0.0, 100.0, 100.0, 1.0);
    let to = Pose::new(1000.0, 0.0, 100.0, 100.0, 1.0);
    Transition::new(start_ms, &plan, from, to, to)
}

#[test]
fn bl1629_output_management_refresh_change_keeps_the_slide_on_the_reference_curve() {
    let clock = freeze_clock();
    let mut state = CompositorState::new(OutputConfig { name: "DP-1".into(), physical_size: (1920, 1080), refresh_hz: 60, ..Default::default() });
    let t0 = state.telemetry.ms(now());
    let reference = slide(t0);
    state.start_paced("DP-1", "slide", slide(t0));
    let mut frames: Vec<(f64, f64)> = Vec::new();
    let mut switched = false;
    let mut cursor = 0.0f64; // ms since t0 of the last presented frame
    loop {
        let frame = 1000.0 / state.outputs[0].config.refresh_hz as f64;
        if !switched && cursor + frame > 120.0 {
            clock.advance(Duration::from_secs_f64((120.0 - cursor) / 1000.0));
            cursor = 120.0;
            let change = PendingApply { name: Some("DP-1".into()), custom_mode: Some((1920, 1080, 144_000)), ..Default::default() };
            assert!(apply_pending(&mut state, &[change]));
            assert_eq!(state.outputs[0].config.refresh_hz, 144);
            switched = true;
            continue;
        }
        clock.advance(Duration::from_secs_f64(frame / 1000.0));
        cursor += frame;
        let stepped = state.paced.step_all();
        let (_, pose, last) = stepped.into_iter().next().expect("the slide is still running");
        frames.push((t0 + cursor, pose.x));
        if last {
            break;
        }
        assert!(frames.len() < 200, "the slide never finished");
    }
    for (t, x) in &frames {
        let want = reference.sample(*t).x;
        assert!((x - want).abs() <= 0.5, "at {:.2} ms: {x:.2} px against the curve's {want:.2} px", t - t0);
    }
    let end = frames.last().unwrap().0 - t0;
    assert!(end >= 360.0 - 1e-6 && end - 360.0 < 1000.0 / 144.0 + 1e-6, "the end moved by less than a frame: {end} ms");
    assert!(frames.iter().filter(|(t, _)| *t - t0 > 120.0).count() > 20, "the 144 Hz frames ran after the switch");
}

#[test]
fn bl1629_an_unchanged_refresh_rebases_nothing() {
    let _clock = freeze_clock();
    let mut state = CompositorState::new(OutputConfig { name: "DP-1".into(), refresh_hz: 60, ..Default::default() });
    state.start_paced("DP-1", "slide", slide(0.0));
    assert_eq!(state.rebase_motion_to_refresh(10.0), 0);
    state.outputs[0].config.refresh_hz = 144;
    assert_eq!(state.rebase_motion_to_refresh(10.0), 1);
    assert_eq!(state.rebase_motion_to_refresh(20.0), 0, "the new frame duration is now the paced one");
}
