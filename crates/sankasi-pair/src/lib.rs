//! BL10090: Sankasi Paired PCs — a client (the test machine/the test laptop/PC5) running apps that live on a host as normal native
//! windows.
//!
//! The owner's words on 18 Dec were "lets develop this cloud", and the coordinator's proof was that waypipe
//! over ssh already shows the build host's Text Editor as a window on the test machine. What that proof did not do is make it safe,
//! repeatable or explainable. This crate is the part of the MVP that is not a window:
//!
//! - [`code`]: the 6-digit code the host shows. Short-lived, single-use, and it locks after a few wrong
//!   guesses, because it is the only thing the host checks before handing out access.
//! - [`keys`]: the key a paired client gets and the forced command that restricts it. A paired key can ask the
//!   host to run an app and nothing else; [`keys::is_restricted`] and [`keys::ParsedLine::is_paired_line`] are
//!   what keep a bare, default-allow key line from ever being treated as a pairing.
//! - [`desktop`]: the host's applications, read from its `.desktop` files, with the id, command, field-code
//!   information and icon a remote window needs. This is the source of the "real icon from the host's
//!   .desktop file" the row asks for.
//! - [`registry`]: the paired hosts a client keeps, written atomically at mode 0600.
//! - [`launch`]: the waypipe plan. Its own D-Bus session, the renderer per attempt, the ssh options that make a
//!   dropped link recoverable, and the fallback from the dmabuf path to the software renderer when the remote
//!   app dies with a signal.
//! - [`load`]: the host's load report behind Settings > Paired Computers' per-host CPU/RAM line (BL10091).
//! - [`latency`]: the round-trip probe behind Settings > Paired Computers' "test latency".
//! - [`remote`]: the host's application list as a cache the launcher and Spotlight read, so opening the launcher
//!   never starts an ssh session; the cache carries the "on <host>" badge and the app's real icon.
//!
//! The host side is deliberately not here. The row requires it to work on plain Debian with only waypipe and
//! openssh installed, so it is a POSIX shell script — `tools/sankasi-pair-host-setup.sh` — rather than a binary
//! that has to be packaged and installed on every machine the maintainers wants to pair with.
//!
//! What is still open, and is not claimed by this crate: the double traffic-light row on remote windows is a
//! compositor-side change, and the pairing and launch tests need a second machine. the test machine had no route from the
//! build host on 18 Dec, so those run as a the test machine check.
pub mod code;
pub mod desktop;
pub mod keys;
pub mod latency;
pub mod load;
pub mod launch;
pub mod registry;
pub mod remote;

pub use code::{Challenge, Verdict};
pub use desktop::RemoteApp;
pub use keys::{Line as AuthorizedKeysLine, ParsedLine};
pub use launch::{GpuMode, LaunchPlan, SshTarget};
pub use load::HostLoad;
pub use registry::{PairedHost, Registry};
pub use remote::{HostApps, RemoteEntry};