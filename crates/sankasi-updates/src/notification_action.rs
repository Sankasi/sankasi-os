//! BL3468: what the update notification's buttons do. "Update All" runs the Store's update flow without opening the Store; "View" opens the
//! Store on its Updates tab; the notification goes away after either, or by itself after 10 seconds. The notification service and the Store
//! are behind `ActionSource` and `ActionRunner`, so the flow is tested without a bus or a window.

use std::time::Duration;

pub const ACTION_UPDATE_ALL: &str = "update-all";
pub const ACTION_VIEW: &str = "open-store-updates";
pub const LABEL_UPDATE_ALL: &str = "Update All";
pub const LABEL_VIEW: &str = "View";
/// The notification dismisses itself after this long (milliseconds, as Notify's expire_timeout).
pub const AUTO_DISMISS_MS: i32 = 10_000;

/// The buttons, as Notify's `actions` list wants them.
pub const ACTIONS: [(&str, &str); 2] = [(ACTION_UPDATE_ALL, LABEL_UPDATE_ALL), (ACTION_VIEW, LABEL_VIEW)];

/// What happened to the notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// a button was used
    Action(String),
    /// closed without a button (dismissed, or expired)
    Closed,
    /// nothing happened in the time given
    TimedOut,
}

pub trait ActionSource {
    /// Wait for what the person does with notification `id`, at most `timeout`.
    fn wait(&self, id: u32, timeout: Duration) -> Outcome;
}

pub trait ActionRunner {
    /// Update every pending package without a window (the Store's headless Update All).
    fn update_all(&self);
    /// Open the Store on its Updates tab.
    fn open_updates(&self);
}

/// Wait for the notification and do what its button says. Returns what was done.
pub fn handle(source: &dyn ActionSource, runner: &dyn ActionRunner, id: u32) -> Outcome {
    let outcome = source.wait(id, Duration::from_millis(AUTO_DISMISS_MS as u64));
    if let Outcome::Action(key) = &outcome {
        match key.as_str() {
            ACTION_UPDATE_ALL => runner.update_all(),
            ACTION_VIEW => runner.open_updates(),
            _ => {}
        }
    }
    outcome
}

/// The Store's command lines for the two actions.
pub fn update_all_command() -> Vec<String> {
    vec!["sankasi-store".into(), "--update-all".into()]
}

pub fn view_command() -> Vec<String> {
    vec!["sankasi-store".into(), "--tab".into(), "updates".into()]
}
