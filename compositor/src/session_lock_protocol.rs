//! BL121: ext-session-lock-v1 protocol server implementation.
//!
//! Generated from the official protocol XML at
//! https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-session-lock/ext-session-lock-v1.xml
//!
//! This protocol allows external lock screen clients (swaylock, gtklock, etc.)
//! to lock the session. The compositor bridges lock/unlock requests to its
//! internal SessionLockState so that all existing lock-screen rendering, input
//! gating, and idle-lock logic continue to work unchanged.
#![allow(
 non_upper_case_globals,
 non_camel_case_types,
 unused_imports,
 missing_docs,
 clippy::all
)]

pub mod server {
 use wayland_server;
 use wayland_server::protocol::*;
 pub mod __interfaces {
 use wayland_server::protocol::__interfaces::*;
 wayland_scanner::generate_interfaces!("protocols/ext-session-lock-v1.xml");
 }
 use self::__interfaces::*;
 wayland_scanner::generate_server_code!("protocols/ext-session-lock-v1.xml");
}