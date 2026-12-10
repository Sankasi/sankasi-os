//! BL1910: availability states of provider files (files-browser-ux.txt p.18: offline pin, online-only). A file served by
//! a provider that can keep files offline is Online only, Available offline or Syncing, always as text plus a symbol
//! (never colour alone). "Make available offline" and "Free up space" change the state; a provider that lacks the
//! capability is refused with a reason that names the place. Providers register here; Files asks the registry.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::capabilities::capabilities_for;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    OnlineOnly,
    AvailableOffline,
    Syncing,
}

impl Availability {
    /// Symbol and words together.
    pub fn label(self) -> &'static str {
        match self {
            Availability::OnlineOnly => "\u{2601} Online only",
            Availability::AvailableOffline => "\u{2713} Available offline",
            Availability::Syncing => "\u{21bb} Syncing",
        }
    }
}

pub trait AvailabilityProvider {
    fn name(&self) -> String;
    /// Whether this provider serves `path`.
    fn covers(&self, path: &Path) -> bool;
    fn state(&self, path: &Path) -> Availability;
    /// Start keeping the file on this computer (it may report Syncing until the download ends).
    fn make_offline(&self, path: &Path) -> Result<(), String>;
    /// Remove the local copy and keep it online only.
    fn free_up(&self, path: &Path) -> Result<(), String>;
}

thread_local! {
    static PROVIDERS: RefCell<Vec<Rc<dyn AvailabilityProvider>>> = const { RefCell::new(Vec::new()) };
}

/// A cloud or network provider adapter announces itself.
pub fn register(p: Rc<dyn AvailabilityProvider>) {
    PROVIDERS.with(|v| v.borrow_mut().push(p));
}

pub fn clear() {
    PROVIDERS.with(|v| v.borrow_mut().clear());
}

pub fn provider_for(path: &Path) -> Option<Rc<dyn AvailabilityProvider>> {
    PROVIDERS.with(|v| v.borrow().iter().find(|p| p.covers(path)).cloned())
}

/// The state label of a file, when a provider that tracks it serves the file.
pub fn row_label(path: &Path) -> Option<&'static str> {
    provider_for(path).map(|p| p.state(path).label())
}

/// Why the offline actions are refused here, in words that name the place; None when the place can keep files offline.
pub fn refusal(path: &Path) -> Option<String> {
    if capabilities_for(path).offline {
        return None;
    }
    let who = provider_for(path).map(|p| p.name()).unwrap_or_else(|| "this location".into());
    Some(format!("Keeping files offline is not supported by {who}."))
}

pub fn make_available_offline(path: &Path) -> Result<(), String> {
    if let Some(why) = refusal(path) {
        return Err(why);
    }
    provider_for(path).ok_or_else(|| "No provider serves this file.".to_string())?.make_offline(path)
}

pub fn free_up_space(path: &Path) -> Result<(), String> {
    if let Some(why) = refusal(path) {
        return Err(why);
    }
    provider_for(path).ok_or_else(|| "No provider serves this file.".to_string())?.free_up(path)
}
