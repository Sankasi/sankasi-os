//! BL2158: what Settings > Power writes drives the real idle handling. Screen blank 1 minute and lock 2 minutes, in the file as
//! the Power pane writes it: the ladder turns the screen off at 1 minute (a fake idle clock), the lock follows at 2 minutes
//! (an accelerated clock: a minute is 20 ms), and a key press wakes the display without unlocking.
use super::idle_lock::IdleLock;
use super::power_mgr::{IdleStages, PowerEvent, PowerTimeouts, Stage};
use crate::config::platform_files::DesktopConfig;
use crate::state::{CompositorState, OutputConfig, SessionLockState};
use std::time::{Duration, Instant};

fn out() -> OutputConfig {
    OutputConfig { name: "TEST-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() }
}

#[test]
fn bl2158_blank_at_one_minute_lock_at_two_and_a_key_wakes_without_unlocking() {
    let dir = tempfile::tempdir().unwrap();
    let desktop = dir.path().join("desktop.json");
    // as the Power pane writes the two choices (dpms_timeout_secs 60, idle_lock_timeout_secs 120)
    std::fs::write(&desktop, "{\n  \"dpms_timeout_secs\": 60,\n  \"idle_lock_timeout_secs\": 120,\n  \"dim_timeout_secs\": 0,\n  \"suspend_timeout_secs\": 0\n}").unwrap();
    let cfg: DesktopConfig = serde_json::from_str(&std::fs::read_to_string(&desktop).unwrap()).unwrap();
    let timeouts = PowerTimeouts::from_desktop(&cfg);
    assert_eq!((timeouts.off_secs, timeouts.dim_secs), (60, 0));

    // the display: a fake idle clock
    let t0 = Instant::now();
    let mut ladder = IdleStages::new(timeouts, t0);
    for s in (5..=59).step_by(5).chain([59]) {
        ladder.tick(t0 + Duration::from_secs(s)); // the main loop ticks every few seconds
    }
    assert_eq!(ladder.stage(), Stage::Active, "59 s: still on");
    assert!(ladder.drain().is_empty());
    ladder.tick(t0 + Duration::from_secs(60));
    assert_eq!(ladder.stage(), Stage::ScreenOff, "1 minute: DPMS off");
    assert!(ladder.drain().contains(&PowerEvent::ScreenOff));

    // the lock: the real idle lock reading the same file, a minute scaled to 100 ms
    let unit = Duration::from_millis(100);
    let mut st = CompositorState::new(out());
    let mut lock = IdleLock::with_files(None, Some(desktop.clone()), unit);
    assert_eq!(lock.threshold(), Some(unit * 2), "the lock time is the one Settings wrote");
    // the idle clock is the test's own (BL2158): the episode is measured exactly, whatever the machine's load does to a sleep
    let base = Instant::now();
    lock.set_clock(Some(base));
    lock.activity();
    lock.set_clock(Some(base + unit + unit / 2)); // 1.5 minutes
    assert!(!lock.step(&mut st), "not locked at 1 minute");
    assert_eq!(st.session_lock_state, SessionLockState::Unlocked);
    lock.set_clock(Some(base + unit * 2 + unit / 2)); // 2.5 minutes
    assert!(lock.step(&mut st), "locked at 2 minutes");
    assert_eq!(st.session_lock_state, SessionLockState::Locked);

    // a key press: the display wakes, the session stays locked
    for s in (65..=120).step_by(5).chain([121]) {
        ladder.tick(t0 + Duration::from_secs(s));
    }
    st.input_seq += 1;
    assert!(ladder.observe_input((st.input_seq, st.physical_input_seq), t0 + Duration::from_secs(122)));
    assert!(ladder.drain().contains(&PowerEvent::ScreenOn), "the key wakes the display");
    assert_eq!(ladder.stage(), Stage::Active);
    lock.activity();
    assert!(!lock.step(&mut st));
    assert_eq!(st.session_lock_state, SessionLockState::Locked, "waking does not unlock");

    // a new choice applies live: Never
    std::fs::write(&desktop, "{\n  \"idle_lock_timeout_secs\": 0\n}").unwrap();
    lock.poll_settings_now();
    assert_eq!(lock.threshold(), None);
}
