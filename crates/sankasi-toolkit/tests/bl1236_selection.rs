use sankasi_toolkit::anim::HoverAnim;
use std::time::{Duration, Instant};

#[test]
fn bl1236_crossing_three_rows_preserves_each_displayed_highlight() {
    let t = Instant::now();
    let mut a = HoverAnim::new();
    a.set(Some(0), t);
    a.set(Some(1), t + Duration::from_millis(35));
    let now = t + Duration::from_millis(55);
    let before: Vec<_> = (0..3).map(|i| a.level(i, now)).collect();
    a.set(Some(2), now);
    for i in 0..3 {
        assert!((a.level(i, now) - before[i]).abs() < 1e-5, "row {i} jumped");
    }
    let now = now + Duration::from_millis(10);
    let before = a.level(0, now);
    a.set(Some(0), now);
    assert!((a.level(0, now) - before).abs() < 1e-5);
}

#[test]
fn bl1236_reduced_motion_does_not_resurrect_old_selection_fades() {
    let t = Instant::now();
    let mut a = HoverAnim::new();
    a.set(Some(0), t);
    a.set(Some(1), t + Duration::from_millis(20));
    a.set_reduce_motion(true);
    assert_eq!(a.level(0, t + Duration::from_millis(21)), 0.);
    assert_eq!(a.level(1, t + Duration::from_millis(21)), 1.);
    a.set_reduce_motion(false);
    assert_eq!(a.level(0, t + Duration::from_millis(22)), 0.);
    assert_eq!(a.level(1, t + Duration::from_millis(22)), 1.);
    assert!(!a.animating(t + Duration::from_millis(22)));
}
