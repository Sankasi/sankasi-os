use sankasi_top_bar_native::motion::{
    popover_duration_kind, popover_frame_kind, HighlightTransition,
};
use std::time::{Duration, Instant};

#[test]
fn bl1236_all_popovers_use_140ms_standard_easing_without_overshoot() {
    for cc in [false, true] {
        // BL3029: the notification centre opens with the slow token (360 ms), every other popover with the fast one (140 ms)
        assert_eq!(popover_duration_kind(cc, true, false), if cc { 360.0 } else { 140.0 });
        assert_eq!(popover_duration_kind(cc, false, false), 80.0);
        for hz in [60., 120., 144.] {
            let mut last = 0.;
            for i in 0..=(140. * hz / 1000.) as usize + 1 {
                let f = popover_frame_kind(cc, true, i as f64 * 1000. / hz, false);
                assert!((0. ..=1.).contains(&f.opacity) && (-4. ..=0.).contains(&f.dy_px));
                assert!(f.opacity >= last);
                last = f.opacity;
            }
        }
        let mid = popover_frame_kind(cc, true, 70., false);
        assert!(
            mid.opacity > 0.5,
            "standard ease decelerates, rather than moving linearly"
        );
        let closing = popover_frame_kind(cc, false, 40., false);
        assert!(
            (closing.opacity as f64 - (1.0 - sankasi_top_bar_native::motion::standard_ease(0.5)))
                .abs()
                < 1e-5
        );
        let end = popover_frame_kind(cc, true, 140., false);
        assert_eq!((end.opacity, end.dy_px, end.done), (1., 0., true));
    }
}

#[test]
fn bl1236_highlight_reversals_preserve_the_displayed_value_and_reduced_motion_settles() {
    let t = Instant::now();
    let mut h = HighlightTransition::settled(false, t);
    h.retarget(true, t, false);
    for (ms, target) in [(24, false), (39, true), (55, false), (68, true)] {
        let now = t + Duration::from_millis(ms);
        let before = h.value(now, false);
        h.retarget(target, now, false);
        assert!((h.value(now, false) - before).abs() < 1e-9);
    }
    h.retarget(true, t + Duration::from_millis(70), true);
    assert_eq!(h.value(t + Duration::from_millis(70), false), 1.);
    assert!(!h.needs_frame(t + Duration::from_millis(70), true));
}

#[test]
fn bl1236_popover_reverses_from_its_visible_frame_in_both_directions() {
    use sankasi_top_bar_native::motion::{popover_frame, popover_frame_from};
    let mut frame = popover_frame(true, 24., false);
    for opening in [false, true, false, true] {
        let start = popover_frame_from(frame, opening, 0., false);
        assert_eq!((start.opacity, start.dy_px), (frame.opacity, frame.dy_px));
        frame = popover_frame_from(frame, opening, 18., false);
        assert!((0. ..=1.).contains(&frame.opacity) && (-4. ..=0.).contains(&frame.dy_px));
    }
    for opening in [false, true] {
        let reduced = popover_frame_from(frame, opening, 0., true);
        assert_eq!(
            (reduced.opacity, reduced.dy_px, reduced.done),
            if opening {
                (1., 0., true)
            } else {
                (0., -4., true)
            }
        );
    }
}

#[test]
fn bl1236_a_late_highlight_frame_still_commits_its_exact_endpoint() {
    let t = Instant::now();
    let mut h = HighlightTransition::settled(false, t);
    h.retarget(true, t, false);
    let late = t + Duration::from_millis(700);
    assert!(
        h.needs_frame(late, false),
        "do not stop before the endpoint was painted"
    );
    assert_eq!(h.frame_value(late, false), 1.0);
    assert!(!h.needs_frame(late, false));
}

#[test]
fn bl1236_late_endpoints_paint_once_and_removed_controls_never_spin() {
    use sankasi_top_bar_native::motion::retain_highlights;
    use std::collections::{HashMap, HashSet};
    let now = Instant::now();
    let mut visible_fade = HighlightTransition::settled(true, now);
    visible_fade.retarget(false, now, false);
    let mut removed_fade = HighlightTransition::settled(false, now);
    removed_fade.retarget(true, now, false);
    let mut fades = HashMap::from([(1, visible_fade), (2, removed_fade)]);
    let visible = HashSet::from([1]);
    let late = now + Duration::from_secs(1);
    assert!(retain_highlights(&mut fades, &visible, late, false));
    assert!(
        !fades.contains_key(&2),
        "an absent control has no renderer to acknowledge its endpoint"
    );
    assert_eq!(fades.get_mut(&1).unwrap().frame_value(late, false), 0.0);
    assert!(!retain_highlights(&mut fades, &visible, late, false));
    assert!(fades.is_empty(), "one final paint then idle");
}
