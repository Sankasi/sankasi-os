//! BL90: wp_single_pixel_buffer_v1 protocol (protocols/wp-single-pixel-buffer-v1.xml), server side.
//! Allows clients to create a 1×1 pixel buffer that the compositor scales via viewporter.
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
        wayland_scanner::generate_interfaces!("protocols/wp-single-pixel-buffer-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/wp-single-pixel-buffer-v1.xml");
}