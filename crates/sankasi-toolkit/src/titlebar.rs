//! Unified title bar: an app draws its header row (search, tabs, view toggles) into the window's 28 px title row with
//! `sankasi_titlebar_v1` (protocols/sankasi-titlebar-v1.xml; the compositor's copy is the same file). The surface then includes the row;
//! the compositor draws the three round buttons over its corner and nothing else of a title bar, and the app keeps clear of the
//! `inset` it was told on the buttons' side. A press on an empty part of the row is the app's: it starts the window move
//! (`Window::begin_window_move`) and, on a double click, toggles maximise (`Window::request_maximized`).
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-titlebar-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/sankasi-titlebar-v1.xml");
}

/// The side of the title row the round buttons stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What the compositor said about the buttons (`buttons` event): the side, the width to keep clear, the row's height. All in logical px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    pub side: Side,
    pub inset: u32,
    pub row_height: u32,
}

impl Default for Buttons {
    /// What the compositor says unless told otherwise (buttons at the left, 96 px kept clear, a 28 px row): used until its first event.
    fn default() -> Self {
        Buttons { side: Side::Left, inset: 96, row_height: 28 }
    }
}

/// The two stretches of a title row of `width` px that the app lays its content out in: `(left_pad, right_pad)`, the room kept clear of the
/// buttons on their side plus the app's own `edge` margin on the other.
pub fn content_pads(b: Buttons, edge: u32) -> (u32, u32) {
    match b.side {
        Side::Left => (b.inset, edge),
        Side::Right => (edge, b.inset),
    }
}

/// The rectangle (x, y, width, height) of the row an app may draw its content in, for a row `width` px wide.
pub fn content_rect(b: Buttons, width: u32, edge: u32) -> (u32, u32, u32, u32) {
    let (l, r) = content_pads(b, edge);
    (l, 0, width.saturating_sub(l + r), b.row_height)
}

/// Whether a point (x, y) of the row is on the compositor's buttons (the zone `inset` wide on their side): the app does not take a press there.
pub fn on_buttons(b: Buttons, width: u32, x: i32, y: i32) -> bool {
    if y < 0 || y >= b.row_height as i32 {
        return false;
    }
    match b.side {
        Side::Left => x >= 0 && x < b.inset as i32,
        Side::Right => x >= width as i32 - b.inset as i32 && x < width as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_keeps_clear_of_the_buttons_on_their_side() {
        let b = Buttons { side: Side::Left, inset: 72, row_height: 28 };
        assert_eq!(content_rect(b, 1000, 12), (72, 0, 916, 28));
        let r = Buttons { side: Side::Right, ..b };
        assert_eq!(content_rect(r, 1000, 12), (12, 0, 916, 28));
        assert!(on_buttons(b, 1000, 30, 10) && !on_buttons(b, 1000, 80, 10) && !on_buttons(b, 1000, 30, 40));
        assert!(on_buttons(r, 1000, 960, 10) && !on_buttons(r, 1000, 900, 10));
    }

    #[test]
    fn the_protocol_file_is_the_compositors() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-titlebar-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../compositor/protocols/sankasi-titlebar-v1.xml")).unwrap();
        assert_eq!(a, b);
    }
}
