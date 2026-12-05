//! MO5, MO44, MO47: the transition state machine: interrupt, reverse, retarget, and frame timing at 60, 120 and 144 Hz on a
//! simulated clock.

use sankasi_motion::transition::{Animator, FrameClock, Pose, Transition};
use sankasi_motion::{plan, registry, Mode, Preset, Settings};

fn win() -> Pose {
    Pose::new(100.0, 100.0, 800.0, 600.0, 1.0)
}
fn icon() -> Pose {
    Pose::new(500.0, 1000.0, 48.0, 48.0, 0.0)
}
fn open_pose() -> Pose {
    win().scaled(0.975, 12.0).with_alpha(0.0)
}

fn open(now: f64, s: &Settings) -> Transition {
    Transition::new(now, &plan("window.open", s), open_pose(), win(), win())
}

#[test]
fn open_starts_at_the_documents_pose_and_ends_exactly_on_the_layout() {
    let t = open(1000.0, &Settings::default());
    let a = t.sample(1000.0);
    assert!(a.near(&open_pose(), 1e-9));
    assert_eq!((a.alpha, a.w / 800.0), (0.0, 0.975));
    assert!(
        (a.y - (100.0 + 600.0 * 0.0125 + 12.0)).abs() < 1e-9,
        "offset +12 px"
    );
    let z = t.sample(1220.0);
    assert!(z.near(&win(), 1e-9), "{z:?}");
    assert!(t.finished(1220.0) && !t.finished(1219.0));
    assert!(t.sample(99999.0).near(&win(), 1e-9));
}

#[test]
fn open_progress_never_goes_backwards_and_never_overshoots() {
    let t = open(0.0, &Settings::default());
    let mut last = -1.0;
    for i in 0..=220 {
        let a = t.sample(i as f64).alpha;
        assert!(a >= last - 1e-12 && a <= 1.0 + 1e-12, "alpha {a} at {i}");
        last = a;
    }
}

#[test]
fn an_interrupt_starts_from_the_pose_on_screen() {
    let mut a: Animator<u32> = Animator::new();
    let p = plan("window.open", &Settings::default());
    assert!(!a.start(1, 0.0, &p, open_pose(), win(), win()));
    let mid = a.sample(&1, 100.0).unwrap();
    let mp = plan("window.minimize", &Settings::default());
    // minimise 100 ms into the open: the window does not jump to the open's end or start
    let interrupted = a.start(1, 100.0, &mp, win(), icon(), win());
    assert!(interrupted);
    let first = a.sample(&1, 100.0).unwrap();
    assert!(
        first.near(&mid, 1e-9),
        "continuous at the interrupt: {first:?} vs {mid:?}"
    );
    assert!(a.sample(&1, 100.0 + 260.0).unwrap().near(&icon(), 1e-9));
    assert_eq!(a.len(), 1, "one transition per window, no ghost");
}

#[test]
fn reverse_retraces_the_path_in_the_time_it_had_taken() {
    let p = plan("window.minimize", &Settings::default());
    let t = Transition::new(0.0, &p, win(), icon(), win());
    let at = 104.0; // 40 % of 260 ms
    let here = t.sample(at);
    let r = t.reverse(at);
    assert!(r.sample(at).near(&here, 1e-9));
    assert!((r.duration_ms - 104.0).abs() < 1e-9);
    assert!(
        r.sample(at + 104.0).near(&win(), 1e-9),
        "back at the start, exactly"
    );
    // and the path coming back passes the mid point (it is the same curve run to the start)
    assert!(r.finished(at + 104.0));
}

#[test]
fn reverse_halfway_through_a_workspace_switch_leaves_nothing_behind() {
    let s = Settings::default();
    let mut a: Animator<&str> = Animator::new();
    let p = plan("workspace.switch", &s);
    for w in ["a", "b", "c"] {
        a.start(w, 0.0, &p, win(), win().scaled(1.0, 0.0), win());
    }
    for w in ["a", "b", "c"] {
        assert!(a.reverse(&w, 140.0));
    }
    let frames = FrameClock::new(60, 140.0);
    let mut finished = 0;
    for n in 1..60 {
        for (_, _, last) in a.tick(frames.present_ms(n)) {
            if last {
                finished += 1;
            }
        }
    }
    assert_eq!(finished, 3);
    assert!(a.is_empty() && !a.is_animating(), "no ghost windows");
}

#[test]
fn retarget_follows_a_changed_destination_from_where_it_is() {
    let p = plan("window.restore", &Settings::default());
    let t = Transition::new(0.0, &p, icon(), win(), win());
    let moved = Pose::new(300.0, 50.0, 800.0, 600.0, 1.0); // display geometry changed
    let r = t.retarget(100.0, &p, moved, moved);
    assert!(r.sample(100.0).near(&t.sample(100.0), 1e-9));
    assert!(r.sample(100.0 + p.duration_ms).near(&moved, 1e-9));
}

#[test]
fn a_cancel_drops_the_motion_and_reports_where_it_was() {
    let mut a: Animator<u32> = Animator::new();
    let p = plan("window.open", &Settings::default());
    a.start(7, 0.0, &p, open_pose(), win(), win());
    let at = a.cancel(&7, 50.0).unwrap();
    assert!(at.alpha > 0.0 && at.alpha < 1.0);
    assert!(a.is_empty());
    assert!(a.cancel(&7, 60.0).is_none());
}

#[test]
fn a_fade_never_moves_the_layout() {
    // a Minimal preset (battery saver) fades; the OS Reduce Motion switch is instant instead
    let m = Settings { battery_saver: true, ..Settings::default() };
    let t = open(0.0, &m);
    for i in 0..=100 {
        let p = t.sample(i as f64);
        assert!(
            (p.x, p.y, p.w, p.h) == (win().x, win().y, win().w, win().h),
            "geometry moved at {i}"
        );
    }
    assert_eq!(t.sample(0.0).alpha, 0.0);
    assert_eq!(t.sample(90.0).alpha, 1.0);
}

#[test]
fn off_is_the_end_state_at_once_and_a_dismiss_is_never_delayed() {
    let o = Settings {
        preset: Preset::Off,
        ..Settings::default()
    };
    let t = open(10.0, &o);
    assert!(t.finished(10.0));
    assert!(t.sample(10.0).near(&win(), 1e-9));
    // close: Instant removes the window on the very frame of the request
    let c = Transition::new(
        5.0,
        &plan("window.close", &Settings::with_os_reduce(true)),
        win(),
        win().with_alpha(0.0),
        win(),
    );
    assert_eq!(c.mode, Mode::Instant);
    assert!(c.sample(5.0).alpha == 0.0);
}

#[test]
fn minimise_follows_a_curved_path_that_starts_and_ends_on_the_straight_ends() {
    let p = plan("window.minimize", &Settings::default());
    let t = Transition::new(0.0, &p, win(), icon(), win()).with_arc(0.06);
    assert!(t.sample(0.0).near(&win(), 1e-9));
    assert!(t.sample(260.0).near(&icon(), 1e-9));
    let straight = Transition::new(0.0, &p, win(), icon(), win());
    let (a, b) = (t.sample(130.0), straight.sample(130.0));
    assert!(
        (a.x - b.x).abs() + (a.y - b.y).abs() > 1.0,
        "the path bends"
    );
}

// ---- frame timing (MO44) ----------------------------------------------------------------------------------------

/// Sample a transition at every presented frame of a simulated display, from the first frame the input is seen on.
fn frames(hz: u32, t: &Transition, extra: u32) -> Vec<(f64, Pose)> {
    let clk = FrameClock::new(hz, t.start_ms);
    (0..clk.frames_for(t.duration_ms) + extra)
        .map(|n| (clk.present_ms(n), t.sample(clk.present_ms(n))))
        .collect()
}

#[test]
fn the_same_curve_at_60_120_and_144_hz() {
    let t = open(0.0, &Settings::default());
    for hz in [60u32, 120, 144] {
        let f = frames(hz, &t, 2);
        // the last frame lands exactly on the layout, the first starts at the open pose
        assert!(
            f.first().unwrap().1.near(&open_pose(), 1e-9),
            "{hz} Hz first"
        );
        assert!(f.last().unwrap().1.near(&win(), 1e-9), "{hz} Hz last");
        // every frame equals the closed form at its own time: nothing depends on the frame rate
        for (ms, p) in &f {
            assert!(p.near(&t.sample(*ms), 1e-12));
        }
        // alpha only rises
        assert!(
            f.windows(2).all(|w| w[1].1.alpha >= w[0].1.alpha - 1e-12),
            "{hz} Hz monotonic"
        );
    }
}

#[test]
fn frame_count_and_step_size_scale_with_the_refresh_rate() {
    let t = open(0.0, &Settings::default());
    let mut max_step = vec![];
    for hz in [60u32, 120, 144] {
        let f = frames(hz, &t, 0);
        let expect = (220.0f64 / (1000.0 / hz as f64)).ceil() as usize + 1;
        assert_eq!(f.len(), expect, "{hz} Hz frame count");
        max_step.push(
            f.windows(2)
                .map(|w| (w[1].1.alpha - w[0].1.alpha).abs())
                .fold(0.0, f64::max),
        );
    }
    assert!(
        max_step[0] > max_step[1] && max_step[1] > max_step[2],
        "smaller steps at higher rates: {max_step:?}"
    );
}

#[test]
fn a_dropped_frame_never_changes_the_end_state() {
    let t = open(0.0, &Settings::default());
    for hz in [60u32, 120, 144] {
        let clk = FrameClock::new(hz, 0.0);
        // skip every third presentation: the late frame shows the pose for its own time
        let shown: Vec<Pose> = (0..clk.frames_for(220.0) + 3)
            .filter(|n| n % 3 != 1)
            .map(|n| t.sample(clk.present_ms(n)))
            .collect();
        assert!(shown.last().unwrap().near(&win(), 1e-9), "{hz} Hz");
    }
}

#[test]
fn every_event_fits_its_frame_budget_arithmetic() {
    // the budget table of p.24 and the 72 % rule behind it
    let r = registry();
    assert_eq!(
        (r.frame_budget(60), r.frame_budget(120), r.frame_budget(144)),
        (12.0, 6.0, 5.0)
    );
    for hz in [60u32, 120, 144] {
        let interval = 1000.0 / hz as f64;
        assert!(r.frame_budget(hz) < interval);
        assert!((r.frame_budget(hz) / interval - 0.72).abs() < 0.01, "{hz}");
    }
    assert!(
        r.frame_budget(90) < 1000.0 / 90.0,
        "an unlisted rate falls back to 72 % of the interval"
    );
    let c = FrameClock::new(144, 0.0);
    assert!((c.interval_ms() - 6.944).abs() < 0.001);
}

#[test]
fn a_new_input_in_the_same_frame_does_not_double_start() {
    let s = Settings::default();
    let mut a: Animator<u32> = Animator::new();
    let p = plan("window.open", &s);
    a.start(1, 0.0, &p, open_pose(), win(), win());
    // twenty windows, repeated focus changes (stress case): one transition per window
    for i in 0..20u32 {
        a.start(
            100 + i,
            0.0,
            &plan("window.focus", &s),
            win().with_alpha(0.9),
            win(),
            win(),
        );
    }
    for k in 0..40 {
        a.start(
            100 + (k % 20),
            10.0 + k as f64,
            &plan("window.focus", &s),
            win().with_alpha(0.9),
            win(),
            win(),
        );
    }
    assert_eq!(a.len(), 21);
    let out = a.tick(500.0);
    assert_eq!(out.len(), 21);
    assert!(out.iter().all(|(_, _, last)| *last));
    assert!(a.is_empty());
}

// ---- MO22: workspace switch -------------------------------------------------------------------------------------

#[test]
fn workspace_switch_travels_12_percent_of_the_viewport() {
    let p = plan("workspace.switch", &Settings::default());
    assert_eq!(p.duration_ms, 220.0, "look-and-feel base token: workspace switch");
    assert_eq!(registry().travel_pct, 12.0);
    // at any viewport width the travel is 12 %
    for vw in [1920.0, 2560.0, 1920.0 * 1.5, 3840.0] {
        let from = Pose::new(0.0, 0.0, vw, 1080.0, 1.0);
        let to = Pose::new(-vw * 0.12, 0.0, vw, 1080.0, 1.0);
        let t = Transition::new(0.0, &p, from, to, from);
        assert!(t.sample(280.0).near(&to, 1e-9), "vw {vw}");
    }
}

#[test]
fn workspace_switch_reverse_halfway_leaves_no_ghost_windows() {
    let s = Settings::default();
    let mut a: Animator<u32> = Animator::new();
    let p = plan("workspace.switch", &s);
    for w in 0..4 {
        a.start(
            w,
            0.0,
            &p,
            win(),
            Pose::new(-win().w * 0.12, 0.0, win().w, win().h, 1.0),
            win(),
        );
    }
    for w in 0..4 {
        assert!(a.reverse(&w, 140.0));
    }
    let c = FrameClock::new(60, 140.0);
    let mut finished = 0;
    for n in 1..80 {
        for (_, _, last) in a.tick(c.present_ms(n)) {
            if last {
                finished += 1;
            }
        }
    }
    assert_eq!(finished, 4);
    assert!(a.is_empty(), "no ghost windows after reverse");
}

#[test]
fn workspace_switch_fractional_scale_and_mixed_dpi() {
    let p = plan("workspace.switch", &Settings::default());
    // fractional scale 1.5x: travel is still 12% of the scaled viewport
    let frac = Pose::new(0.0, 0.0, 1920.0 * 1.5, 1080.0 * 1.5, 1.0);
    let frac_to = Pose::new(-frac.w * 0.12, 0.0, frac.w, frac.h, 1.0);
    let tf = Transition::new(0.0, &p, frac, frac_to, frac);
    assert!(tf.sample(280.0).near(&frac_to, 1e-9));
    // mixed DPI: each monitor travels 12% of its own width
    let dpi_a = Pose::new(0.0, 0.0, 2560.0, 1440.0, 1.0);
    let dpi_b = Pose::new(0.0, 0.0, 1920.0 * 2.0, 1080.0 * 2.0, 1.0);
    let ta = Pose::new(-dpi_a.w * 0.12, 0.0, dpi_a.w, dpi_a.h, 1.0);
    let tb = Pose::new(-dpi_b.w * 0.12, 0.0, dpi_b.w, dpi_b.h, 1.0);
    let tta = Transition::new(0.0, &p, dpi_a, ta, dpi_a);
    let ttb = Transition::new(0.0, &p, dpi_b, tb, dpi_b);
    assert!(tta.sample(280.0).near(&ta, 1e-9));
    assert!(ttb.sample(280.0).near(&tb, 1e-9));
}

#[test]
fn workspace_switch_monitor_removal_retargets_on_screen() {
    let p = plan("workspace.switch", &Settings::default());
    let mut a: Animator<&str> = Animator::new();
    let off_screen = Pose::new(-win().w, 0.0, win().w, win().h, 1.0);
    a.start("ws1", 0.0, &p, win(), off_screen, win());
    // monitor removed at 100 ms: retarget to surviving geometry
    let survive = Pose::new(0.0, 0.0, win().w, win().h, 1.0);
    a.start("ws1", 100.0, &p, win(), survive, survive);
    // after retarget completes the window is on the surviving monitor
    assert!(a
        .sample(&"ws1", 100.0 + 280.0)
        .unwrap()
        .near(&survive, 1e-9));
    // during the retarget the pose never goes further off-screen than the original target
    for ms in (100..=380).step_by(10) {
        let s = a.sample(&"ws1", ms as f64).unwrap();
        assert!(
            s.x >= -win().w && s.alpha >= 0.0,
            "on screen at {ms}: {s:?}"
        );
    }
}

#[test]
fn workspace_switch_frame_timing_at_60_120_144_hz() {
    let p = plan("workspace.switch", &Settings::default());
    let to = Pose::new(-win().w * 0.12, 0.0, win().w, win().h, 1.0);
    let t = Transition::new(0.0, &p, win(), to, win());
    for hz in [60u32, 120, 144] {
        let c = FrameClock::new(hz, 0.0);
        let last = t.sample(c.present_ms(c.frames_for(220.0) - 1));
        assert!(last.near(&to, 1e-9), "{hz} Hz last frame");
    }
}

#[test]
fn workspace_switch_reduced_is_instant_and_a_minimal_preset_fades_100_ms() {
    let r = plan("workspace.switch", &Settings::with_os_reduce(true));
    assert_eq!(r.mode, Mode::Instant, "Reduce motion: every duration is 0 ms (look-and-feel section 9)");
    assert_eq!(r.duration_ms, 0.0);
    let m = plan("workspace.switch", &Settings { battery_saver: true, ..Settings::default() });
    assert_eq!(m.mode, Mode::Fade);
    assert_eq!(m.duration_ms, 100.0);
}

// ---- MO23: overview enter/exit ----------------------------------------------------------------------------------

#[test]
fn overview_enter_scales_from_current_bounds_to_thumbnail() {
    let full = Pose::new(100.0, 100.0, 1600.0, 1200.0, 1.0);
    let thumb = Pose::new(50.0, 50.0, 400.0, 300.0, 1.0).scaled(0.25, 0.0);
    let p = plan("overview.enter", &Settings::default());
    let t = Transition::new(
        0.0,
        &p,
        full,
        thumb,
        Pose::new(50.0, 50.0, 400.0, 300.0, 1.0),
    );
    assert!(t.sample(0.0).near(&full, 1e-9));
    assert!(t.sample(230.0).near(&thumb, 1e-9));
}

#[test]
fn overview_exit_returns_thumbnail_to_full_size() {
    let full = Pose::new(100.0, 100.0, 1600.0, 1200.0, 1.0);
    let thumb = Pose::new(50.0, 50.0, 400.0, 300.0, 1.0).scaled(0.25, 0.0);
    let p = plan("overview.exit", &Settings::default());
    let t = Transition::new(0.0, &p, thumb, full, full);
    assert!(t.sample(0.0).near(&thumb, 1e-9));
    assert!(t.sample(220.0).near(&full, 1e-9));
}

#[test]
fn overview_enter_interrupted_by_exit_is_continuous() {
    let full = Pose::new(100.0, 100.0, 1600.0, 1200.0, 1.0);
    let thumb = Pose::new(50.0, 50.0, 400.0, 300.0, 1.0).scaled(0.25, 0.0);
    let pe = plan("overview.enter", &Settings::default());
    let px = plan("overview.exit", &Settings::default());
    let mut a: Animator<&str> = Animator::new();
    a.start(
        "w1",
        0.0,
        &pe,
        full,
        thumb,
        Pose::new(50.0, 50.0, 400.0, 300.0, 1.0),
    );
    let mid = a.sample(&"w1", 115.0).unwrap();
    a.start("w1", 115.0, &px, thumb, full, full);
    let after = a.sample(&"w1", 115.0).unwrap();
    assert!(after.near(&mid, 1e-9), "continuous: {after:?} vs {mid:?}");
}

#[test]
fn overview_reduced_is_instant_and_a_minimal_preset_crossfades_110_ms_both_ways() {
    let r = Settings::with_os_reduce(true);
    assert_eq!(plan("overview.enter", &r).mode, Mode::Instant);
    assert_eq!(plan("overview.exit", &r).duration_ms, 0.0);
    let m = Settings { battery_saver: true, ..Settings::default() };
    let re = plan("overview.enter", &m);
    let rx = plan("overview.exit", &m);
    assert_eq!(re.mode, Mode::Fade);
    assert_eq!(rx.mode, Mode::Fade);
    assert_eq!(re.duration_ms, 110.0);
    assert_eq!(rx.duration_ms, 110.0);
}

#[test]
fn overview_off_is_instant() {
    let o = Settings {
        preset: Preset::Off,
        ..Settings::default()
    };
    assert!(!plan("overview.enter", &o).animates());
    assert!(!plan("overview.exit", &o).animates());
}

// ---- MO24: move app to workspace and workspace create -----------------------------------------------------------

#[test]
fn move_app_follows_directional_destination() {
    let src = Pose::new(100.0, 100.0, 800.0, 600.0, 1.0);
    let dst = Pose::new(1000.0, 100.0, 800.0, 600.0, 1.0);
    let p = plan("workspace.move_app", &Settings::default());
    let t = Transition::new(0.0, &p, src, dst, dst);
    assert!(t.sample(0.0).near(&src, 1e-9));
    assert!(t.sample(250.0).near(&dst, 1e-9));
}

#[test]
fn move_app_reduced_is_static() {
    let r = plan("workspace.move_app", &Settings::with_os_reduce(true));
    assert_eq!(r.mode, Mode::Static);
}

#[test]
fn move_app_reversed_halfway_returns_to_source() {
    let src = Pose::new(100.0, 100.0, 800.0, 600.0, 1.0);
    let dst = Pose::new(1000.0, 100.0, 800.0, 600.0, 1.0);
    let p = plan("workspace.move_app", &Settings::default());
    let mut a: Animator<&str> = Animator::new();
    a.start("app1", 0.0, &p, src, dst, dst);
    // reverse at exactly half the duration using the Animator's reverse(),
    // which retraces the same curve in the elapsed time
    assert!(a.reverse(&"app1", 125.0));
    let back = a.sample(&"app1", 125.0 + 125.0).unwrap();
    assert!(back.near(&src, 1e-9), "returns to source: {back:?}");
}

#[test]
fn workspace_create_slides_and_fades() {
    let p = plan("workspace.create", &Settings::default());
    let from = Pose::new(200.0, 0.0, 180.0, 120.0, 0.0);
    let to = Pose::new(200.0, 0.0, 180.0, 120.0, 1.0);
    let t = Transition::new(0.0, &p, from, to, to);
    assert_eq!(t.sample(0.0).alpha, 0.0);
    assert!(t.sample(170.0).near(&to, 1e-9));
}

#[test]
fn workspace_create_reduced_is_instant_and_a_minimal_preset_fades_90_ms() {
    let r = plan("workspace.create", &Settings::with_os_reduce(true));
    assert_eq!(r.mode, Mode::Instant);
    assert_eq!(r.duration_ms, 0.0);
    let m = plan("workspace.create", &Settings { battery_saver: true, ..Settings::default() });
    assert_eq!(m.mode, Mode::Fade);
    assert_eq!(m.duration_ms, 90.0);
}

// ---- MO25: multi-monitor handoff --------------------------------------------------------------------------------

#[test]
fn handoff_interpolates_geometry_across_monitor_boundary() {
    let mon_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let mon_b = Pose::new(1920.0, 0.0, 2560.0, 1440.0, 1.0);
    let p = plan("monitor.handoff", &Settings::default());
    let t = Transition::new(0.0, &p, mon_a, mon_b, mon_b);
    assert!(t.sample(0.0).near(&mon_a, 1e-9));
    assert!(t.sample(180.0).near(&mon_b, 1e-9));
    let mid = t.sample(90.0);
    assert!(
        mid.x > mon_a.x && mid.x < mon_b.x,
        "midpoint between monitors: {mid:?}"
    );
    assert!(
        mid.w > mon_a.w && mid.w < mon_b.w,
        "width interpolates: {mid:?}"
    );
}

#[test]
fn handoff_reduced_is_immediate() {
    let r = plan("monitor.handoff", &Settings::with_os_reduce(true));
    assert_eq!(r.mode, Mode::Instant);
}

#[test]
fn handoff_fractional_scale_interpolates_correctly() {
    let frac_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let frac_b = Pose::new(1920.0, 0.0, 1920.0 * 1.5, 1080.0 * 1.5, 1.0);
    let p = plan("monitor.handoff", &Settings::default());
    let t = Transition::new(0.0, &p, frac_a, frac_b, frac_b);
    // the emphasized curve is non-linear, so the midpoint value is not the
    // arithmetic mean; verify the interpolation is bounded and monotonic
    let mut prev_w = frac_a.w;
    for ms in (0..=180).step_by(10) {
        let s = t.sample(ms as f64);
        assert!(
            s.w >= frac_a.w && s.w <= frac_b.w,
            "width bounded at {ms}: {}",
            s.w
        );
        assert!(
            s.w >= prev_w - 1e-9,
            "width monotonic at {ms}: {} < {prev_w}",
            s.w
        );
        prev_w = s.w;
    }
    assert!(t.sample(180.0).near(&frac_b, 1e-9));
}

#[test]
fn handoff_monitor_removal_stays_on_screen() {
    let mon_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let mon_b = Pose::new(1920.0, 0.0, 2560.0, 1440.0, 1.0);
    let p = plan("monitor.handoff", &Settings::default());
    let mut a: Animator<&str> = Animator::new();
    a.start("win1", 0.0, &p, mon_a, mon_b, mon_b);
    let survive = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    a.start("win1", 90.0, &p, mon_b, survive, survive);
    let after = a.sample(&"win1", 90.0).unwrap();
    assert!(after.x >= 0.0 && after.w <= 2560.0, "on screen: {after:?}");
}

#[test]
fn handoff_screen_rotation_completes_at_rotated_geometry() {
    let mon_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let rotated = Pose::new(1920.0, 0.0, 1080.0, 1920.0, 1.0);
    let p = plan("monitor.handoff", &Settings::default());
    let t = Transition::new(0.0, &p, mon_a, rotated, rotated);
    assert!(
        t.sample(180.0).near(&rotated, 1e-9),
        "ends at rotated: {:?}",
        t.sample(180.0)
    );
}

#[test]
fn handoff_frame_timing_at_60_120_144_hz() {
    let mon_a = Pose::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let mon_b = Pose::new(1920.0, 0.0, 2560.0, 1440.0, 1.0);
    let p = plan("monitor.handoff", &Settings::default());
    let t = Transition::new(0.0, &p, mon_a, mon_b, mon_b);
    for hz in [60u32, 120, 144] {
        let c = FrameClock::new(hz, 0.0);
        let last = t.sample(c.present_ms(c.frames_for(180.0) - 1));
        assert!(last.near(&mon_b, 1e-9), "{hz} Hz last frame");
    }
}

// ---- Pose::lerp ----

#[test]
fn pose_lerp_interpolates_all_fields_linearly() {
    let a = Pose::new(0.0, 0.0, 100.0, 200.0, 0.0);
    let b = Pose::new(10.0, 20.0, 300.0, 400.0, 1.0);
    let mid = Pose::lerp(a, b, 0.5);
    assert!((mid.x - 5.0).abs() < 1e-9);
    assert!((mid.y - 10.0).abs() < 1e-9);
    assert!((mid.w - 200.0).abs() < 1e-9);
    assert!((mid.h - 300.0).abs() < 1e-9);
    assert!((mid.alpha - 0.5).abs() < 1e-9);
    // Endpoints: p=0 gives a, p=1 gives b.
    assert!(Pose::lerp(a, b, 0.0).near(&a, 1e-9));
    assert!(Pose::lerp(a, b, 1.0).near(&b, 1e-9));
}

// ---- Pose::centre ----

#[test]
fn pose_centre_returns_geometric_centre() {
    let p = Pose::new(10.0, 20.0, 100.0, 200.0, 1.0);
    let (cx, cy) = p.centre();
    assert!((cx - 60.0).abs() < 1e-9);
    assert!((cy - 120.0).abs() < 1e-9);
}

// ---- Transition::end_pose ----

#[test]
fn transition_end_pose_is_stable_for_fade_and_to_for_full() {
    let s = Settings::default();
    let from = Pose::new(0.0, 0.0, 100.0, 100.0, 0.0);
    let to = Pose::new(10.0, 10.0, 200.0, 200.0, 1.0);
    let stable = Pose::new(5.0, 5.0, 150.0, 150.0, 1.0);
    // Full mode: end_pose is `to`.
    let full_plan = plan("window.open", &s);
    let ft = Transition::new(0.0, &full_plan, from, to, stable);
    assert!(ft.end_pose().near(&to, 1e-9));
    // Fade mode: end_pose is stable with to's alpha.
    let fade_plan = plan(
        "window.open",
        &Settings {
            preset: Preset::Minimal,
            ..Settings::default()
        },
    );
    let fdt = Transition::new(0.0, &fade_plan, from, to, stable);
    let ep = fdt.end_pose();
    assert!((ep.x - stable.x).abs() < 1e-9);
    assert!((ep.y - stable.y).abs() < 1e-9);
    assert!((ep.alpha - to.alpha).abs() < 1e-9);
}

// ---- TransitionMap::get ----

#[test]
fn transition_map_get_returns_none_for_missing_key_and_some_for_present() {
    let mut map = Animator::<String>::new();
    assert!(map.get(&"missing".to_string()).is_none());
    let s = Settings::default();
    let from = Pose::new(0.0, 0.0, 100.0, 100.0, 1.0);
    let to = Pose::new(10.0, 10.0, 200.0, 200.0, 1.0);
    map.start(
        "present".to_string(),
        0.0,
        &plan("window.open", &s),
        from,
        to,
        to,
    );
    assert!(map.get(&"present".to_string()).is_some());
    assert!(map.get(&"other".to_string()).is_none());
}

// ---- BL641: minimize/restore animation curve verification --------------------------

/// BL641: minimize animation produces ≥10 distinct frames at 60 Hz over its
/// 220 ms duration, verifying the animation is sampled finely enough for
/// smooth visual output.
#[test]
fn bl641_minimize_produces_at_least_10_distinct_frames() {
    let p = plan("window.minimize", &Settings::default());
    let t = Transition::new(0.0, &p, win(), icon(), win()).with_arc(0.06);
    // At 60 Hz, 220 ms yields ~13 frames. Sample every 16 ms and count
    // distinct poses (position or alpha changed from previous sample).
    let mut distinct = 0u32;
    let mut prev = t.sample(0.0);
    for ms in (16..=220).step_by(16) {
        let cur = t.sample(ms as f64);
        if !cur.near(&prev, 1e-9) {
            distinct += 1;
        }
        prev = cur;
    }
    assert!(
        distinct >= 10,
        "BL641: minimize must produce ≥10 distinct frames over 220 ms, found {}",
        distinct
    );
}

/// BL641: restore animation produces ≥10 distinct frames at 60 Hz over its
/// 220 ms duration.
#[test]
fn bl641_restore_produces_at_least_10_distinct_frames() {
    let p = plan("window.restore", &Settings::default());
    let t = Transition::new(0.0, &p, icon(), win(), win()).with_arc(0.06);
    let mut distinct = 0u32;
    let mut prev = t.sample(0.0);
    for ms in (16..=220).step_by(16) {
        let cur = t.sample(ms as f64);
        if !cur.near(&prev, 1e-9) {
            distinct += 1;
        }
        prev = cur;
    }
    assert!(
        distinct >= 10,
        "BL641: restore must produce ≥10 distinct frames over 220 ms, found {}",
        distinct
    );
}

/// BL641: minimize is skipped (instant) when Reduce Motion is enabled.
#[test]
fn bl641_minimize_skipped_when_reduce_motion_enabled() {
    let reduced = Settings::with_os_reduce(true);
    let p = plan("window.minimize", &reduced);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL641: minimize duration must be 0 ms when Reduce Motion is on"
    );
    let t = Transition::new(0.0, &p, win(), icon(), win());
    assert!(
        t.finished(0.0),
        "BL641: minimize must be finished immediately when reduced"
    );
}

/// BL641: restore is skipped (instant) when Reduce Motion is enabled.
#[test]
fn bl641_restore_skipped_when_reduce_motion_enabled() {
    let reduced = Settings::with_os_reduce(true);
    let p = plan("window.restore", &reduced);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL641: restore duration must be 0 ms when Reduce Motion is on"
    );
    let t = Transition::new(0.0, &p, icon(), win(), win());
    assert!(
        t.finished(0.0),
        "BL641: restore must be finished immediately when reduced"
    );
}

// ---- BL643: press and close feedback animations — 80 ms ease-in ----------------------

/// BL643: window.close transition completes within 80 ms ±10 ms, matching the
/// motion token specification for press/close feedback animations.
#[test]
fn bl643_window_close_duration_within_tolerance() {
    let p = plan("window.close", &Settings::default());
    assert!(
        (p.duration_ms - 80.0).abs() <= 10.0,
        "BL643: window.close must be 80 ms ±10 ms, found {} ms",
        p.duration_ms
    );
}

/// BL643: window.close uses an ease-in curve (crisp_exit bezier) where early
/// frames change slowly and late frames accelerate — the opposite of ease-out.
/// We verify this by checking that the first third of the animation covers
/// less distance than the last third.
#[test]
fn bl643_window_close_uses_ease_in_curve() {
    let p = plan("window.close", &Settings::default());
    let t = Transition::new(0.0, &p, win(), win().with_alpha(0.0), win());
    // Sample at 1/3 and 2/3 of the duration.
    let third = p.duration_ms / 3.0;
    let two_thirds = 2.0 * third;
    let start = t.sample(0.0);
    let at_third = t.sample(third);
    let at_two_thirds = t.sample(two_thirds);
    let end = t.sample(p.duration_ms);
    // Distance covered in first third vs last third (using alpha as proxy).
    let first_third_progress = (at_third.alpha - start.alpha).abs();
    let last_third_progress = (end.alpha - at_two_thirds.alpha).abs();
    assert!(
        last_third_progress > first_third_progress,
        "BL643: close must use ease-in (last third progress {} > first third {})",
        last_third_progress,
        first_third_progress
    );
}

/// BL643: window.close is instant when Reduce Motion is enabled.
#[test]
fn bl643_window_close_skipped_when_reduce_motion_enabled() {
    let reduced = Settings::with_os_reduce(true);
    let p = plan("window.close", &reduced);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL643: window.close must be instant (0 ms) when Reduce Motion is on"
    );
}

/// BL643: dock.press transition completes within its token duration (120 ms),
/// verifying press feedback timing is consistent across shell surfaces.
#[test]
fn bl643_dock_press_duration_matches_token() {
    let p = plan("dock.press", &Settings::default());
    assert!(
        (p.duration_ms - 120.0).abs() <= 10.0,
        "BL643: dock.press must be ~120 ms, found {} ms",
        p.duration_ms
    );
}
