//! Theme generations, client side (docs/design/theme-generation.md; protocols/sankasi-theme-v1.xml, the compositor's copy is the same file).
//!
//! A window that takes part is told each generation of the look (palette, mode, accent, Reduce transparency, Reduce motion). It redraws with
//! the look it reads at that moment, and `Window::present` acks the generation after the commit; the compositor holds its own look and the
//! next frame until every client has acked (or one frame has passed), so every surface changes in one frame. An app only has to draw from the
//! theme it reads each frame: `Window::take_theme_generation` says when to read it again.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub mod proto {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-theme-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-theme-v1.xml");
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_protocol_file_is_the_same_in_the_toolkit_and_the_compositor() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-theme-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/protocols/sankasi-theme-v1.xml")).unwrap();
        assert_eq!(a, b);
    }
}
