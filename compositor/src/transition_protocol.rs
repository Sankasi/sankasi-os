//! BL1778: the `sankasi_transition_v1` protocol (protocols/sankasi-transition-v1.xml), server side: a client declares a sheaf
//! transition once and the compositor plays it (docs/design/sheaf-transition-protocol.md).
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-transition-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-transition-v1.xml");
}
