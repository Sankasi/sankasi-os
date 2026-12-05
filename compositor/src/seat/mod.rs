//! Seat management, clipboard and drag-and-drop (row 869).
//!
//! ## Contract
//! - Owns: seat creation, clipboard selection state, DnD offer negotiation,
//!   cursor theme loading, pointer constraint tracking.
//! - Receives: input events from backend, client requests via wl_data_device.
//! - Must write: `state.clipboard`, `state.dnd` on selection changes.
//! - Must NOT: render directly, own GPU buffers, drive the event loop.
//!
//! ## Design reference
//! - docs/own-shell/seat-clipboard-cursor-design.md §3-4 (Seat, Clipboard)

pub mod clipboard;
pub mod takeover;
/// BL3190: Rich image clipboard — image/png and image/svg+xml with paste targets and history.
mod bl3190_rich_clipboard;
pub mod cursor;
pub mod dnd;
pub mod pointer_constraint;
pub mod themed;

use tracing::info;

/// Seat manager handling single-seat default configuration.
pub struct SeatManager {
    /// Seat name advertised to clients (always "seat0" for single-seat).
    pub name: String,
    /// Whether keyboard capability is present.
    pub has_keyboard: bool,
    /// Whether pointer capability is present.
    pub has_pointer: bool,
    /// Whether touch capability is present.
    pub has_touch: bool,
}

impl SeatManager {
    /// Create a new seat manager with default single-seat configuration.
    pub fn new() -> Self {
        info!("seat manager initialized: seat0");
        Self {
            name: "seat0".to_string(),
            has_keyboard: true,
            has_pointer: true,
            has_touch: false,
        }
    }

    /// Update capabilities based on device hotplug events.
    pub fn update_capabilities(&mut self, keyboard: bool, pointer: bool, touch: bool) {
        self.has_keyboard = keyboard;
        self.has_pointer = pointer;
        self.has_touch = touch;
        info!(keyboard, pointer, touch, "seat capabilities updated");
    }

    /// Get the wl_seat.capabilities bitmask for protocol advertisement.
    pub fn capabilities_bits(&self) -> u32 {
        let mut bits: u32 = 0;
        if self.has_keyboard {
            bits |= 1; // WL_SEAT_CAPABILITY_KEYBOARD
        }
        if self.has_pointer {
            bits |= 2; // WL_SEAT_CAPABILITY_POINTER
        }
        if self.has_touch {
            bits |= 4; // WL_SEAT_CAPABILITY_TOUCH
        }
        bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_seat_has_keyboard_and_pointer() {
        let mgr = SeatManager::new();
        assert_eq!(mgr.name, "seat0");
        assert!(mgr.has_keyboard);
        assert!(mgr.has_pointer);
        assert!(!mgr.has_touch);
    }

    #[test]
    fn capabilities_bits_reflect_state() {
        let mgr = SeatManager::new();
        assert_eq!(mgr.capabilities_bits(), 3); // keyboard + pointer
    }

    #[test]
    fn update_capabilities_changes_state() {
        let mut mgr = SeatManager::new();
        mgr.update_capabilities(false, true, true);
        assert!(!mgr.has_keyboard);
        assert!(mgr.has_pointer);
        assert!(mgr.has_touch);
        assert_eq!(mgr.capabilities_bits(), 6); // pointer + touch
    }
}
pub mod clip_history;
/// BL1827: the emoji picker and its generated Unicode table (tools/gen-emoji-table.py).
pub mod emoji_data;
pub mod emoji_picker;
/// BL1826: the format Settings and the compositor share for the clipboard history controls (one file, built into both).
#[path = "../../../apps/settings/src/clipboard_ctl.rs"]
pub mod clip_ctl;
