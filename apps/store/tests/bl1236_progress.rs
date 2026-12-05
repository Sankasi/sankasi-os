use sankasi_store::design::ProgressAnim;
use std::time::{Duration, Instant};

#[test]
fn bl1236_progress_retargets_from_the_displayed_fraction_in_both_directions() {
    let t = Instant::now();
    let mut p = ProgressAnim::default();
    p.set(Some(70), t, false);
    for (ms, percent) in [(40, 90), (65, 30), (84, 100), (95, 50)] {
        let now = t + Duration::from_millis(ms);
        let before = p.value(now);
        p.set(Some(percent), now, false);
        assert!(
            (p.value(now) - before).abs() < 1e-5,
            "new progress jumped: {before} -> {}",
            p.value(now)
        );
    }
    assert_eq!(p.value(t + Duration::from_secs(1)), 0.5);
}

#[test]
fn bl1236_enabling_reduced_motion_settles_an_unchanged_progress_target() {
    let t = Instant::now();
    let mut p = ProgressAnim::default();
    p.set(Some(70), t, false);
    p.set(Some(70), t + Duration::from_millis(25), true);
    assert_eq!(p.value(t + Duration::from_millis(25)), 0.7);
    assert!(!p.animating(t + Duration::from_millis(25)));
    p.set(Some(20), t + Duration::from_millis(30), true);
    assert_eq!(p.value(t + Duration::from_millis(30)), 0.2);
    assert!(!p.animating(t + Duration::from_millis(30)));
    p.set(None, t + Duration::from_millis(40), true);
    assert_eq!(p.value(t + Duration::from_millis(40)), 0.);
}
