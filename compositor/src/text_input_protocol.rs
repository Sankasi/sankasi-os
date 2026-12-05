//! OR13: text-input-v3 protocol (from wayland-protocols crate), server side.
//!
//! The `zwp_text_input_v3` interface lets clients declare text input focus, surrounding
//! text, cursor rectangle, and content type hints so the compositor can route IME
//! preedit and commit events to the correct surface.
//!
//! ## Design reference
//! Orbit §11.2: text input routed to focused window's input context after keyboard
//! layout resolved.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub use wayland_protocols::wp::text_input::zv3::server as text_input_v3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or13_text_input_v3_server_types_exist() {
        // Verify the generated server types are accessible.
        // ZwpTextInputV3 is the main interface; ZwpTextInputManagerV3 is the global.
        let _ = std::any::type_name::<text_input_v3::zwp_text_input_v3::ZwpTextInputV3>();
        let _ = std::any::type_name::<
            text_input_v3::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        >();
    }

    #[test]
    fn or13_text_input_v3_request_enum_exists() {
        // The Request enum covers all client→compositor messages.
        let _ = std::any::type_name::<text_input_v3::zwp_text_input_v3::Request>();
    }

    #[test]
    fn or13_text_input_v3_event_enum_exists() {
        // The Event enum covers all compositor→client messages.
        let _ = std::any::type_name::<text_input_v3::zwp_text_input_v3::Event>();
    }

    #[test]
    fn or13_text_input_v3_content_hint_and_purpose_enums() {
        // Content hint and purpose enums drive IME behaviour (§11.2).
        let _ = std::any::type_name::<text_input_v3::zwp_text_input_v3::ContentHint>();
        let _ = std::any::type_name::<text_input_v3::zwp_text_input_v3::ContentPurpose>();
    }
}
