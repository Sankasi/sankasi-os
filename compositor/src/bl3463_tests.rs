//! BL3463: a notification that arrives while the screen is locked (a calendar reminder 15 minutes before an event) is put on the lock screen; its
//! card enters over the `slow` token, 360 ms; dismissing it from the lock screen does not unlock the session and it does not come back.
use crate::session::idle_lock::{is_locked, lock_now, notice_key, refresh_lock_notices};
use crate::session::lock_extras::{progress, NOTICE_ENTER_MS};
use crate::session::lock_notices::{LockNotice, LockPolicy};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn locked() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "A".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() });
    assert!(lock_now(&mut s));
    s.lock_policy = LockPolicy::Show;
    s
}

fn reminder() -> LockNotice {
    LockNotice { app: "Calendar".into(), summary: "Stand-up in 15 minutes".into(), body: "14:00".into(), sensitive: false, time: 1_800_000_000 }
}

#[test]
fn a_reminder_that_arrives_while_locked_is_put_on_the_lock_screen_and_the_session_stays_locked() {
    let _home = crate::home_guard();
    let mut s = locked();
    assert!(s.lock_notices.is_empty());
    let t = Instant::now();
    assert!(refresh_lock_notices(&mut s, vec![reminder()], t), "a new one changes the list");
    assert_eq!(s.lock_notices.len(), 1);
    assert_eq!(s.lock_notices[0].summary, "Stand-up in 15 minutes");
    assert_eq!(s.lock_prompt.notice_arrivals.len(), 1, "its entrance starts");
    assert!(is_locked(&s), "it is still locked");
    assert!(!refresh_lock_notices(&mut s, vec![reminder()], t), "the same one again changes nothing");
    // a second, newer one goes on top
    let mut b = reminder();
    b.summary = "Review in 15 minutes".into();
    b.time += 60;
    assert!(refresh_lock_notices(&mut s, vec![b.clone(), reminder()], t));
    assert_eq!(s.lock_notices.iter().map(|n| n.summary.as_str()).collect::<Vec<_>>(), ["Review in 15 minutes", "Stand-up in 15 minutes"]);
}

#[test]
fn a_reminder_dismissed_from_the_lock_screen_does_not_come_back_and_does_not_unlock() {
    let _home = crate::home_guard();
    let mut s = locked();
    refresh_lock_notices(&mut s, vec![reminder()], Instant::now());
    // the card slides out and leaves the list (what finish_dismiss does), the daemon's history still has it unread
    s.lock_notices.remove(0);
    assert!(!refresh_lock_notices(&mut s, vec![reminder()], Instant::now()), "a dismissed one is not shown again");
    assert!(s.lock_notices.is_empty());
    assert!(is_locked(&s), "dismissing never unlocks");
    assert!(s.lock_prompt.seen_notices.contains(&notice_key(&reminder())));
}

#[test]
fn nothing_is_put_on_a_screen_that_is_not_locked_or_hides_all() {
    let _home = crate::home_guard();
    let mut s = CompositorState::new(OutputConfig { name: "A".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() });
    assert!(!refresh_lock_notices(&mut s, vec![reminder()], Instant::now()), "not locked");
    let mut l = locked();
    l.lock_policy = LockPolicy::HideAll;
    assert!(!refresh_lock_notices(&mut l, vec![reminder()], Instant::now()), "hide all keeps the list empty");
    assert!(l.lock_notices.is_empty());
}

#[test]
fn the_card_enters_over_360_ms_and_at_once_under_reduce_motion() {
    assert_eq!(NOTICE_ENTER_MS, 360, "the slow token");
    assert!(progress(0, NOTICE_ENTER_MS, false) < 1e-4);
    let half = progress(180, NOTICE_ENTER_MS, false);
    assert!(half > 0.0 && half < 1.0);
    assert!(progress(359, NOTICE_ENTER_MS, false) < 1.0);
    assert_eq!(progress(360, NOTICE_ENTER_MS, false), 1.0);
    assert_eq!(progress(10, NOTICE_ENTER_MS, true), 1.0, "Reduce motion: in at once");
}
