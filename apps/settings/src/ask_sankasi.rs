//! BL1978: the Ask Sankasi switch (Settings > Privacy & Security). Ask Sankasi is off until the person turns it on here; the service
//! (`sankasi-assistant`, org.sankasi.Assistant1) reads the setting and refuses requests while it is off. This module is the Settings side: the
//! setting key, the plain-words summary of what the service can see, and telling the service when the switch moves.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// The key in `~/.config/sankasi/desktop.json` the service reads (a boolean, default false).
pub const SETTING_KEY: &str = "ask_sankasi_enabled";

/// What the service can see, in the words the Privacy pane shows under the switch: (category, what it covers).
pub const DATA_CATEGORIES: [(&str, &str); 3] = [
    ("Your request", "the words you type to Ask Sankasi"),
    ("Files you choose", "the names and folders of the files you select"),
    ("File snippets", "only the parts of a file you approve for that request, shown to you before anything is sent"),
];

/// The summary lines under the switch, one per category.
pub fn summary_lines() -> Vec<String> {
    DATA_CATEGORIES.iter().map(|(c, what)| format!("{c}: {what}")).collect()
}

/// The service, as far as Settings talks to it: it is told when the switch moves (it also reads `SETTING_KEY`, so a service that
/// is not running simply starts with the right value).
pub trait Service {
    fn set_enabled(&self, on: bool) -> Result<(), String>;
}

/// The real service over the session bus. Best effort: no service running is not an error, the setting is what counts.
#[allow(dead_code)]
struct BusService;

impl Service for BusService {
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        let _ = crate::service_cli::command("busctl")
            .args(["--user", "call", "org.sankasi.Assistant1", "/org/sankasi/Assistant1", "org.sankasi.Assistant1", "SetEnabled", "b", if on { "true" } else { "false" }])
            .output();
        Ok(())
    }
}

#[cfg(test)]
thread_local! {
    static FAKE: std::cell::RefCell<Option<Box<dyn Service>>> = std::cell::RefCell::new(None);
}

/// Test hook: the service Settings talks to on this thread.
#[cfg(test)]
pub fn install_service(s: Option<Box<dyn Service>>) {
    FAKE.with(|f| *f.borrow_mut() = s);
}

fn tell_service(on: bool) -> Result<(), String> {
    #[cfg(test)]
    {
        return match FAKE.with(|f| f.borrow().as_ref().map(|s| s.set_enabled(on))) {
            Some(r) => r,
            None => Ok(()),
        };
    }
    #[cfg(not(test))]
    BusService.set_enabled(on)
}

/// Whether Ask Sankasi is on (the saved setting; off when never set).
pub fn enabled() -> bool {
    crate::desktop_config::load().ask_sankasi_enabled
}

/// Turn Ask Sankasi on or off: the setting is saved first (it is what the service reads), then the service is told.
pub fn set_enabled(on: bool) -> Result<String, String> {
    crate::desktop_config::update(|c| c.ask_sankasi_enabled = on)?;
    tell_service(on)?;
    Ok(format!("Ask Sankasi {}", if on { "on" } else { "off" }))
}
