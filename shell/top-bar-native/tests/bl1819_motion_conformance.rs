//! BL1819: motion conformance, sampled frame by frame instead of judged from stills. The popover reveal / dismiss, the hover fade, Show
//! Desktop and the window entrance are each sampled at 60, 120 and 144 Hz through the same production samplers the bar and the
//! compositor draw with: reveal 140 ms, dismiss 80 ms, hover 140 ms; window entrance and Show Desktop on the geometry.standard spring
//! (docs/design/fluid.md section 12.3, BL1640, approved by the owner: it supersedes the old 360 / 220 ms figures), each settling at
//! the spring token's computed settle time from crates/motion, entrance from 0.96 to 1, no overshoot anywhere; and the same run with reduced motion settles each in one frame. `run(false)` and `run(true)` are the two
//! passes the row asks for.
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows::{self, motion as wm};
use sankasi_top_bar_native::motion::{self, popover_frame_kind, HighlightTransition};
use std::time::{Duration, Instant};

/// Computed settle time of the `geometry.standard` spring (document and utility windows: entrance and Show Desktop), from crates/motion,
/// plus a check that it never overshoots.
fn standard_spring_settle_ms() -> f64 {
    use sankasi_motion::{fluid, spring::SpringState, spring::SETTLE_BAND};
    let r = fluid::resolve("geometry.standard", fluid::Property::Position, &fluid::Settings::default()).unwrap();
    let fluid::Motion::Spring(sp) = r.motion else { panic!("geometry.standard is a spring") };
    for i in 0..=400 {
        let v = sp.value_at(SpringState::at_rest(0.0), 1.0, i as f64 * 0.002);
        assert!(v <= 1.0 + 1e-6 && v >= -1e-6, "geometry.standard does not overshoot (document and utility windows): {v} at {} ms", i * 2);
    }
    sp.settling_time_from(SpringState::at_rest(0.0), 1.0, SETTLE_BAND) * 1000.0
}

const RATES: [f64; 3] = [60.0, 120.0, 144.0];

fn state(reduced: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1819".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    s.display_modes.reduced_motion = reduced;
    s
}

/// The frame times of one animation at `hz`: 0, 1/hz, ... until one frame past `ms`.
fn frames(ms: f64, hz: f64) -> impl Iterator<Item = f64> {
    (0..=((ms * hz / 1000.0).ceil() as usize + 1)).map(move |i| i as f64 * 1000.0 / hz)
}

fn settle_ms_of(m: &wm::Motion) -> f64 {
    m.plan.duration_ms
}

fn run(reduced: bool) {
    // popovers (every top-bar popover and the launcher share the shell.popover plan; the control-centre flag does not change it)
    for cc in [false, true] {
        for hz in RATES {
            let frame_ms = 1000.0 / hz;
            let open = |t: f64| popover_frame_kind(cc, true, t, reduced);
            let close = |t: f64| popover_frame_kind(cc, false, t, reduced);
            let mut last = -1.0f32;
            for t in frames(140.0, hz) {
                let f = open(t);
                assert!((0.0..=1.0).contains(&f.opacity) && (-4.0..=0.0).contains(&f.dy_px), "reveal never overshoots at {hz} Hz t={t}: {f:?}");
                assert!(f.opacity >= last - 1e-6, "reveal opacity is monotone");
                last = f.opacity;
            }
            // the motion's own "done" flag: the eased curve is flat for its last frames, so a value threshold would read early
            let done_at = |f: &dyn Fn(f64) -> motion::PopoverFrame, ms: f64| frames(ms * 2.0, hz).find(|&t| f(t).done).unwrap_or(f64::INFINITY);
            let reveal = done_at(&open, 140.0);
            let dismiss = done_at(&close, 80.0);
            if reduced {
                assert!(open(0.0).done && open(0.0).opacity == 1.0 && open(0.0).dy_px == 0.0, "reduced reveal settles in one frame ({hz} Hz)");
                assert!(close(0.0).done && close(0.0).opacity == 0.0, "reduced dismiss settles in one frame ({hz} Hz)");
                assert!(reveal <= frame_ms && dismiss <= frame_ms);
            } else {
                assert!(!open(0.0).done && open(0.0).opacity < 0.2, "reveal starts near transparent");
                assert!(reveal >= 140.0 - frame_ms && reveal <= 140.0 + frame_ms, "reveal takes 140 ms at {hz} Hz (settled at {reveal})");
                assert!(dismiss >= 80.0 - frame_ms && dismiss <= 80.0 + frame_ms, "dismiss takes 80 ms at {hz} Hz (settled at {dismiss})");
                let mut last = 2.0f32;
                for t in frames(80.0, hz) {
                    let f = close(t);
                    assert!((0.0..=1.0).contains(&f.opacity) && f.opacity <= last + 1e-6, "dismiss fades monotonically without overshoot");
                    last = f.opacity;
                }
            }
        }
    }

    // hover fade: 140 ms in and out through the production HighlightTransition
    for hz in RATES {
        let frame_ms = 1000.0 / hz;
        let t0 = Instant::now();
        let mut tr = HighlightTransition::settled(false, t0);
        tr.retarget(true, t0, reduced);
        let at = |tr: &HighlightTransition, ms: f64| tr.value(t0 + Duration::from_micros((ms * 1000.0) as u64), reduced);
        let hover = frames(280.0, hz).find(|&t| !tr.active(t0 + Duration::from_micros((t * 1000.0) as u64), reduced)).unwrap_or(f64::INFINITY);
        for t in frames(140.0, hz) {
            assert!((0.0..=1.0).contains(&at(&tr, t)), "hover never overshoots");
        }
        if reduced {
            assert!(hover <= frame_ms, "reduced hover settles in one frame ({hz} Hz)");
        } else {
            assert!(hover >= 140.0 - frame_ms && hover <= 140.0 + frame_ms, "hover takes 140 ms at {hz} Hz (settled at {hover})");
        }
    }

    // Show Desktop (minimise) 220 ms, and the window entrance 360 ms from 0.96 to 1, from the compositor's own sampler
    for hz in RATES {
        let frame_ms = 1000.0 / hz;
        let settle_ms = standard_spring_settle_ms();
        let rect = Rect { x: 200, y: 160, width: 600, height: 400 };
        let icon = Rect { x: 40, y: 1040, width: 48, height: 48 };

        let mut st = state(reduced);
        let wid = WindowId(1);
        windows::add_window(&mut st, wid, "App".into(), rect, "com.test.app".into());
        let t0 = Instant::now();
        wm::start_at(&mut st, wid, wm::Kind::Open, t0);
        match st.motion.active.get(&wid) {
            None => assert!(reduced, "a window entrance runs when motion is allowed"),
            Some(m) if reduced => {
                // reduced motion keeps at most the registry's short fade (the reduced fade, 120 ms): no scale, settled at once
                assert!(settle_ms_of(m) <= 130.0, "the reduced entrance is a short fade: {} ms", settle_ms_of(m));
                for t in frames(120.0, hz) {
                    let v = wm::sample(m, t0 + Duration::from_micros((t * 1000.0) as u64), rect, icon);
                    assert!((v.outline.w / rect.width as f64 - 1.0).abs() < 1e-3, "reduced entrance does not scale ({hz} Hz, t={t})");
                }
            }
            Some(m) => {
                let mut done_at = f64::INFINITY;
                let mut last_opacity = -1.0f64;
                for t in frames(settle_ms + 60.0, hz) {
                    let v = wm::sample(m, t0 + Duration::from_micros((t * 1000.0) as u64), rect, icon);
                    // the scale of the entering window is its outline over its settled frame
                    let k = v.outline.w / rect.width as f64;
                    assert!((0.96 - 1e-3..=1.0 + 1e-3).contains(&k), "entrance scale stays 0.96..1 with no overshoot: {k} at {t} ms ({hz} Hz)");
                    assert!(v.opacity >= last_opacity - 1e-9 && v.opacity <= 1.0 + 1e-9, "entrance opacity rises without overshoot");
                    last_opacity = v.opacity;
                    if t == 0.0 {
                        assert!((k - 0.96).abs() < 0.01, "the entrance starts at 0.96 (got {k})");
                    }
                    if v.done && done_at.is_infinite() {
                        done_at = t;
                    }
                }
                                // BL1640 runs the entrance on the geometry.standard spring (fluid.md 12.3): the sampler agrees with the plan it declares
                assert!(done_at <= settle_ms + frame_ms * 2.0 && done_at >= settle_ms * 0.9, "entrance settles at its spring plan {} ms ({hz} Hz, done at {done_at})", settle_ms);
            }
        }

        let mut st = state(reduced);
        windows::add_window(&mut st, wid, "App".into(), rect, "com.test.app".into());
        wm::start_at(&mut st, wid, wm::Kind::Minimize, t0);
        match st.motion.active.get(&wid) {
            None => assert!(reduced, "Show Desktop animates when motion is allowed"),
            Some(m) if reduced => {
                // reduced motion: only the short fade, no travel, done within it
                assert!(settle_ms_of(m) <= 130.0, "the reduced Show Desktop is a short fade: {} ms", settle_ms_of(m));
                let end = wm::sample(m, t0 + Duration::from_millis(200), rect, icon);
                assert!(end.done, "settled by 200 ms ({hz} Hz)");
            }
            Some(m) => {
                let mut done_at = f64::INFINITY;
                for t in frames(280.0, hz) {
                    let v = wm::sample(m, t0 + Duration::from_micros((t * 1000.0) as u64), rect, icon);
                    assert!(v.opacity <= 1.0 + 1e-9 && v.opacity >= -1e-9, "Show Desktop opacity stays in range");
                    if v.done && done_at.is_infinite() {
                        done_at = t;
                    }
                }
                assert!(done_at <= settle_ms + frame_ms * 2.0 && done_at >= settle_ms * 0.9, "Show Desktop settles at its spring plan {} ms ({hz} Hz, done at {done_at})", settle_ms);
            }
        }
    }
    // the bar's own minimise/restore progress is the same 220 ms and one frame when reduced
    assert_eq!(motion::minimize_restore_progress(0, reduced) == 1.0, reduced);
    assert_eq!(motion::minimize_restore_progress(220, false), 1.0);
}

#[test]
fn bl1819_motion_conformance_normal() {
    run(false);
}

#[test]
fn bl1819_motion_conformance_reduced() {
    run(true);
}
