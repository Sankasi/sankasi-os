//! Client motion hints cannot override the user's Reduce Motion preference.
use sankasi_compositor::{
    output::Transform,
    shell::retained::{Decl, Effect},
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows::{self, motion},
};
use std::time::{Duration, Instant};

fn desktop(reduced: bool) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL677".into(),
        physical_size: (640, 480),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    });
    s.display_modes.reduced_motion = reduced;
    let id = WindowId(677);
    windows::add_window(
        &mut s,
        id,
        "Motion client".into(),
        Rect {
            x: 60,
            y: 90,
            width: 180,
            height: 120,
        },
        "bl677".into(),
    );
    let w = s.windows.get_mut(&id).unwrap();
    w.geometry = Rect {
        x: 60,
        y: 90,
        width: 180,
        height: 120,
    };
    w.client_pixels = Some(ClientBufferPixels {
        width: 180,
        height: 120,
        scale: 1,
        pixels: [24, 160, 72, 255].repeat(180 * 120),
    });
    s.motion.active.clear();
    s.retained.off = false;
    s.retained.window_decl.insert(
        id,
        Decl {
            enter: Effect::Fade,
            exit: Effect::Fade,
            ..Decl::default()
        },
    );
    (s, id)
}

#[test]
fn reduced_motion_cannot_be_overridden_by_client_open_fade() {
    let (mut s, id) = desktop(true);
    motion::start(&mut s, id, motion::Kind::Open);
    assert!(
        !s.motion.active.contains_key(&id),
        "client fade must appear at its final pose on the request frame"
    );
    motion::start_at(&mut s, id, motion::Kind::Open, Instant::now());
    assert!(
        !s.motion.active.contains_key(&id),
        "presentation-clock path must also honor Reduce Motion"
    );
}

#[test]
fn reduced_motion_cannot_be_overridden_by_client_close_fade() {
    let (mut s, id) = desktop(true);
    let w = s.windows.remove(&id).unwrap();
    motion::window_closed(&mut s, &w);
    assert!(
        s.motion.ghosts.is_empty(),
        "client fade must not leave a closing snapshot under Reduce Motion"
    );
}

#[test]
fn client_fades_still_animate_when_reduce_motion_is_off() {
    let (mut s, id) = desktop(false);
    motion::start(&mut s, id, motion::Kind::Open);
    assert!(s.motion.active[&id].plan.animates());
    assert_eq!(s.motion.active[&id].plan.duration_ms, 220.0);
    s.motion.active.clear();
    let w = s.windows.remove(&id).unwrap();
    motion::window_closed(&mut s, &w);
    assert_eq!(s.motion.ghosts.len(), 1);
    assert_eq!(s.motion.ghosts[0].plan.duration_ms, 80.0);
}

#[test]
fn window_open_samples_standard_curve_and_finishes_at_220ms() {
    let (mut s, id) = desktop(false);
    s.retained.window_decl.clear();
    let start = Instant::now();
    motion::start_at(&mut s, id, motion::Kind::Open, start);
    let m = &s.motion.active[&id];
    assert_eq!(m.plan.duration_ms, 220.0);
    for ms in [0, 16, 55, 110, 165, 219, 220, 250] {
        let v = motion::sample(
            m,
            start + Duration::from_millis(ms),
            motion::frame_of(&s.windows[&id]),
            motion::dock_target(&s),
        );
        let expected = sankasi_motion::registry()
            .curve("standard")
            .eval(ms as f64 / 220.0);
        assert!(
            (v.opacity - expected).abs() < 1e-6,
            "at {ms}ms expected standard opacity {expected}, got {}",
            v.opacity
        );
        assert_eq!(v.done, ms >= 220);
    }
}

#[test]
fn inspect_exposes_actual_presentation_samples_for_coordinator_checks() {
    let (mut s, id) = desktop(false);
    s.retained.window_decl.clear();
    s.motion.seen.insert(id);
    let start = Instant::now();
    motion::start_at(&mut s, id, motion::Kind::Open, start);
    motion::tick_at(&mut s, start + Duration::from_millis(110));
    let report = sankasi_compositor::inspect::report(
        &s,
        &Default::default(),
        sankasi_compositor::inspect::Bounds {
            max_depth: 2,
            max_breadth: 8,
        },
        &mut None,
    );
    assert_eq!(report["motion"]["reduced"], false);
    let sample = report["motion"]["trace"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["window_id"] == id.0 && e["kind"] == "open")
        .unwrap();
    assert_eq!(sample["progress"], 0.5);
    let expected = sankasi_motion::registry().curve("standard").eval(0.5);
    assert!((sample["opacity"].as_f64().unwrap() - expected).abs() < 1e-6);
}

#[test]
fn minimize_restore_use_standard_positions_and_finish_on_the_first_220ms_frame() {
    for kind in [motion::Kind::Minimize, motion::Kind::Restore] {
        for interval in [7, 10, 16] {
            let (mut s, id) = desktop(false);
            s.retained.window_decl.clear();
            let start = Instant::now();
            motion::start_at(&mut s, id, kind, start);
            let m = &s.motion.active[&id];
            assert_eq!(m.plan.duration_ms, 220.0);
            let frame = motion::frame_of(&s.windows[&id]);
            let icon = motion::dock_target(&s);
            let (from, to) = if kind == motion::Kind::Minimize {
                (frame.width as f64, icon.width as f64)
            } else {
                (icon.width as f64, frame.width as f64)
            };
            let mut finished = None;
            for ms in (0..=250).step_by(interval) {
                let v = motion::sample(m, start + Duration::from_millis(ms), frame, icon);
                let e = sankasi_motion::registry()
                    .curve("standard")
                    .eval(ms as f64 / 220.0);
                assert!((v.outline.w - (from + (to - from) * e)).abs() < 1e-6);
                assert_eq!(v.done, ms >= 220);
                if v.done && finished.is_none() {
                    finished = Some(ms);
                }
            }
            let finished = finished.unwrap();
            assert!(finished >= 220 && finished < 220 + interval as u64);
        }
    }
}
