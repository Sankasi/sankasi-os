//! BL2430: Reduce Motion in the compositor (docs/design/fluid.md section 15: geometry springs become cross-fades, parallax and overshoot go,
//! nothing is dropped). In a headless session with Reduce Motion on, a window's entrance and exit move nothing (the geometry is the final
//! one in every frame; only opacity may change, in a short cross-fade), a workspace switch has no slide, an appearance change has no
//! fade-over, and the overview's thumbnails are at their places from the first frame. With Reduce Motion off the same calls do animate,
//! so the test would notice if the setting did nothing.
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows::{self, motion};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn state(reduce: bool) -> CompositorState {
    let mut st = CompositorState::new(OutputConfig { name: "BL2430".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    st.display_modes.reduced_motion = reduce;
    windows::add_window(&mut st, WindowId(1), "One".into(), Rect { x: 100, y: 100, width: 700, height: 500 }, "com.test.one".into());
    windows::add_window(&mut st, WindowId(2), "Two".into(), Rect { x: 500, y: 200, width: 640, height: 420 }, "com.test.two".into());
    windows::add_workspace(&mut st);
    st.motion.active.clear();
    st.motion.ghosts.clear();
    st
}

#[test]
fn bl2430_window_entrance_and_exit_move_nothing_under_reduce_motion() {
    for kind in [motion::Kind::Open, motion::Kind::Close, motion::Kind::Minimize, motion::Kind::Restore] {
        // control: with motion on, the window travels
        let mut on = state(false);
        let t0 = Instant::now();
        motion::start_at(&mut on, WindowId(2), kind, t0);
        let moving = on.motion.active.get(&WindowId(2)).map(|m| {
            let dest = motion::frame_of(&on.windows[&WindowId(2)]);
            let v = motion::sample(m, t0 + Duration::from_millis(40), dest, dest);
            (v.outline.w - dest.width as f64).abs() > 0.5 || (v.outline.x - dest.x as f64).abs() > 0.5 || (v.outline.y - dest.y as f64).abs() > 0.5
        });
        assert_eq!(moving, Some(true), "{kind:?}: with Reduce Motion off the window travels");

        // Reduce Motion: no spatial motion at all, a cross-fade of at most 120 ms or nothing
        let mut off = state(true);
        motion::start_at(&mut off, WindowId(2), kind, t0);
        let dest = motion::frame_of(&off.windows[&WindowId(2)]);
        let own = off.windows[&WindowId(2)].geometry;
        if let Some(m) = off.motion.active.get(&WindowId(2)) {
            assert!(m.drive.is_none(), "{kind:?}: no spring under Reduce Motion");
            assert!(m.plan.duration_ms <= 120.0, "{kind:?}: a short cross-fade, got {} ms", m.plan.duration_ms);
            for ms in [0u64, 16, 40, 80, 119] {
                let v = motion::sample(m, t0 + Duration::from_millis(ms), dest, dest);
                assert!((v.outline.w - dest.width as f64).abs() < 0.5 && (v.outline.h - dest.height as f64).abs() < 0.5, "{kind:?} at {ms} ms: no scale");
                assert!((v.outline.x - dest.x as f64).abs() < 0.5 && (v.outline.y - dest.y as f64).abs() < 0.5, "{kind:?} at {ms} ms: no travel");
            }
        }
        assert_eq!(off.windows[&WindowId(2)].geometry, own, "{kind:?}: the window's own rectangle is the final one");
    }
}

#[test]
fn bl2430_workspace_switch_theme_change_and_overview_do_not_animate_under_reduce_motion() {
    let frame = Arc::new((vec![0u8; 4], 1u32, 1u32));
    // a workspace switch: the outgoing frame is kept and the new workspace slides over it, unless Reduce Motion is on
    let mut on = state(false);
    windows::switch_workspace(&mut on, 1);
    on.workspace_from = Some(frame.clone());
    assert!(motion::workspace_slide(&on).is_some(), "control: the slide runs with Reduce Motion off");
    let mut off = state(true);
    windows::switch_workspace(&mut off, 1);
    off.workspace_from = Some(frame.clone());
    assert!(motion::workspace_slide(&off).is_none(), "no slide under Reduce Motion: the new workspace is simply there");
    assert_eq!(off.pane.active_workspace(), 1, "and the switch itself happened at once");

    // an appearance change: no fade-over under Reduce Motion
    let mut on = state(false);
    on.theme_fade = Some((frame.clone(), Instant::now()));
    assert!(motion::theme_fade(&on).is_some(), "control: the fade runs with Reduce Motion off");
    let mut off = state(true);
    off.theme_fade = Some((frame, Instant::now()));
    assert!(motion::theme_fade(&off).is_none(), "no fade-over under Reduce Motion");

    // the overview: from the first frame every thumbnail is at its slot (no zoom), with Reduce Motion off it starts at the window's own place
    let mut on = state(false);
    overview::open(&mut on);
    let pose_on = overview::pose(&on, on.overview.as_ref().unwrap());
    assert!(pose_on.spatial < 0.5, "control: the zoom starts from the windows' own places ({})", pose_on.spatial);
    let mut off = state(true);
    overview::open(&mut off);
    let pose_off = overview::pose(&off, off.overview.as_ref().unwrap());
    assert_eq!(pose_off.spatial, 1.0, "no zoom under Reduce Motion: the thumbnails are at their slots at once");
}
