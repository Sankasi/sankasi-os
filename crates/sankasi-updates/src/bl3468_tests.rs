//! BL3468: the update notification's actions, on a fake notification service and a fake Store.
use crate::notification_action::*;
use std::cell::RefCell;
use std::time::Duration;

struct Source(Outcome, RefCell<Vec<(u32, Duration)>>);
impl ActionSource for Source {
    fn wait(&self, id: u32, timeout: Duration) -> Outcome {
        self.1.borrow_mut().push((id, timeout));
        self.0.clone()
    }
}

#[derive(Default)]
struct Runner {
    calls: RefCell<Vec<&'static str>>,
}
impl ActionRunner for Runner {
    fn update_all(&self) {
        self.calls.borrow_mut().push("update-all");
    }
    fn open_updates(&self) {
        self.calls.borrow_mut().push("open-updates");
    }
}

fn run(outcome: Outcome) -> (Outcome, Vec<&'static str>, Vec<(u32, Duration)>) {
    let (s, r) = (Source(outcome, RefCell::new(vec![])), Runner::default());
    let got = handle(&s, &r, 42);
    (got, r.calls.into_inner(), s.1.into_inner())
}

#[test]
fn the_notification_has_update_all_and_view_and_goes_after_10_seconds() {
    assert_eq!(ACTIONS, [("update-all", "Update All"), ("open-store-updates", "View")]);
    assert_eq!(AUTO_DISMISS_MS, 10_000);
}

#[test]
fn update_all_runs_the_update_without_opening_the_store() {
    let (got, calls, waited) = run(Outcome::Action("update-all".into()));
    assert_eq!(got, Outcome::Action("update-all".into()));
    assert_eq!(calls, ["update-all"], "only the headless update ran: the Store window was not opened");
    assert_eq!(waited, [(42, Duration::from_secs(10))], "it waited for that notification, for at most 10 s");
}

#[test]
fn view_opens_the_store_on_the_updates_tab_and_updates_nothing() {
    let (_, calls, _) = run(Outcome::Action("open-store-updates".into()));
    assert_eq!(calls, ["open-updates"]);
}

#[test]
fn ignored_or_dismissed_does_nothing() {
    assert!(run(Outcome::TimedOut).1.is_empty());
    assert!(run(Outcome::Closed).1.is_empty());
    assert!(run(Outcome::Action("something-else".into())).1.is_empty());
}

#[test]
fn the_commands_are_the_stores_own_flags() {
    assert_eq!(update_all_command(), ["sankasi-store", "--update-all"]);
    assert_eq!(view_command(), ["sankasi-store", "--tab", "updates"]);
}
