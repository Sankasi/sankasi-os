//! BL3075: the idle lock timer: reset by input, the lock at the timeout (+-100 ms), the screen dimmed to half in the last 5 s over 220 ms
//! (look-and-feel.md section 9 `base`, linear), the dim cancelled by input. The idle clock is the policy's own test clock, so the
//! seconds are exact.
use super::idle_lock::{is_locked, IdleLock, WARN_FADE, WARN_LEVEL};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn lock(minutes: i64) -> (tempfile::TempDir, IdleLock, CompositorState, Instant) {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("lock_after.json");
    std::fs::write(&f, format!(r#"{{"minutes": {minutes}}}"#)).unwrap();
    let mut l = IdleLock::with_files(Some(f), None, Duration::from_secs(60));
    let t0 = Instant::now();
    l.set_clock(Some(t0));
    l.activity();
    let st = CompositorState::new(OutputConfig { name: "T".into(), physical_size: (1280, 800), scale: 1.0, ..Default::default() });
    (d, l, st, t0)
}

fn at(l: &mut IdleLock, st: &mut CompositorState, t0: Instant, ms: u64) -> bool {
    l.set_clock(Some(t0 + Duration::from_millis(ms)));
    l.step(st)
}

#[test]
fn one_minute_idle_dims_at_55_s_and_locks_at_60_s() {
    let (_d, mut l, mut st, t0) = lock(1);
    assert_eq!(l.threshold(), Some(Duration::from_secs(60)));
    assert!(!at(&mut l, &mut st, t0, 54_900));
    assert_eq!(l.warning_level(), 1.0, "no warning before 55 s");
    assert!(!l.warning_active());
    // the loop is told to wake at 55 s, not at 60
    l.set_clock(Some(t0 + Duration::from_secs(50)));
    assert_eq!(l.next_wake(), Some(Duration::from_secs(5)));
    assert!(!at(&mut l, &mut st, t0, 55_000));
    assert!(l.warning_active() && l.take_warning_change());
    assert_eq!(l.warning_level(), 1.0, "the dim begins at 55 s");
    // 220 ms later it is at half
    l.set_clock(Some(t0 + Duration::from_millis(55_000) + WARN_FADE));
    assert_eq!(l.warning_level(), WARN_LEVEL);
    // locks at 60 s +- 100 ms: not at 59.9, yes at 60.1
    assert!(!at(&mut l, &mut st, t0, 59_900));
    assert!(!is_locked(&st));
    assert!(at(&mut l, &mut st, t0, 60_100), "locked within 100 ms of the timeout");
    assert!(is_locked(&st));
    // locked: the brightness is back (the lock screen has its own)
    at(&mut l, &mut st, t0, 60_400);
    assert!(!l.warning_active());
}

#[test]
fn the_dim_is_linear_over_220_ms_and_instant_under_reduce_motion() {
    let (_d, mut l, mut st, t0) = lock(1);
    at(&mut l, &mut st, t0, 55_000);
    let lvl = |l: &mut IdleLock, ms: u64| {
        l.set_clock(Some(t0 + Duration::from_millis(55_000 + ms)));
        l.warning_level()
    };
    assert!((lvl(&mut l, 0) - 1.0).abs() < 1e-3);
    assert!((lvl(&mut l, 110) - 0.75).abs() < 0.01, "half way through the fade, a linear 0.75");
    assert!((lvl(&mut l, 220) - 0.5).abs() < 1e-3);
    assert!((lvl(&mut l, 5000) - 0.5).abs() < 1e-3);
    let (_d2, mut r, mut st2, t1) = lock(1);
    r.set_reduced_motion(true);
    at(&mut r, &mut st2, t1, 55_000);
    assert_eq!(r.warning_level(), 0.5, "instant under Reduce motion");
    assert!(!r.warning_moving());
}

#[test]
fn input_at_58_s_cancels_the_dim_and_moves_the_lock_to_a_minute_after_the_input() {
    let (_d, mut l, mut st, t0) = lock(1);
    at(&mut l, &mut st, t0, 55_000);
    l.take_warning_change();
    l.set_clock(Some(t0 + Duration::from_secs(58)));
    assert_eq!(l.warning_level(), 0.5);
    // the mouse moves at 58 s
    l.activity();
    assert!(!l.step(&mut st));
    assert!(l.take_warning_change(), "the cancel is reported");
    assert!(!l.warning_active());
    // the undim starts from half and is back to full in 220 ms, linearly
    assert!((l.warning_level() - 0.5).abs() < 1e-3);
    l.set_clock(Some(t0 + Duration::from_secs(58) + Duration::from_millis(110)));
    assert!((l.warning_level() - 0.75).abs() < 0.01);
    l.set_clock(Some(t0 + Duration::from_secs(58) + WARN_FADE));
    assert_eq!(l.warning_level(), 1.0);
    // it does not lock at 60 s: the idle time restarted at 58 s
    assert!(!at(&mut l, &mut st, t0, 60_500));
    assert!(!is_locked(&st));
    assert!(!at(&mut l, &mut st, t0, 117_000));
    assert!(l.warning_active(), "the next warning is at 58 + 55 s");
    assert!(at(&mut l, &mut st, t0, 118_100));
}

#[test]
fn never_has_no_warning_and_every_timeout_of_the_row_is_a_setting() {
    let (_d, mut l, mut st, t0) = lock(0);
    assert_eq!(l.threshold(), None);
    assert!(!at(&mut l, &mut st, t0, 3_600_000));
    assert!(!l.warning_active() && !is_locked(&st));
    for (m, secs) in [(1, 60u64), (2, 120), (5, 300), (10, 600), (30, 1800)] {
        let (_d, l, _st, _t0) = lock(m);
        assert_eq!(l.threshold(), Some(Duration::from_secs(secs)), "{m} min");
    }
}

#[test]
fn a_video_or_an_inhibitor_holds_the_lock_and_the_dim_off() {
    let (_d, mut l, mut st, t0) = lock(1);
    let id = l.add_inhibitor();
    assert!(!at(&mut l, &mut st, t0, 58_000));
    assert!(!l.warning_active(), "no warning while something inhibits the lock");
    l.remove_inhibitor(id);
    l.activity();
    assert!(!at(&mut l, &mut st, t0, 58_000));
}
