//! BL2345: the Power popover's pending and error states, with a daemon that is slow and one that refuses: the chosen row says it is
//! applying while the call is out and the checkmark stays where it was; a refusal puts the reason in the row, keeps the old checkmark,
//! and the message goes away; a success moves the checkmark; and a row's hover highlight eases in and back out when the pointer leaves.
use super::*;
use crate::motion::{HighlightTransition, HOVER_FOCUS_MS};
use std::time::{Duration, Instant};

fn wait_done(f: &mut Feedback) -> Completion {
    let t = Instant::now();
    loop {
        if let Some(c) = f.poll(Instant::now()) {
            return c;
        }
        assert!(t.elapsed() < Duration::from_secs(5), "the fake daemon never answered");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bl2345_a_slow_change_is_pending_on_its_row_and_a_refusal_keeps_the_old_checkmark_and_says_why() {
    let mut applied = "balanced".to_string();
    let mut f = Feedback::default();
    let now = Instant::now();
    // the checkmark rests on Balanced
    assert_eq!(f.checks(&applied, now, true), [0.0, 1.0, 0.0]);

    // a slow daemon: the row for Performance (0) is pending while the call is out, and nothing else is
    assert!(f.begin(Operation::Profile(0), 0, "Applying…".into(), || {
        std::thread::sleep(Duration::from_millis(250));
        Ok(())
    }));
    assert_eq!(f.pending_profile(), Some(0));
    let row = f.row(0, Instant::now(), false);
    assert_eq!(row.text.as_deref(), Some("Applying…"), "the chosen row says it is applying");
    assert!(f.row(1, Instant::now(), false).text.is_none() && f.row(2, Instant::now(), false).text.is_none(), "only the chosen row");
    assert_eq!(f.checks(&applied, Instant::now(), true), [0.0, 1.0, 0.0], "the checkmark has not moved while it is pending");
    assert!(!f.begin(Operation::Profile(2), 2, "Applying…".into(), || Ok(())), "a second choice waits for the first");
    // a success moves the checkmark
    let done = wait_done(&mut f);
    assert!(commit_profile(&mut applied, 0, &done.result));
    assert_eq!(applied, "performance");
    assert!(f.pending_profile().is_none());
    assert_eq!(f.row(0, Instant::now(), true).text.as_deref(), Some("Applied"));

    // a refusing daemon: the reason is in the row, the old checkmark stays
    let t = Instant::now();
    assert!(f.begin(Operation::Profile(2), 2, "Applying…".into(), || Err("busctl failed: Failed to set property ActiveProfile: Profile locked by thermal limit".into())));
    let done = wait_done(&mut f);
    assert!(!commit_profile(&mut applied, 2, &done.result), "the refusal is not committed");
    assert_eq!(applied, "performance", "the old checkmark stays");
    let shown = f.row(2, t + Duration::from_millis(400), true);
    assert_eq!(shown.text.as_deref(), Some("Profile locked by thermal limit"), "the row says why");
    assert!(shown.alpha > 0.5, "visible");
    assert_eq!(f.checks(&applied, Instant::now(), true), [1.0, 0.0, 0.0].map(|v: f32| v), "the checkmark is still on Performance");
    // the message does not stay for ever
    assert!(f.expire(t + Duration::from_millis(5000), false));
    assert!(f.row(2, t + Duration::from_millis(5000), false).text.is_none());
}

#[test]
fn bl2345_row_hover_eases_in_and_out_and_reverts_when_the_pointer_leaves() {
    let t0 = Instant::now();
    let mut h = HighlightTransition::settled(false, t0);
    h.retarget(true, t0, false);
    let mid = h.value(t0 + Duration::from_millis(HOVER_FOCUS_MS / 2), false);
    assert!(mid > 0.0 && mid < 1.0, "part way: {mid}");
    assert!((h.value(t0 + Duration::from_millis(HOVER_FOCUS_MS + 5), false) - 1.0).abs() < 1e-9);
    let leave = t0 + Duration::from_millis(HOVER_FOCUS_MS + 40);
    h.retarget(false, leave, false);
    assert!(h.value(leave + Duration::from_millis(HOVER_FOCUS_MS / 2), false) > 0.0, "easing back");
    assert!(h.value(leave + Duration::from_millis(HOVER_FOCUS_MS + 5), false).abs() < 1e-9, "at rest after the pointer has left");
    // a hover cut short by leaving reverses from where it was, not from the full highlight
    let mut c = HighlightTransition::settled(false, t0);
    c.retarget(true, t0, false);
    let early = t0 + Duration::from_millis(HOVER_FOCUS_MS / 3);
    let v_in = c.value(early, false);
    c.retarget(false, early, false);
    assert!((c.value(early, false) - v_in).abs() < 1e-9, "no jump at the turn");
    assert!(c.value(early + Duration::from_millis(HOVER_FOCUS_MS + 5), false).abs() < 1e-9);
}
