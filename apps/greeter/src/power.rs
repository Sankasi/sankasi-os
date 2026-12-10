//! Power actions via logind D-Bus.
//!
//! Suspend, reboot and shutdown are delegated to org.freedesktop.login1.Manager
//! using zbus v4 blocking `call_method`. Errors are logged but do not crash the greeter.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use log::warn;

/// Power action kind, matching the buttons in the bottom-right power row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Suspend,
    Reboot,
    Shutdown,
    /// BL303: Switch User — cancel the current greetd session and return to
    /// the greeter login screen, keeping any existing user session running.
    /// This allows a second user to log in without terminating the first.
    SwitchUser,
}

/// Execute a power action through logind. Blocks until D-Bus responds.
/// BL303: SwitchUser is handled in main.rs via greetd CancelSession, not logind.
pub fn execute(action: PowerAction) {
    // BL303: SwitchUser bypasses logind entirely — it's a greetd session cancel.
    if matches!(action, PowerAction::SwitchUser) {
        warn!("BL303: SwitchUser should be handled by login.cancel_session(), not power::execute()");
        return;
    }
    let method = match action {
        PowerAction::Suspend => "Suspend",
        PowerAction::Reboot => "Reboot",
        PowerAction::Shutdown => "PowerOff",
        PowerAction::SwitchUser => unreachable!(), // guarded above
    };

    // zbus v4 blocking connection to system bus.
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let conn = zbus::blocking::Connection::system()?;
        // logind Manager interface: interactive=false for greeter (no polkit prompt).
        conn.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            method,
            &false,
        )?;
        Ok(())
    })();

    if let Err(e) = result {
        warn!("power action {:?} failed: {}", action, e);
    }
}