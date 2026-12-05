//! CG10: the `sankasi_motion_v1` protocol (protocols/sankasi-motion-v1.xml), server side. Clients declare how their
//! surfaces come and go; wayland_socket hands the declarations to shell::retained.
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-motion-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-motion-v1.xml");
}
