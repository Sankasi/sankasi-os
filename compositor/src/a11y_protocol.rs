//! DG15 and DG16: the `sankasi_a11y_v1` protocol (protocols/sankasi-a11y-v1.xml), server side. Every surface gives its
//! accessibility tree or says it has none; the desktop's trusted surfaces inspect the screen (inspect.rs builds the
//! report, wayland_socket hands it the declarations).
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-a11y-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-a11y-v1.xml");
}
