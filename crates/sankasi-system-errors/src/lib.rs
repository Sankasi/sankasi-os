//! BL2568, BL2570, BL2571: the non-visual half of three system error states. Each module has the detection, the state machine and the
//! exact copy; the surfaces that draw them (the banner, the dialog, the notification item) take their words and rules from here and are
//! designed by design.

pub mod disk_full;
pub mod failed_update;
pub mod missing_app;

/// What a button in one of these states does. The shell maps each to the real launch; the words on the buttons are in the modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Settings > Storage with the cleanup suggestions highlighted (BL2568).
    OpenStorageSettings { highlight_cleanup: bool },
    /// The Software app open on the search results for `query` (BL2570).
    FindInSoftware { query: String },
    /// Start the failed update's download and install again (BL2571).
    RetryUpdate { version: String },
    /// Close the surface and do nothing else.
    Dismiss,
}
