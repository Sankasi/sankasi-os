use super::*;

#[test]
fn bl1236_snapping_reversals_keep_the_displayed_snapshot_pose() {
    let mut s = state(1.0);
    let id = window(&mut s, 1236, AT, [80, 140, 180]);
    let t = Instant::now();
    let from = frame_of(&s.windows[&id]);
    s.windows.get_mut(&id).unwrap().geometry.x = 0;
    start_at(&mut s, id, Kind::Snap(from), t);
    let mut clock = t;
    for (dt, x) in [(35, 900), (22, 0), (16, 900), (19, 0)] {
        clock += Duration::from_millis(dt);
        let old_target = frame_of(&s.windows[&id]);
        let before = sample(&s.motion.active[&id], clock, old_target, dock_target(&s));
        assert!(
            !before.bands.is_empty(),
            "sample the real captured window snapshot"
        );
        s.windows.get_mut(&id).unwrap().geometry.x = x;
        start_at(&mut s, id, Kind::Snap(old_target), clock);
        let after = sample(
            &s.motion.active[&id],
            clock,
            frame_of(&s.windows[&id]),
            dock_target(&s),
        );
        for (a, b) in [
            (before.outline.x, after.outline.x),
            (before.outline.y, after.outline.y),
            (before.outline.w, after.outline.w),
            (before.outline.h, after.outline.h),
        ] {
            assert!((a - b).abs() < 1e-5, "reversing a snap jumped: {a} -> {b}");
        }
    }
    s.display_modes.reduced_motion = true;
    tick_at(&mut s, clock);
    assert!(
        !s.motion.active.values().any(|m| m.plan.mode != sankasi_motion::Mode::Fade),
        "live Reduce motion removes every spatial snapshot immediately (a cross-fade may remain)"
    );
}

#[test]
fn bl1236_focus_uses_standard_easing_and_rapid_reversals_remain_continuous() {
    let _clock = freeze_clock();
    let mut s = state(1.0);
    let a = window(&mut s, 1236, AT, [80, 140, 180]);
    let b = window(&mut s, 1237, Rect { x: 1250, ..AT }, [100, 120, 140]);
    s.focused_window = None;
    for w in s.windows.values_mut() {
        w.focused = false;
        w.focus_t = None;
    }
    crate::windows::set_focus(&mut s, Some(a));
    _clock.advance(Duration::from_millis(70));
    assert!(
        (shadow_focus_mix(&s.windows[&a]) - standard(0.5)).abs() < 1e-5,
        "focus must use the shell standard curve"
    );
    for target in [b, a, b, a] {
        _clock.advance(Duration::from_millis(12));
        let before = [
            shadow_focus_mix(&s.windows[&a]),
            shadow_focus_mix(&s.windows[&b]),
        ];
        crate::windows::set_focus(&mut s, Some(target));
        let after = [
            shadow_focus_mix(&s.windows[&a]),
            shadow_focus_mix(&s.windows[&b]),
        ];
        for i in 0..2 {
            assert!((before[i] - after[i]).abs() < 1e-5);
        }
    }
    s.display_modes.reduced_motion = true;
    crate::windows::set_focus(&mut s, Some(b));
    assert_eq!(shadow_focus_mix(&s.windows[&a]), 0.0);
    assert_eq!(shadow_focus_mix(&s.windows[&b]), 1.0);
    assert!(s.windows.values().all(|w| w.focus_t.is_none()));
}
