//! MO26 (menus): context menu origin-anchored scale 0.985→1 plus alpha 115 ms;
//! dropdown / select / popover alpha plus 5 px downward reveal 130 ms; tooltip
//! fade only 90 ms with a sensible open delay. Token conformance, interrupt /
//! reverse continuity, reduced motion / Off, and frame timing at 60, 120 and
//! 144 Hz on a simulated clock.

use sankasi_motion::transition::{Animator, FrameClock, Pose, Transition};
use sankasi_motion::{plan, registry, Mode, Preset, Settings};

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

fn menu_closed() -> Pose {
    Pose::new(100.0, 100.0, 200.0, 300.0, 0.985)
}
fn menu_open() -> Pose {
    Pose::new(100.0, 100.0, 200.0, 300.0, 1.0)
}
fn dropdown_closed() -> Pose {
    Pose::new(100.0, 100.0, 200.0, 300.0, 1.0)
}
fn dropdown_open() -> Pose {
    Pose::new(100.0, 105.0, 200.0, 300.0, 1.0)
}
fn tooltip_hidden() -> Pose {
    Pose::new(200.0, 200.0, 120.0, 40.0, 1.0)
}
fn tooltip_visible() -> Pose {
    Pose::new(200.0, 200.0, 120.0, 40.0, 1.0)
}

// ---- token conformance -----------------------------------------------------------------------

#[test]
fn mo26_context_menu_is_115_ms_standard_with_from_scale_0_985() {
    let p = plan("menu.context", &bal());
    assert_eq!(p.duration_ms, 115.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("menu.context").unwrap();
    assert_eq!(e.class, "standard");
    assert_eq!(e.num("from_scale"), Some(0.985));
}

#[test]
fn mo26_dropdown_is_130_ms_standard_with_5px_dy() {
    let p = plan("menu.dropdown", &bal());
    assert_eq!(p.duration_ms, 130.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("menu.dropdown").unwrap();
    assert_eq!(e.class, "standard");
    assert_eq!(e.num("from_dy_px"), Some(5.0));
}

#[test]
fn mo26_tooltip_is_90_ms_ease_out_with_open_delay() {
    let p = plan("tooltip", &bal());
    assert_eq!(p.duration_ms, 90.0);
    assert_eq!(p.mode, Mode::Full);
    let e = registry().event("tooltip").unwrap();
    assert_eq!(e.class, "ease-out");
    assert_eq!(e.num("open_delay_ms"), Some(400.0));
}

// ---- reduced motion / Off --------------------------------------------------------------------

#[test]
fn mo26_context_menu_reduced_is_instant() {
    let p = plan("menu.context", &red());
    assert_eq!(p.mode, Mode::Instant);
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo26_dropdown_reduced_is_instant() {
    let p = plan("menu.dropdown", &red());
    assert_eq!(p.mode, Mode::Instant, "Reduce motion: every duration is 0 ms (look-and-feel section 9)");
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo26_tooltip_reduced_is_instant() {
    let p = plan("tooltip", &red());
    assert_eq!(p.mode, Mode::Instant, "Reduce motion: every duration is 0 ms (look-and-feel section 9)");
    assert_eq!(p.duration_ms, 0.0);
}

#[test]
fn mo26_all_off_are_instant() {
    for name in ["menu.context", "menu.dropdown", "tooltip"] {
        let p = plan(name, &off());
        assert!(!p.animates(), "{name} Off must not animate");
    }
}

// ---- interrupt / reverse ---------------------------------------------------------------------

#[test]
fn mo26_context_menu_interrupt_starts_from_pose_on_screen() {
    let mut a: Animator<&str> = Animator::new();
    let pp = plan("menu.context", &bal());
    a.start("ctx", 0.0, &pp, menu_closed(), menu_open(), menu_open());
    let mid = a.sample(&"ctx", 50.0).unwrap();
    // retarget to close while opening
    let cp = plan("menu.context", &bal());
    let interrupted = a.start("ctx", 50.0, &cp, menu_open(), menu_closed(), menu_closed());
    assert!(interrupted);
    let first = a.sample(&"ctx", 50.0).unwrap();
    assert!(
        first.near(&mid, 1e-9),
        "continuous at interrupt: {first:?} vs {mid:?}"
    );
}

#[test]
fn mo26_dropdown_reverse_retraces_path() {
    let p = plan("menu.dropdown", &bal());
    let t = Transition::new(0.0, &p, dropdown_closed(), dropdown_open(), dropdown_open());
    let at = 60.0;
    let here = t.sample(at);
    let r = t.reverse(at);
    assert!(r.sample(at).near(&here, 1e-9));
    assert!((r.duration_ms - at).abs() < 1e-9);
    assert!(r.sample(at + at).near(&dropdown_closed(), 1e-9));
}

#[test]
fn mo26_tooltip_interrupt_starts_from_current_alpha() {
    let mut a: Animator<&str> = Animator::new();
    let pp = plan("tooltip", &bal());
    a.start(
        "tip",
        0.0,
        &pp,
        tooltip_hidden(),
        tooltip_visible(),
        tooltip_visible(),
    );
    let mid = a.sample(&"tip", 40.0).unwrap();
    let hp = plan("tooltip", &bal());
    let interrupted = a.start(
        "tip",
        40.0,
        &hp,
        tooltip_visible(),
        tooltip_hidden(),
        tooltip_hidden(),
    );
    assert!(interrupted);
    let first = a.sample(&"tip", 40.0).unwrap();
    assert!(
        first.near(&mid, 1e-9),
        "continuous at interrupt: {first:?} vs {mid:?}"
    );
}

// ---- frame timing at 60 / 120 / 144 Hz -------------------------------------------------------

#[test]
fn mo26_context_menu_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("menu.context", &bal());
        let t = Transition::new(0.0, &p, menu_closed(), menu_open(), menu_open());
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "context menu finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "context menu not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}

#[test]
fn mo26_dropdown_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("menu.dropdown", &bal());
        let t = Transition::new(0.0, &p, dropdown_closed(), dropdown_open(), dropdown_open());
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "dropdown finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "dropdown not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}

#[test]
fn mo26_tooltip_frame_timing_60_120_144() {
    for hz in [60u32, 120, 144] {
        let clock = FrameClock::new(hz, 0.0);
        let p = plan("tooltip", &bal());
        let t = Transition::new(
            0.0,
            &p,
            tooltip_hidden(),
            tooltip_visible(),
            tooltip_visible(),
        );
        let frames = clock.frames_for(p.duration_ms);
        let last = clock.present_ms(frames - 1);
        assert!(
            t.finished(last),
            "tooltip finished by frame {frames} at {hz} Hz ({last} ms)"
        );
        if frames > 1 {
            let prev = clock.present_ms(frames - 2);
            assert!(
                !t.finished(prev),
                "tooltip not finished one frame early at {hz} Hz ({prev} ms)"
            );
        }
    }
}
