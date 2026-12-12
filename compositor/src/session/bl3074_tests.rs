//! BL3074: the lid. Closing it locks the session within 500 ms of the lid event with the clock already drawn; opening it again after the
//! lid always needs the password (coordinator ruling); a lid bumped shut and open again before the lock engages locks nothing.
use super::idle_lock::{is_locked, lock_now};
use super::power_mgr::{lid_lock_step, LidAction, LidLock, LID_LOCK_AFTER};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn state() -> CompositorState {
    CompositorState::new(OutputConfig { name: "T".into(), physical_size: (1280, 800), scale: 1.0, ..Default::default() })
}

#[test]
fn the_lock_comes_within_500_ms_of_the_lid_event_and_not_before_the_debounce() {
    assert!(LID_LOCK_AFTER < Duration::from_millis(500));
    let (mut l, mut st, t0) = (LidLock::default(), state(), Instant::now());
    l.closed(LidAction::Suspend, t0);
    assert!(!lid_lock_step(&mut l, &mut st, t0 + Duration::from_millis(300)), "a bump of the lid does not lock yet");
    assert!(!is_locked(&st));
    assert!(lid_lock_step(&mut l, &mut st, t0 + Duration::from_millis(500)));
    assert!(is_locked(&st));
    assert_eq!(l.wake_in(t0), None, "nothing more is due");
    // the loop sleeps no longer than the lock is due
    let mut l2 = LidLock::default();
    l2.closed(LidAction::Lock, t0);
    assert_eq!(l2.wake_in(t0 + Duration::from_millis(100)), Some(LID_LOCK_AFTER - Duration::from_millis(100)));
}

#[test]
fn a_lid_shut_and_open_inside_the_debounce_locks_nothing_and_the_ignore_action_never_locks() {
    let (mut l, mut st, t0) = (LidLock::default(), state(), Instant::now());
    l.closed(LidAction::Lock, t0);
    l.opened();
    assert!(!lid_lock_step(&mut l, &mut st, t0 + Duration::from_secs(2)), "the lock was dropped by the opening");
    assert!(!is_locked(&st));
    l.closed(LidAction::Nothing, t0);
    assert!(!lid_lock_step(&mut l, &mut st, t0 + Duration::from_secs(2)), "ignore: the external-monitor case keeps its session");
}

#[test]
fn the_lock_screen_has_its_clock_in_the_first_frame_after_a_lid_lock() {
    let mut st = state();
    st.display_modes.reduced_motion = false;
    let (w, h) = (1280u32, 800u32);
    // an ordinary lock fades in: its first frame is the bare backdrop
    lock_now(&mut st);
    let first = crate::shell::lock_frame(&st, w, h, 1);
    // a lid lock is settled: the first frame is the finished one
    let mut st2 = state();
    st2.display_modes.reduced_motion = false;
    let (mut l, t0) = (LidLock::default(), Instant::now());
    l.closed(LidAction::Suspend, t0);
    assert!(lid_lock_step(&mut l, &mut st2, t0 + Duration::from_millis(450)));
    let lid = crate::shell::lock_frame(&st2, w, h, 1);
    // the clock sits about 120 px above the centre: a band there has ink (text) in the lid frame, and not in the fading one
    let band = |f: &[u8]| {
        let y0 = (h as f32 * 0.085) as usize + 10; // BL5600: the clock's place in the shared painter
        let mut lo = 255u8;
        let mut hi = 0u8;
        for y in y0..y0 + 70 {
            for x in (w as usize / 2 - 120)..(w as usize / 2 + 120) {
                let v = f[(y * w as usize + x) * 4 + 1];
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        hi - lo
    };
    assert!(band(&lid) > 100, "the clock is drawn in the first frame: contrast {}", band(&lid));
    assert!(band(&first) < band(&lid), "an ordinary lock fades in, so its first frame has less: {} vs {}", band(&first), band(&lid));
}

#[test]
fn once_the_lid_lock_has_engaged_opening_the_lid_never_restores_the_session_without_the_password() {
    let t0 = Instant::now();
    for opened_after_ms in [500u64, 1_000, 60_000, 3_600_000] {
        let (mut l, mut st) = (LidLock::default(), state());
        l.closed(LidAction::Suspend, t0);
        assert!(lid_lock_step(&mut l, &mut st, t0 + Duration::from_millis(450)));
        assert!(is_locked(&st));
        // the lid opens (any time later): the lock stays
        l.opened();
        assert!(!lid_lock_step(&mut l, &mut st, t0 + Duration::from_millis(opened_after_ms)));
        assert!(is_locked(&st), "opened after {opened_after_ms} ms: still locked, the password is needed");
    }
    // a session that was already locked (Super+L, the idle timer) before the lid closed stays locked
    let (mut l, mut st) = (LidLock::default(), state());
    lock_now(&mut st);
    l.closed(LidAction::Suspend, t0);
    assert!(!lid_lock_step(&mut l, &mut st, t0 + Duration::from_millis(450)), "it was already locked");
    l.opened();
    assert!(is_locked(&st));
}
