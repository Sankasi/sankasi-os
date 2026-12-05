//! Sheaf transitions: a client declares an unfurl or a gather once with `sankasi_transition_v1`
//! (protocols/sankasi-transition-v1.xml; the compositor's copy is the same file, a test keeps them equal) and the compositor
//! plays it on its own clock, so the client commits only at the start and at the end (docs/design/sheaf-transition-protocol.md).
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-transition-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-transition-v1.xml");
}

/// The token of the sheaf phase a direction plays.
pub fn token(unfurl: bool) -> &'static str {
    if unfurl { "sheaf.unfurl" } else { "sheaf.gather" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toolkit_copy_of_the_protocol_is_the_compositors() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-transition-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/protocols/sankasi-transition-v1.xml")).unwrap();
        assert_eq!(a, b, "copy compositor/protocols/sankasi-transition-v1.xml to crates/sankasi-toolkit/protocols");
    }

    #[test]
    fn the_protocol_names_the_two_sheaf_phases_and_the_card_cap() {
        let xml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-transition-v1.xml")).unwrap();
        for needle in ["sankasi_transition_manager_v1", "create_transition", "set_card", "retarget", "name=\"done\"", "name=\"started\""] {
            assert!(xml.contains(needle), "{needle}");
        }
        assert_eq!((token(true), token(false)), ("sheaf.unfurl", "sheaf.gather"));
    }
}
