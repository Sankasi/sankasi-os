//! OR13: input-method-v2 protocol (from wayland-protocols-misc crate), server side.
//!
//! The `zwp_input_method_v2` interface lets an input method (e.g. fcitx5) connect to
//! the compositor, receive text-input context activation, send preedit strings and
//! commit text back to the focused client.
//!
//! ## Design reference
//! Orbit §11.2: IME bridge between text-input-v3 clients and the system input method.
//! Orbit §11.4: secure input — observation taps refused when active.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub use wayland_protocols_misc::zwp_input_method_v2::server as input_method_v2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or13_input_method_v2_server_types_exist() {
        // ZwpInputMethodV2 is the main per-client interface.
        let _ = std::any::type_name::<input_method_v2::zwp_input_method_v2::ZwpInputMethodV2>();
        // ZwpInputMethodManagerV2 is the global that creates per-seat instances.
        let _ = std::any::type_name::<
            input_method_v2::zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
        >();
        // ZwpInputMethodKeyboardGrabV2 carries key events to the IME.
        let _ = std::any::type_name::<
            input_method_v2::zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2,
        >();
    }

    #[test]
    fn or13_input_method_v2_request_enum_exists() {
        let _ = std::any::type_name::<input_method_v2::zwp_input_method_v2::Request>();
    }

    #[test]
    fn or13_input_method_v2_event_enum_exists() {
        let _ = std::any::type_name::<input_method_v2::zwp_input_method_v2::Event>();
    }

    #[test]
    fn or13_input_method_v2_popup_surface_type_exists() {
        // The popup surface lets the IME show candidate windows anchored to the cursor.
        let _ = std::any::type_name::<
            input_method_v2::zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2,
        >();
    }
}
