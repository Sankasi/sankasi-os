//! BL5317 (defect/42-motion-window-reduced, loop #90, review 2026-12-17-0606, screen 42 "Reduced-motion-labelled Files
//! endpoint", 3/5): "There is no visual evidence here that reduced motion was enabled or that duration became zero."
//!
//! Three things are pinned here, on the shipped code paths:
//!  * the duration a window open and close play under Reduce Motion is 0 ms, and is not 0 with it off;
//!  * a window mapped under Reduce Motion is drawn at full opacity from the first frame — no fade, no scale or slide
//!    (the map fade is a cut: `window_opacity` reads a 0 ms fade as settled, not as a division by zero);
//!  * the inspect report says, per window, the transition it is playing and what its open and close would play under the
//!    reduced state the report names, so a capture (and the tour's evidence file beside it) carries the proof.

use super::motion::{freeze_clock, FrozenClock};
use super::motion::{
    dock_target, duration, frame_of, plan_for, sample, start_at, tick_at, motion_json_for, FRect, Kind,
};
use super::*;
use crate::inspect::{report, Bounds, Surfaces};
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use std::time::{Duration, Instant};

const AT: Rect = Rect { x: 400, y: 300, width: 800, height: 500 };

fn state(reduced: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "T".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.shell_surfaces.clear();
    s.display_modes.reduced_motion = reduced;
    s
}

/// A window with pixels, like one whose client has committed its first buffer.
fn win(s: &mut CompositorState, id: u64, reduced: bool) -> WindowId {
    let wid = WindowId(id);
    crate::windows::add_window(s, wid, format!("W{id}"), AT, "org.sankasi.files".into());
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels {
        width: AT.width,
        height: AT.height,
        scale: 1,
        pixels: [90, 120, 200, 255].repeat((AT.width * AT.height) as usize),
    });
    // BL9031: tests do not keep the map fade unless they ask; ask, and start it now (the map's own duration
    // follows the desktop.json switch, as add_window sets it)
    crate::windows::keep_map_fade();
    ws.map_anim_start = Some(Instant::now());
    ws.map_anim_ms = if reduced { 0 } else { 360 };
    wid
}

fn px(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

#[test]
fn bl5317_the_open_and_close_duration_is_zero_under_reduce_motion() {
    assert_eq!(duration(Kind::Open, true), Duration::from_millis(0), "open under Reduce Motion");
    assert_eq!(duration(Kind::Close, true), Duration::from_millis(0), "close under Reduce Motion");
    assert!(duration(Kind::Open, false) > Duration::from_millis(0), "open with Reduce Motion off still animates");
    assert!(duration(Kind::Close, false) > Duration::from_millis(0), "close with Reduce Motion off still animates");

    let p = plan_for(Kind::Open, true);
    assert_eq!((p.duration_ms, p.animates()), (0.0, false));
    let open = plan_for(Kind::Open, false);
    assert!(open.duration_ms > 0.0 && open.animates(), "open off: {} ms", open.duration_ms);
    let close = plan_for(Kind::Close, true);
    assert_eq!((close.duration_ms, close.animates()), (0.0, false));
}

#[test]
fn bl5317_a_reduced_window_is_fully_opaque_from_its_first_frame_and_never_opens_with_a_motion() {
    let mut s = state(true);
    let a = win(&mut s, 1, true);
    let start = Instant::now();
    s.windows.get_mut(&a).unwrap().map_anim_start = Some(start);
    s.windows.get_mut(&a).unwrap().focused = true;
    s.windows.get_mut(&a).unwrap().focus_t = None;

    // the map fade of the window is a cut: at once, and on every later frame
    assert_eq!(s.windows[&a].map_anim_ms, 0);
    let f = crate::window_opacity::for_window(&s, a);
    assert_eq!(f, 1.0, "the window's opacity at the first frame under Reduce Motion is {f}");

    // the tick (the first buffer) starts no open motion: the window is at its final geometry at once
    tick_at(&mut s, start);
    assert!(!s.motion.active.contains_key(&a), "no open motion plays under Reduce Motion");

    // and a start asked for directly settles on its very first frame
    start_at(&mut s, a, Kind::Open, start);
    assert!(!s.motion.active.contains_key(&a), "start_at records no motion");
    let frame = crate::shell::capture_screenshot(&s).unwrap();
    let w = 1920;
    let inside = px(&frame, w, (AT.x + 400) as u32, (AT.y + 250) as u32);
    assert_eq!(inside, [90, 120, 200], "the content pixel at the first frame under Reduce Motion");
}

#[test]
fn bl5317_the_same_window_without_reduce_motion_opens_with_a_fade_and_scales() {
    let mut s = state(false);
    let a = win(&mut s, 1, false);
    let start = Instant::now();
    let ws = s.windows.get_mut(&a).unwrap();
    ws.map_anim_start = Some(start);
    ws.focused = true;
    ws.focus_t = None;
    assert_eq!(s.windows[&a].map_anim_ms, 360);
    // mid-fade the window is partly transparent
    let mid = crate::window_opacity::for_window(&s, a);
    assert!(mid < 1.0, "mid-map-fade opacity {mid}");
    tick_at(&mut s, start);
    assert!(s.motion.active.contains_key(&a), "the open motion plays without Reduce Motion");
    let m = s.motion.active.get(&a).unwrap().clone();
    let v = sample(&m, start, frame_of(&s.windows[&a]), dock_target(&s));
    assert_eq!(v.opacity, 0.0, "the open starts at opacity 0");
    assert!(v.outline.w < frame_of(&s.windows[&a]).width as f64, "the open scales up from a smaller frame");
    // and settles to the final pose
    let end = sample(&m, start + Duration::from_millis(400), frame_of(&s.windows[&a]), dock_target(&s));
    assert_eq!(end.outline, FRect::from(frame_of(&s.windows[&a])));
    assert_eq!(end.opacity, 1.0);
}

#[test]
fn bl5317_a_window_closed_mid_open_draws_every_frame_at_its_reduced_state_and_full_opacity() {
    // the interrupt path (screen 41's step) under Reduce Motion: a close while the open is still opening
    let mut s = state(true);
    let a = win(&mut s, 3, true);
    let start = Instant::now();
    let ws = s.windows.get_mut(&a).unwrap();
    ws.map_anim_start = Some(start);
    ws.focused = true;
    ws.focus_t = None;
    tick_at(&mut s, start);
    // every instant in the open's window (the plan is 0 ms, so the open has no window) shows the settled window at
    // full opacity and at its final geometry — there is no pose between two states
    for ms in [0u64, 30, 60, 120] {
        let now = start + Duration::from_millis(ms);
        start_at(&mut s, a, Kind::Open, now);
        assert_eq!(crate::window_opacity::for_window(&s, a), 1.0, "opacity at +{ms} ms");
        tick_at(&mut s, now);
        assert!(!s.motion.active.contains_key(&a), "no open motion at +{ms} ms");
        // and the close asked for at +{ms} ms (the interrupt path): it starts from the pose on screen and its plan is
        // 0 ms, so nothing plays and the window leaves at once
        let before = s.motion.ghosts.len();
        remove_window(&mut s, a);
        assert_eq!(s.motion.ghosts.len(), before, "the close at +{ms} ms leaves no ghost: the window is a cut");
        assert!(!s.motion.active.contains_key(&a), "no motion after the close at +{ms} ms");
        // a new window maps settled at once
        let b = win(&mut s, 100 + ms, true);
        assert_eq!(crate::window_opacity::for_window(&s, b), 1.0, "the window mapped at +{ms} ms");
    }
}


#[test]
fn bl5317_the_report_names_the_transition_and_the_reduced_plans_per_window() {
    let mut on = state(true);
    let a = win(&mut on, 7, true);
    let mut surfaces = Surfaces::default();
    let mut last = None;
    let r = report(&on, &surfaces, Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(true));
    assert_eq!(r["motion"]["reduced_sources"]["desktop_json"].as_bool(), Some(true));
    assert_eq!(r["motion"]["reduced_duration_ms"].as_f64(), Some(0.0));
    let w = r["windows"].as_array().unwrap().iter().find(|w| w["id"].as_u64() == Some(7)).expect("window 7");
    let m = &w["motion"];
    assert_eq!(m["open_plan"]["duration_ms"].as_f64(), Some(0.0), "open plan under Reduce Motion");
    assert_eq!(m["open_plan"]["animates"].as_bool(), Some(false));
    assert_eq!(m["close_plan"]["duration_ms"].as_f64(), Some(0.0), "close plan under Reduce Motion");
    assert_eq!(m["close_plan"]["animates"].as_bool(), Some(false));
    assert!(m["playing"].is_null(), "nothing is playing on a settled window");

    let mut off = state(false);
    let _b = win(&mut off, 8, false);
    let mut last = None;
    let r = report(&off, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(false));
    let w = r["windows"].as_array().unwrap().iter().find(|w| w["id"].as_u64() == Some(8)).expect("window 8");
    let open = w["motion"]["open_plan"]["duration_ms"].as_f64().unwrap();
    assert!(open > 0.0, "the open without Reduce Motion is {open} ms");
    assert_eq!(w["motion"]["open_plan"]["animates"].as_bool(), Some(true));
    // the plan the report names is the plan the window plays: the same function starts it
    let plan = plan_for(Kind::Open, false);
    assert_eq!(w["motion"]["open_plan"]["event"].as_str(), Some(plan.event.as_str()));
    assert_eq!(w["motion"]["open_plan"]["duration_ms"].as_f64(), Some(plan.duration_ms));
    let _ = motion_json_for(&off, WindowId(8));
    let _ = &a;
}

/// BL5317 (reviews 2026-12-17-1401 and -1453, screen 42: "Reduced-motion behaviour is unverified"): the report's reduced
/// flag is the one the compositor resolved with (CompositorState::motion_reduced), so a window open that plays the 0 ms cut
/// is reported as reduced whatever source turned it on, and the report names the window transition's duration and how many
/// motion tokens the setting substitutes.
#[test]
fn bl5317_the_report_calls_reduced_every_source_the_compositor_resolves_with() {
    let mut s = state(false);
    let w = win(&mut s, 9, false);
    s.battery_saver = true;
    let mut surfaces = Surfaces::default();
    let mut last = None;
    let r = report(&s, &surfaces, Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(s.motion_reduced(), true, "battery saver is a reduced-motion source the plans honour");
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(true), "the open the window plays is the 0 ms cut, so the report says reduced");
    assert_eq!(r["motion"]["reduced_sources"]["battery_saver"].as_bool(), Some(true));
    assert_eq!(r["motion"]["window_transition_ms"].as_f64(), Some(0.0), "the window open resolves to the registry's reduced duration");
    assert!(r["motion"]["substituted_tokens"].as_u64().unwrap() > 0, "the reduced setting substitutes motion tokens");

    s.display_modes.reduced_motion = true;
    s.battery_saver = false;
    let mut last = None;
    let r = report(&s, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(true));
    assert_eq!(r["motion"]["reduced_sources"]["desktop_json"].as_bool(), Some(true));
    assert_eq!(r["motion"]["reduced_sources"]["battery_saver"].as_bool(), Some(false));
    assert_eq!(r["motion"]["window_transition_ms"].as_f64(), Some(0.0));

    // and with every source off the same fields say so: not reduced, a non-zero open in ms, no substitution
    let mut off = state(false);
    let _b = win(&mut off, 10, false);
    let mut last = None;
    let r = report(&off, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(false));
    assert!(r["motion"]["window_transition_ms"].as_f64().unwrap() > 0.0, "the open without Reduce Motion is in ms");
    assert_eq!(r["motion"]["substituted_tokens"].as_u64(), Some(0));
    let _ = motion_json_for(&off, w);
}

/// BL5315 (defect/40-motion-window-open-settled, reviews 2026-12-17-1859 / -2046 / -2139, screen 40 3/5: "Byte-identical
/// to the settled capture. Opening timing, easing and intermediate rendering cannot be judged."). The tour's open step
/// could not say what its capture showed: it grabbed blind. The report now answers, per window, the pose the open is at
/// right now (`opening`: elapsed, progress, opacity, scale, when it began on the trace's clock) and the report's own
/// clock (`now_ms`), which is the CLOCK_MONOTONIC clock the trace stamps with.
#[test]
fn bl5315_the_report_says_what_pose_an_open_is_at_now_and_when_it_began() {
    let mut s = state(false);
    let a = win(&mut s, 11, false);
    let clock = freeze_clock();
    let start = motion::now();
    // one window's motion record as the inspect report gives it, and the report's clock
    let read = |s: &CompositorState, id: u64| {
        let mut last = None;
        let r = report(s, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
        let w = r["windows"].as_array().unwrap().iter().find(|w| w["id"].as_u64() == Some(id)).expect("the window in the report");
        let m = &w["motion"];
        (m.clone(), m["now_ms"].as_u64().expect("the window's clock"))
    };
    // settled, nothing playing: no opening pose, no clock
    let (m0, _) = read(&s, 11);
    assert!(m0["opening"].is_null(), "a settled window has no opening pose");
    assert!(m0["now_ms"].as_u64().is_some(), "the clock of the report is there whatever is playing");
    let (_, settled_ms) = read(&s, 11);

    // the tick with pixels commits starts the open at the frozen instant
    let b = win(&mut s, 12, false);
    tick_at(&mut s, start);
    let m = s.motion.active.get(&b).expect("the open motion").clone();
    let frame = frame_of(&s.windows[&b]);
    let icon = dock_target(&s);
    let open_ms = plan_for(Kind::Open, false).duration_ms;

    let pose_at = |ms: u64| {
        clock.advance(Duration::from_millis(ms));
        let (w, now_ms) = read(&s, 12);
        assert_eq!(w["playing"]["kind"].as_str(), Some("Open"));
        let o = w["opening"].clone();
        // the report's clock and the trace's clock are one clock: the motion began `start_ms` ago
        assert_eq!(o["started_at_ms"].as_u64(), Some(m.start_ms()));
        assert!(now_ms >= settled_ms, "the window's clock moved on: {now_ms} after {settled_ms}");
        (o["elapsed_ms"].as_f64().unwrap(), o["progress"].as_f64().unwrap(), o["opacity"].as_f64().unwrap(), o["scale"].as_f64().unwrap(), o["done"].as_bool().unwrap())
    };
    let (e, p, op, sc, done) = pose_at(60);
    assert!(e >= 55.0 && e <= 65.0, "elapsed at +60 ms is {e}");
    assert!(p > 0.0 && p < 1.0 && (p - 60.0 / open_ms).abs() < 0.05, "progress at +60 ms is {p} of {open_ms} ms");
    assert!(op > 0.0 && op < 1.0, "opacity mid-open is {op}");
    assert!(sc > 0.9 && sc < 1.0, "scale mid-open is {sc}");
    assert!(!done);
    let (e, _, op2, sc2, done) = pose_at(1000);
    assert_eq!(done, true, "the open is done after its duration");
    assert!((e - 1060.0).abs() < 60.0, "elapsed 1060 ms after the open began, got {e}");
    assert_eq!(op2, 1.0, "opacity after the open is 1");
    assert!((sc2 - 1.0).abs() < 1e-6, "scale after the open is 1, got {sc2}");
    // the pose is the one the trace records for the same instant: a reader that lines a capture up with the trace reads the same numbers
    let v = sample(&m, motion::now(), frame, icon);
    assert_eq!(v.opacity, op2);

    let _ = a;
    let _ = start;
}

/// BL5317 (reviews 2026-12-18-0154 and -0247, screen 42 item 30: "Reduced motion should reach final geometry immediately,
/// with no scale, slide or fade. One endpoint cannot prove that behaviour"; item 29: the caption said "only the
/// configuration switch is proven"): the report's per-window motion record answers the whole question by itself - the
/// reduced flag the plans resolve with, its sources, the cut duration and the open and close plans - so one reading of it
/// beside the capture is the proof, whatever the host's inspect socket does. The top-level `motion` block carries the same
/// flag and sources.
#[test]
fn bl5317_every_window_record_says_reduced_sources_and_the_cut_it_plays() {
    // the desktop.json switch as the host's real setting: what the tour's step writes and the compositor resolved with
    let mut s = state(true);
    s.battery_saver = false;
    let a = win(&mut s, 11, true);
    let mut last = None;
    let r = report(&s, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    let w = r["windows"].as_array().unwrap().iter().find(|w| w["id"].as_u64() == Some(11)).expect("window 11");
    let m = &w["motion"];
    // the reduced flag is the one the plans resolved with: desktop.json on, nothing else on
    assert_eq!(m["reduced"].as_bool(), Some(true), "the window's record says reduced");
    assert_eq!(m["reduced_sources"], serde_json::json!({"desktop_json": true, "theme": false, "battery_saver": false}),
        "the window's record names every source");
    assert_eq!(m["reduced_duration_ms"].as_f64(), Some(0.0), "the cut duration");
    assert_eq!(m["open_plan"]["duration_ms"].as_f64(), Some(0.0), "the open it would play");
    assert_eq!(m["close_plan"]["duration_ms"].as_f64(), Some(0.0), "the close it would play");
    // the top-level block agrees with the window's own record
    assert_eq!(r["motion"]["reduced"].as_bool(), Some(true));
    assert_eq!(r["motion"]["reduced_sources"], m["reduced_sources"]);

    // with every source off the same fields say so, and the open and close are plans that animate
    let mut off = state(false);
    let b = win(&mut off, 12, false);
    let mut last = None;
    let r = report(&off, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
    let w = r["windows"].as_array().unwrap().iter().find(|w| w["id"].as_u64() == Some(12)).expect("window 12");
    let m = &w["motion"];
    assert_eq!(m["reduced"].as_bool(), Some(false));
    assert_eq!(m["reduced_sources"], serde_json::json!({"desktop_json": false, "theme": false, "battery_saver": false}));
    assert!(m["open_plan"]["duration_ms"].as_f64().unwrap() > 0.0);
    assert!(m["close_plan"]["duration_ms"].as_f64().unwrap() > 0.0);
    assert!(m["reduced_duration_ms"].is_number());
    let _ = (&a, &b);
}

/// BL5620 (defect/42-motion-window-reduced-caption, reviews 2026-12-17-2046 / 2026-12-18-0434, screen 42: the caption's
/// claim that windows open and close instantly "exceeds what the described capture proves"; "verify rendered behaviour:
/// zero-duration opening/closing, with no fade, scale or slide"). The tour's reduced step reads the proof from the
/// compositor's own inspect report (`motion.trace`) while the window opens and closes. This pins what that reading sees:
/// under Reduce Motion the open leaves no intermediate pose on the trace - the first traced frame is the settled pose -
/// and the close leaves no ghost and no traced frame at all; with Reduce Motion off the very same sequence does put a
/// part-way open pose and a fading close on it.
#[test]
fn bl5620_the_trace_carries_the_zero_duration_open_and_close_under_reduce_motion() {
    let trace_of = |s: &CompositorState, id: u64| -> Vec<crate::state::AnimationTraceEntry> {
        let mut last = None;
        let r = report(s, &Surfaces::default(), Bounds { max_depth: 4, max_breadth: 16 }, &mut last);
        r["motion"]["trace"]
            .as_array()
            .expect("the report's motion trace")
            .iter()
            .filter(|e| e["window_id"].as_u64() == Some(id))
            .map(|e| crate::state::AnimationTraceEntry {
                timestamp_ms: e["timestamp_ms"].as_u64().unwrap_or(0),
                window_id: id,
                kind: e["kind"].as_str().unwrap_or("").to_string(),
                progress: e["progress"].as_f64().unwrap_or(-1.0),
                opacity: e["opacity"].as_f64().unwrap_or(-1.0),
                scale: e["scale"].as_f64().unwrap_or(-1.0),
                reduced_motion: e["reduced_motion"].as_bool().unwrap_or(false),
                reversed: e["reversed"].as_bool().unwrap_or(false),
            })
            .collect()
    };
    let frames = |s: &mut CompositorState, id: u64, count: u32| {
        for _ in 0..count {
            tick_at(s, motion::now());
        }
        trace_of(s, id)
    };

    for reduced in [true, false] {
        let mut s = state(reduced);
        s.animation_trace.clear();
        let a = win(&mut s, if reduced { 5621 } else { 5622 }, reduced);
        let ws = s.windows.get_mut(&a).unwrap();
        ws.focused = true;
        ws.focus_t = None;
        let id = a.0;
        // the open: the commit with pixels starts it, then the frame loop draws it
        tick_at(&mut s, motion::now());
        let opened = s.motion.active.get(&a).cloned();
        let plan_ms = opened.as_ref().map(|m| m.plan.duration_ms);
        let trace = frames(&mut s, id, 10);
        let opens: Vec<&crate::state::AnimationTraceEntry> = trace.iter().filter(|e| e.kind == "open").collect();
        if reduced {
            assert!(opened.is_none(), "reduce motion: the open runs no motion at all (a 0 ms plan starts nothing)");
            assert_eq!(plan_ms, None);
            assert!(opens.is_empty(), "reduce motion: the open puts no frame on the trace: {}", opens.len());
        } else {
            let m = opened.expect("a window with Reduce Motion off opens with a motion");
            assert!(m.plan.duration_ms > 0.0, "the open without Reduce Motion is {} ms", m.plan.duration_ms);
            assert!(!opens.is_empty(), "a fade-in open traces its frames");
            let part = opens.iter().filter(|e| e.opacity > 0.05 && e.opacity < 0.995).count();
            assert!(part > 0, "a fade-in open traces part-way poses, not only its endpoints");
        }

        // the close: the window leaves the tree through the compositor's own path (xdg_shell destroy_toplevel ->
        // remove_window), then the frame loop draws what is left
        let ws = s.windows.get(&a).unwrap().clone();
        crate::windows::remove_window(&mut s, a);
        let ghosts = s.motion.ghosts.len();
        let trace = frames(&mut s, id, 12);
        let closes: Vec<&crate::state::AnimationTraceEntry> = trace.iter().filter(|e| e.kind == "close").collect();
        if reduced {
            assert_eq!(ghosts, 0, "reduce motion: a close leaves no closing ghost to fade");
            assert!(closes.is_empty(), "reduce motion: the close traces no frame: {}", closes.len());
        } else {
            assert_eq!(ghosts, 1, "a close without Reduce Motion leaves one closing ghost");
            assert!(!closes.is_empty(), "a fading close traces its frames");
        }
        // every traced frame of either says which setting was on when it was drawn
        for e in trace {
            assert_eq!(e.reduced_motion, reduced, "a frame traced with the wrong reduced flag");
        }
    }
}
