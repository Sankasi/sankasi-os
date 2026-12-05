//! BL4353 (owner, the test laptop): the Restart button on the Done screen did nothing (the click went to try_advance, which has nowhere to go from Done).
use crate::interact::Hit;
use crate::state::{InstallerState, Step};

#[test]
fn bl4353_the_restart_button_on_the_done_screen_asks_for_the_restart() {
    let mut s = InstallerState::new(true);
    s.step = Step::Done;
    assert!(!s.restart_requested);
    s.apply_hit(Hit::Reboot);
    assert!(s.restart_requested, "pressing Restart restarts the machine (a dry run records the request)");
    assert_eq!(s.step, Step::Done, "and it stays on the last screen");
}
