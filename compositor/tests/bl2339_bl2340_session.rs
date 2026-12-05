//! BL2339 and BL2340, in process on the compositor's own state (the harness of bl2154_overview_motion and wn1_animation_timing): a
//! newly mapped window's entrance over the window.open plan with focus and the earlier window untouched, and the overview's filter
//! keeping order and identity of what remains.
use sankasi_compositor::shell::overview;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows::{self, motion};
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    let mut st = CompositorState::new(OutputConfig { name: "BL2339".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    st.display_modes.reduced_motion = false;
    st
}

#[test]
fn bl2339_a_new_window_enters_over_360_ms_takes_focus_at_once_and_leaves_the_earlier_window_alone() {
    let mut st = state();
    windows::add_window(&mut st, WindowId(1), "First".into(), Rect { x: 100, y: 100, width: 700, height: 500 }, "com.test.one".into());
    windows::set_focus(&mut st, Some(WindowId(1)));
    st.motion.active.clear();
    st.motion.ghosts.clear();
    let first_frame = st.windows[&WindowId(1)].geometry;

    // the second window maps the way the compositor maps a client: it takes focus, then its entrance starts (windows/mod.rs add_window_for_map)
    windows::add_window(&mut st, WindowId(2), "Second".into(), Rect { x: 300, y: 200, width: 640, height: 420 }, "com.test.two".into());
    windows::set_focus(&mut st, Some(WindowId(2)));
    assert_eq!(st.focused_window, Some(WindowId(2)), "keys go to the new window on its first frame");
    st.motion.active.clear();
    let t0 = Instant::now();
    motion::start(&mut st, WindowId(2), motion::Kind::Open);
    let entry = st.motion.active.get(&WindowId(2)).expect("the entrance is running").clone();
    assert_eq!(st.focused_window, Some(WindowId(2)), "the entrance does not take the focus away or wait for it");
    // the entrance is the geometry.standard spring: it settles in that token's settling time (the plan's 360 ms is only its nominal
    // length, replaced by the spring's own)
    let settle = sankasi_motion::spring::SpringToken::named("geometry.standard").unwrap().spring().settling_time() * 1000.0;
    assert!((entry.plan.duration_ms - settle).abs() < 1.0, "the entrance settles as geometry.standard ({settle:.0} ms), got {}", entry.plan.duration_ms);
    // until the client has committed a first frame (no pixels yet) the frame loop starts no entrance clock of its own: nothing of the
    // window is drawn blank ahead of its content
    assert!(st.windows[&WindowId(2)].client_pixels.is_none());
    let mut quiet = state();
    windows::add_window(&mut quiet, WindowId(9), "Quiet".into(), Rect { x: 0, y: 0, width: 300, height: 200 }, "com.test.q".into());
    quiet.motion.active.clear();
    motion::tick_at(&mut quiet, t0);
    assert!(!quiet.motion.seen.contains(&WindowId(9)), "no entrance is clocked before the first commit");

    // the earlier window is neither animated nor moved nor hidden by the newcomer
    assert!(!st.motion.active.contains_key(&WindowId(1)));
    assert_eq!(st.windows[&WindowId(1)].geometry, first_frame);
    assert!(!st.windows[&WindowId(1)].minimized);

    // frame by frame at 60 Hz the entrance rises monotonically with no step bigger than the curve allows, and ends at the geometry
    let dest = st.windows[&WindowId(2)].geometry;
    let (mut last, mut worst_step) = (-1.0f64, 0.0f64);
    let mut done_at = None;
    for i in 0..=30u64 {
        let at = t0 + Duration::from_micros(i * 16_667);
        let v = motion::sample(&entry, at, dest, dest);
        assert!(v.opacity >= last - 1e-4, "frame {i}: opacity went down ({} after {last})", v.opacity);
        if last >= 0.0 {
            worst_step = worst_step.max(v.opacity - last);
        }
        last = v.opacity;
        if v.done && done_at.is_none() {
            done_at = Some(i as f64 * 16.667);
        }
    }
    assert!(worst_step < 0.25f64, "no jump: the largest per-frame rise is {worst_step}");
    let done = done_at.expect("the entrance ends");
    assert!(done >= settle - 17.0 && done <= 360.0, "ends once the spring has settled ({settle:.0} ms) and inside the 360 ms the review allows, ended at {done:.0}");
    let end = motion::sample(&entry, t0 + Duration::from_millis(400), dest, dest);
    assert!(end.done && (end.opacity - 1.0).abs() < 1e-4);
}

#[test]
fn bl2340_the_overview_filter_keeps_identity_and_relative_order_and_never_reshuffles_between_frames() {
    let mut st = state();
    let titles = ["Alpha notes", "Beta mail", "Alpha terminal", "Beta files", "Alpha browser", "Beta music"];
    for (i, t) in titles.iter().enumerate() {
        windows::add_window(&mut st, WindowId(i as u64 + 1), t.to_string(), Rect { x: 40 * i as i32, y: 60 * i as i32, width: 600, height: 400 }, format!("com.test.w{i}"));
    }
    st.motion.active.clear();
    overview::open(&mut st);
    let ids = |st: &CompositorState| overview::layout_now(st).expect("a layout").thumbs.iter().map(|t| t.id).collect::<Vec<_>>();
    let rects = |st: &CompositorState| overview::layout_now(st).unwrap().thumbs.iter().map(|t| (t.id, t.rect)).collect::<Vec<_>>();
    let before = ids(&st);
    assert_eq!(before.len(), 6);

    // type a filter one character at a time: each result is the earlier one with some thumbnails taken out, in the same order
    let mut prev = before.clone();
    for ch in "alpha".chars() {
        overview::key(&mut st, 0, &ch.to_string(), false);
        let now = ids(&st);
        let mut it = prev.iter();
        assert!(now.iter().all(|id| it.any(|p| p == id)), "'{ch}': {now:?} is not {prev:?} with some taken out, in order");
        // the frames after a keystroke are one layout: the same cells every time
        let frame = rects(&st);
        for _ in 0..5 {
            assert_eq!(rects(&st), frame, "no reshuffle between frames after '{ch}'");
        }
        prev = now;
    }
    let after = ids(&st);
    assert_eq!(after.len(), 3, "three windows match");
    assert!(after.iter().all(|id| [WindowId(1), WindowId(3), WindowId(5)].contains(id)), "the three Alpha windows: {after:?}");
    // identity: every window is still the same surface, filtered or not
    assert_eq!(st.windows.len(), 6);
    for i in 1..=6u64 {
        assert_eq!(st.windows[&WindowId(i)].title, titles[i as usize - 1]);
    }
    // the cells of what remains are those a fresh layout of that query gives (no stale state), and erasing the filter brings all six back in the first order
    let fresh = overview::layout(&st, "alpha", 1920, 1080, windows::top_reserve_of(&st.shell_surfaces, 1080));
    assert_eq!(fresh.thumbs.iter().map(|t| (t.id, t.rect)).collect::<Vec<_>>(), rects(&st));
    for _ in 0..5 {
        overview::key(&mut st, 14, "", false);
    }
    assert_eq!(ids(&st), before, "clearing the filter restores every thumbnail in its first place");
}
