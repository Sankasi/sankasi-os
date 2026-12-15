//! Sankasi polkit authentication agent.
//!
//! polkitd asks the agent registered for a session to authenticate the user whenever an action needs
//! it (PackageKit installs from the Store, `pkexec`, ...). The agent shows a themed password dialog,
//! checks the password through polkit's own setuid helper (`polkit-agent-helper-1`, which speaks PAM
//! and reports back to polkitd itself), and answers `BeginAuthentication`.
//!
//! - [`protocol`]: the helper's line protocol, parsed.
//! - [`dialog`]: the dialog's state machine (typing, submit, wrong password, cancel), pure and tested.
//! - [`helper`]: runs the helper (the real one, or a scripted one in tests).
//! - [`agent`]: the `org.freedesktop.PolicyKit1.AuthenticationAgent` D-Bus object and registration.
//! - [`ui`]: drawing the dialog with theme tokens.

pub mod agent;
pub mod dialog;
pub mod helper;
pub mod keyring;
pub mod keyring_ui;
pub mod layer;
pub mod protocol;
pub mod session_end;
pub mod ui;

#[cfg(test)]
mod bl2178_tests;
#[cfg(test)]
mod bl3251_tests;
#[cfg(test)]
mod bl3523_tests;
#[cfg(test)]
mod bl5172_tests;
#[cfg(test)]
mod bl5174_tests;
