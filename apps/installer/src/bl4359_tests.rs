//! BL4359 (owner, the test laptop): the Network step was left waiting (busy) with nothing to clear it: the check that never answers must stop being waited for.
use crate::network_setup::Model;
use std::time::{Duration, Instant};

#[test]
fn bl4359_a_scan_that_never_answers_stops_being_waited_for() {
    let mut m = Model::default();
    m.refresh(false);
    assert!(m.busy && m.pending.is_some());
    let t0 = m.busy_since.expect("the start of the wait is recorded");
    assert!(!m.watchdog(t0 + Duration::from_secs(5)), "5 s in: still waiting");
    assert!(m.busy);
    assert!(m.watchdog(t0 + Model::BUSY_LIMIT), "at the limit: the wait ends");
    assert!(!m.busy && !m.connecting && m.pending.is_none() && m.busy_since.is_none());
    assert!(m.message.as_deref().is_some_and(|s| s.contains("Refresh")), "{:?}", m.message);
}

#[test]
fn bl4359_an_answer_ends_the_wait_and_the_watchdog_leaves_an_idle_screen_alone() {
    let mut m = Model::default();
    m.refresh(false);
    m.apply(Ok(crate::network_setup::Update { snapshot: Default::default(), profile: None }), false);
    assert!(!m.busy && m.busy_since.is_none());
    assert!(!m.watchdog(Instant::now() + Duration::from_secs(3600)), "nothing is waited for: nothing changes");
}
