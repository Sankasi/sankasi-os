//! MO19 (snap preview + settle), MO20 (split divider), MO21 (tab grouping + app tabs):
//! token conformance, interrupt/reverse continuity, reduced motion, and frame timing at
//! 60, 120 and 144 Hz on a simulated clock.

use sankasi_motion::transition::{Animator, FrameClock, Pose, Transition};
use sankasi_motion::{plan, registry, Mode, Preset, Reduced, Settings};

fn bal() -> Settings {
    Settings::default()
}
fn red() -> Settings {
    Settings::with_os_reduce(true)
}
fn off() -> Settings {
    Settings {
        preset: Preset::Off,
        ..Settings::default()
    }
}

fn tile() -> Pose {
    Pose::new(0.0, 0.0, 960.0, 1080.0, 1.0)
}
fn preview() -> Pose {
    Pose::new(80.0, 80.0, 800.0, 920.0, 0.7)
}
fn split_left() -> Pose {
    Pose::new(0.0, 0.0, 960.0, 1080.0, 1.0)
}
fn split_right() -> Pose {
    Pose::new(960.0, 0.0, 960.0, 1080.0, 1.0)
}
fn tab_indicator_from() -> Pose {
    Pose::new(100.0, 0.0, 80.0, 3.0, 1.0)
}
fn tab_indicator_to() -> Pose {
    Pose::new(200.0, 0.0, 80.0, 3.0, 1.0)
}

// ---- MO19: snap preview (125 ms) and settle (220 ms, BL1275) ----------------------------------------

#[test]
fn mo19_snap_preview_is_140_ms_standard_curve() {
    // BL9042: 140 ms (fast) since BL1367 (look-and-feel section 9); was 125 (MO19)
    let p = plan("window.snap_preview", &bal());
    assert_eq!(p.duration_ms, 140.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("window.snap_preview").unwrap();
    assert_eq!(e.class, "standard");
    assert!(e.spatial);
}

#[test]
fn mo19_snap_settle_is_400_ms_standard_curve() {
    // BL9042: 400 ms since BL5322 (defect/44-snap-preview-settled); was 220 (MO19)
    let p = plan("window.snap", &bal());
    assert_eq!(p.duration_ms, 400.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("window.snap").unwrap();
    assert_eq!(e.class, "standard");
    assert!(e.spatial);
}

#[test]
fn mo19_snap_preview_reduced_is_instant() {
    let p = plan("window.snap_preview", &red());
    assert_eq!(p.mode, Mode::Instant);
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo19_snap_settle_reduced_is_instant() {
    let p = plan("window.snap", &red());
    assert_eq!(p.mode, Mode::Instant);
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo19_snap_preview_off_is_instant() {
    let p = plan("window.snap_preview", &off());
    assert!(!p.animates());
}

#[test]
fn mo19_snap_preview_interrupt_starts_from_pose_on_screen() {
    let mut a: Animator<&str> = Animator::new();
    let pp = plan("window.snap_preview", &bal());
    a.start("snap", 0.0, &pp, preview(), tile(), tile());
    let mid = a.sample(&"snap", 60.0).unwrap();
    let sp = plan("window.snap", &bal());
    let interrupted = a.start("snap", 60.0, &sp, tile(), tile(), tile());
    assert!(interrupted);
    let first = a.sample(&"snap", 60.0).unwrap();
    assert!(
        first.near(&mid, 1e-9),
        "continuous at interrupt: {first:?} vs {mid:?}"
    );
}

#[test]
fn mo19_snap_settle_reverse_retraces_path() {
    let p = plan("window.snap", &bal());
    let t = Transition::new(0.0, &p, preview(), tile(), tile());
    let at = 100.0;
    let here = t.sample(at);
    let r = t.reverse(at);
    assert!(r.sample(at).near(&here, 1e-9));
    assert!((r.duration_ms - at).abs() < 1e-9);
    assert!(r.sample(at + at).near(&preview(), 1e-9));
}

#[test]
fn mo19_snap_preview_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("window.snap_preview", &bal());
        let t = Transition::new(0.0, &p, preview(), tile(), tile());
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "snap_preview finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "snap_preview not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}

#[test]
fn mo19_snap_settle_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("window.snap", &bal());
        let t = Transition::new(0.0, &p, preview(), tile(), tile());
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "snap settled by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "snap not settled one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}

// ---- MO20: split-screen divider (0 ms tracking) ----------------------------------------------

#[test]
fn mo20_divider_is_0_ms_linear() {
    let p = plan("window.divider", &bal());
    assert_eq!(p.duration_ms, 0.0);
    assert_eq!(p.mode, Mode::Instant);
    let e = registry().event("window.divider").unwrap();
    assert_eq!(e.class, "none");
}

#[test]
fn mo20_divider_identical_under_reduce_motion() {
    let pb = plan("window.divider", &bal());
    let pr = plan("window.divider", &red());
    assert_eq!(pb.duration_ms, pr.duration_ms);
    assert_eq!(pb.mode, pr.mode);
    let e = registry().event("window.divider").unwrap();
    assert!(matches!(e.reduced, Reduced::Instant));
}

#[test]
fn mo20_divider_off_is_instant() {
    let p = plan("window.divider", &off());
    assert!(!p.animates());
}

#[test]
fn mo20_divider_content_follows_pointer_no_lag() {
    let p = plan("window.divider", &bal());
    let t = Transition::new(1000.0, &p, split_left(), split_right(), split_right());
    assert!(t.finished(1000.0));
    assert!(t.sample(1000.0).near(&split_right(), 1e-9));
}

#[test]
fn mo20_divider_animator_never_holds_a_transition() {
    let mut a: Animator<&str> = Animator::new();
    let p = plan("window.divider", &bal());
    a.start("div", 0.0, &p, split_left(), split_right(), split_right());
    let poses = a.tick(0.0);
    assert_eq!(poses.len(), 1);
    assert!(poses[0].2, "reported as finished on first tick");
    assert!(a.is_empty(), "no lingering transition for a 0 ms event");
}

// ---- MO21: tab grouping indicator slide (140 ms) and app tabs (125 ms) ----------------------

#[test]
fn mo21_tab_group_is_140_ms_standard_curve() {
    let p = plan("window.tab_group", &bal());
    assert_eq!(p.duration_ms, 140.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("window.tab_group").unwrap();
    assert_eq!(e.class, "standard");
}

#[test]
fn mo21_app_tabs_is_125_ms_standard_curve() {
    let p = plan("tabs.internal", &bal());
    assert_eq!(p.duration_ms, 125.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("tabs.internal").unwrap();
    assert_eq!(e.class, "standard");
}

#[test]
fn mo21_tab_group_reduced_is_instant() {
    let p = plan("window.tab_group", &red());
    assert_eq!(p.mode, Mode::Instant, "Reduce motion: every duration is 0 ms (look-and-feel section 9)");
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo21_app_tabs_reduced_is_instant() {
    let p = plan("tabs.internal", &red());
    assert_eq!(p.mode, Mode::Instant, "Reduce motion: every duration is 0 ms (look-and-feel section 9)");
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo21_tab_group_off_is_instant() {
    let p = plan("window.tab_group", &off());
    assert!(!p.animates());
}

#[test]
fn mo21_tab_indicator_slide_interrupt_continuity() {
    let mut a: Animator<&str> = Animator::new();
    let p = plan("window.tab_group", &bal());
    a.start(
        "tab",
        0.0,
        &p,
        tab_indicator_from(),
        tab_indicator_to(),
        tab_indicator_to(),
    );
    let mid = a.sample(&"tab", 70.0).unwrap();
    let new_to = Pose::new(300.0, 0.0, 80.0, 3.0, 1.0);
    let interrupted = a.start("tab", 70.0, &p, tab_indicator_to(), new_to, new_to);
    assert!(interrupted);
    let first = a.sample(&"tab", 70.0).unwrap();
    assert!(
        first.near(&mid, 1e-9),
        "continuous at interrupt: {first:?} vs {mid:?}"
    );
}

#[test]
fn mo21_tab_indicator_reverse_retraces() {
    let p = plan("tabs.internal", &bal());
    let t = Transition::new(
        0.0,
        &p,
        tab_indicator_from(),
        tab_indicator_to(),
        tab_indicator_to(),
    );
    let at = 60.0;
    let here = t.sample(at);
    let r = t.reverse(at);
    assert!(r.sample(at).near(&here, 1e-9));
    assert!((r.duration_ms - at).abs() < 1e-9);
    assert!(r.sample(at + at).near(&tab_indicator_from(), 1e-9));
}

#[test]
fn mo21_tab_group_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("window.tab_group", &bal());
        let t = Transition::new(
            0.0,
            &p,
            tab_indicator_from(),
            tab_indicator_to(),
            tab_indicator_to(),
        );
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "tab_group finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "tab_group not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}

#[test]
fn mo21_app_tabs_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("tabs.internal", &bal());
        let t = Transition::new(
            0.0,
            &p,
            tab_indicator_from(),
            tab_indicator_to(),
            tab_indicator_to(),
        );
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "app_tabs finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "app_tabs not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}
