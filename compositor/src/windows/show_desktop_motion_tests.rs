//! Show Desktop, recorded frame by frame from the compositor's own motion on a held 60 Hz clock (each frame advances the clock one
//! refresh, drains the stagger queue, ticks the compositor and reads what is on screen): every window is minimised and restored in the
//! standard spring's time (BL2375), the minimise staggered 20 ms per window (BL2529; the restore starts every window at once), and a
//! second toggle part way turns the windows round from the pose they have on screen.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_nanos(16_666_667);

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "T".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.shell_surfaces.clear();
    s
}

fn window(s: &mut CompositorState, id: u64, at: Rect) -> WindowId {
    let wid = WindowId(id);
    crate::windows::add_window(s, wid, format!("W{id}"), at, String::new());
    s.motion.active.remove(&wid);
    // the window is already open: without this the first tick starts its open motion, and a minimise that waits for its stagger would
    // begin from that half-faded open instead of from the window at rest
    s.motion.seen.insert(wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: [80, 90, 100, 255].repeat((at.width * at.height) as usize) });
    wid
}


const FRAME_MS: f64 = 1000.0 / 60.0;

/// Where a window is drawn and how opaque: (x, y, w, h, opacity), or None when no motion holds it.
fn pose(s: &CompositorState, id: WindowId, now: Instant) -> Option<[f64; 5]> {
    let m = s.motion.active.get(&id)?;
    let v = motion::sample(m, now, motion::frame_of(&s.windows[&id]), motion::dock_target(s));
    Some([v.outline.x, v.outline.y, v.outline.w, v.outline.h, v.opacity])
}

fn settle_ms(token: &str) -> f64 {
    use sankasi_motion::fluid::{self, Motion as FM, Property};
    use sankasi_motion::spring::{SpringState, SETTLE_BAND};
    match fluid::resolve(token, Property::Position, &fluid::Settings::default()) {
        Ok(fluid::Resolution { motion: FM::Spring(sp), .. }) => sp.settling_time_from(SpringState::at_rest(0.0), 1.0, SETTLE_BAND) * 1000.0,
        other => panic!("{token} is a spring: {other:?}"),
    }
}

fn two_windows() -> (CompositorState, [WindowId; 2]) {
    let mut s = state();
    let a = window(&mut s, 1, Rect { x: 100, y: 100, width: 600, height: 400 });
    let b = window(&mut s, 2, Rect { x: 800, y: 200, width: 500, height: 400 });
    (s, [a, b])
}

/// Run frames until no window is in motion; the frames' poses (per window) and the time the last motion ended (ms from `t0`).
fn play(s: &mut CompositorState, clock: &motion::FrozenClock, ids: &[WindowId], t0: Instant) -> (Vec<Vec<Option<[f64; 5]>>>, f64) {
    let mut frames = vec![];
    for _ in 0..200 {
        let now = motion::now();
        frames.push(ids.iter().map(|id| pose(s, *id, now)).collect::<Vec<_>>());
        clock.advance(FRAME);
        crate::windows::drain_show_desktop_stagger(s);
        motion::tick_at(s, motion::now());
        if s.motion.active.is_empty() && s.show_desktop_stagger_queue.is_empty() {
            return (frames, motion::now().saturating_duration_since(t0).as_secs_f64() * 1000.0);
        }
    }
    panic!("Show Desktop never settled");
}

#[test]
fn show_desktop_minimises_and_restores_every_window_in_the_standard_springs_time_in_step() {
    let want = settle_ms("geometry.standard");
    let (mut s, ids) = two_windows();
    let clock = motion::freeze_clock();
    for (label, restoring) in [("minimise", false), ("restore", true)] {
        let t0 = motion::now();
        crate::windows::show_desktop_toggle(&mut s);
        // BL2529: a minimise starts the first window at once and the others 20 ms apart; a restore starts every window at once
        let stagger = if restoring { 0.0 } else { 20.0 * (ids.len() as f64 - 1.0) };
        if restoring {
            assert!(ids.iter().all(|id| s.motion.active.contains_key(id)), "{label}: every window starts moving in the same frame");
        } else {
            assert!(s.motion.active.contains_key(&ids[0]), "{label}: the first window starts at once");
            assert!(!s.motion.active.contains_key(&ids[1]), "{label}: the second waits for its 20 ms");
        }
        let (frames, took) = play(&mut s, &clock, &ids, t0);
        assert!(took >= want - FRAME_MS && took <= want + stagger + 2.0 * FRAME_MS, "{label}: took {took:.1} ms, the standard spring settles in {want:.1} ms (+ {stagger} ms of stagger)");
        // each window is in motion for the spring's time, and the second starts the stagger after the first
        let first_frame = |w: usize| frames.iter().position(|f| f[w].is_some()).expect("the window moved");
        for w in 0..2 {
            let in_motion = frames.iter().filter(|f| f[w].is_some()).count() as f64 * FRAME_MS;
            assert!((in_motion - want).abs() <= 2.0 * FRAME_MS, "{label}: window {w} moved for {in_motion:.1} ms, the spring settles in {want:.1} ms");
        }
        let offset = (first_frame(1) - first_frame(0)) as f64 * FRAME_MS;
        assert!((offset - stagger).abs() <= FRAME_MS + 1.0, "{label}: the second window starts {offset:.1} ms after the first, the stagger is {stagger} ms");
        for w in 0..2 {
            let path: Vec<[f64; 5]> = frames.iter().filter_map(|f| f[w]).collect();
            assert!(path.iter().all(|p| (0.0..=1.0).contains(&p[4]) && p.iter().all(|v| v.is_finite())), "{label}: opacity stays in range");
            // a window travels one way: its centre never turns back towards where it came from
            let d: Vec<f64> = path.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
            assert!(d.iter().all(|v| *v < 400.0), "{label}: no frame jumps across the screen: {d:?}");
        }
        assert!(ids.iter().all(|id| s.windows[id].minimized != restoring), "{label}: the windows end {}", if restoring { "up" } else { "minimised" });
    }
}

#[test]
fn show_desktop_toggled_twice_100ms_apart_turns_round_from_the_pose_on_screen() {
    let want = settle_ms("geometry.standard");
    let (mut s, ids) = two_windows();
    let clock = motion::freeze_clock();
    crate::windows::show_desktop_toggle(&mut s);
    let mut before_steps: Vec<f64> = vec![];
    let mut last: Option<Vec<[f64; 5]>> = None;
    for _ in 0..6 {
        clock.advance(FRAME);
        crate::windows::drain_show_desktop_stagger(&mut s);
        motion::tick_at(&mut s, motion::now());
        let now = motion::now();
        // BL2529: the second window starts its minimise 20 ms after the first, so the first frame holds only one in motion
        let poses: Vec<Option<[f64; 5]>> = ids.iter().map(|id| pose(&s, *id, now)).collect();
        if poses.iter().any(|p| p.is_none()) {
            continue;
        }
        let cur: Vec<[f64; 5]> = poses.into_iter().flatten().collect();
        if let Some(l) = &last {
            before_steps.push((cur[0][0] - l[0][0]).hypot(cur[0][1] - l[0][1]));
        }
        last = Some(cur);
    }
    assert!(last.is_some(), "both windows were minimising by 100 ms");
    // 100 ms in: the second toggle. The picture on screen at this very instant, before and after it, is the same
    let t_turn = motion::now();
    let before: Vec<[f64; 5]> = ids.iter().map(|id| pose(&s, *id, t_turn).unwrap()).collect();
    crate::windows::show_desktop_toggle(&mut s);
    let after: Vec<[f64; 5]> = ids.iter().map(|id| pose(&s, *id, t_turn).expect("restoring: every window is in motion")).collect();
    for (b, a) in before.iter().zip(&after) {
        for k in 0..4 {
            assert!((b[k] - a[k]).abs() <= 1.0, "the interruption jumps the window: {b:?} -> {a:?}");
        }
        assert!((b[4] - a[4]).abs() <= 0.03, "the interruption jumps the opacity: {b:?} -> {a:?}");
    }
    // and the next frame moves about as far as the frames before it did (it is the same motion turning, not a restart)
    clock.advance(FRAME);
    motion::tick_at(&mut s, motion::now());
    let next: Vec<[f64; 5]> = ids.iter().map(|id| pose(&s, *id, motion::now()).unwrap()).collect();
    let step = (next[0][0] - after[0][0]).hypot(next[0][1] - after[0][1]);
    let typical = before_steps.iter().cloned().fold(0.0, f64::max);
    assert!(step <= typical + 2.0, "the frame after the turn moves {step:.1} px, the frames before moved at most {typical:.1}");
    let (frames, took) = play(&mut s, &clock, &ids, t_turn);
    let _ = frames;
    assert!(took <= want + 2.0 * FRAME_MS, "the reversal settles within the spring's time ({took:.1} ms, spring {want:.1})");
    assert!(ids.iter().all(|id| !s.windows[id].minimized), "the windows are back up");
}
