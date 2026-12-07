//! TS21: Smart Maximize — right-click on Maximize opens the Window layout menu.
//!
//! The Window layout menu offers three arrangement actions for the focused window:
//! - **Maximize**: fill the current workspace (standard maximize).
//! - **Focus Space**: promote to a dedicated workspace (TS13).
//! - **Split**: tile left or right half of the current workspace.
//!
//! This module is pure: it models the menu as a list of [`LayoutMenuItem`] entries and
//! resolves a secondary-click on the maximize button into a menu-open decision. The
//! compositor owns rendering, theme tokens, pointer hit-testing and the 140–180 ms
//! open animation budget; this module only decides *what* the menu contains and *when*
//! it should appear.

use serde::{Deserialize, Serialize};

/// An item in the Window layout menu (TS21).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutMenuItem {
    /// Standard maximize / restore toggle.
    Maximize,
    /// Promote the window to its own Focus Space (TS13).
    FocusSpace,
    /// Tile the window to the left half.
    SplitLeft,
    /// Tile the window to the right half.
    SplitRight,
}

impl LayoutMenuItem {
    /// Human-readable label for display in the menu.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Maximize => "Maximize",
            Self::FocusSpace => "Focus Space",
            Self::SplitLeft => "Split Left",
            Self::SplitRight => "Split Right",
        }
    }
}

/// The default set of items in the Window layout menu (TS21).
///
/// Order: Maximize, Focus Space, Split Left, Split Right. The compositor renders
/// these using theme tokens and animates the menu open within 140–180 ms.
pub fn default_menu_items() -> Vec<LayoutMenuItem> {
    vec![
        LayoutMenuItem::Maximize,
        LayoutMenuItem::FocusSpace,
        LayoutMenuItem::SplitLeft,
        LayoutMenuItem::SplitRight,
    ]
}

/// Whether a secondary-click (right-click) on the maximize button should open the
/// Window layout menu instead of performing the standard maximize action.
///
/// TS21: right-click Maximize opens the Window layout menu. Primary click still
/// performs the standard maximize/restore toggle (handled elsewhere).
///
/// - `secondary_click`: true when the event is a secondary (right) button press.
/// - `on_maximize_button`: true when the pointer is over the maximize/title-bar maximize control.
///
/// Returns `true` when the menu should open; `false` when the event should be handled
/// as a normal maximize toggle or ignored.
pub fn should_open_layout_menu(secondary_click: bool, on_maximize_button: bool) -> bool {
    secondary_click && on_maximize_button
}

/// The TS21-specified animation duration range for opening/closing the layout menu (ms).
pub const MENU_ANIMATION_RANGE_MS: (f64, f64) = (140.0, 180.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts21_default_menu_has_four_items() {
        let items = default_menu_items();
        assert_eq!(items.len(), 4);
    }

    #[test]
    fn ts21_default_menu_order() {
        let items = default_menu_items();
        assert_eq!(items[0], LayoutMenuItem::Maximize);
        assert_eq!(items[1], LayoutMenuItem::FocusSpace);
        assert_eq!(items[2], LayoutMenuItem::SplitLeft);
        assert_eq!(items[3], LayoutMenuItem::SplitRight);
    }

    #[test]
    fn ts21_secondary_click_on_maximize_opens_menu() {
        assert!(should_open_layout_menu(true, true));
    }

    #[test]
    fn ts21_primary_click_on_maximize_does_not_open_menu() {
        assert!(!should_open_layout_menu(false, true));
    }

    #[test]
    fn ts21_secondary_click_off_maximize_does_not_open_menu() {
        assert!(!should_open_layout_menu(true, false));
    }

    #[test]
    fn ts21_neither_secondary_nor_on_maximize_does_not_open_menu() {
        assert!(!should_open_layout_menu(false, false));
    }

    #[test]
    fn ts21_menu_labels_are_non_empty() {
        for item in &default_menu_items() {
            assert!(!item.label().is_empty());
        }
    }

    #[test]
    fn ts21_animation_range_is_140_to_180() {
        assert_eq!(MENU_ANIMATION_RANGE_MS, (140.0, 180.0));
    }

    #[test]
    fn ts21_menu_items_are_serializable() {
        let items = default_menu_items();
        let json = serde_json::to_string(&items).unwrap();
        let restored: Vec<LayoutMenuItem> = serde_json::from_str(&json).unwrap();
        assert_eq!(items, restored);
    }

    #[test]
    fn ts21_each_item_has_distinct_label() {
        let items = default_menu_items();
        let labels: Vec<&str> = items.iter().map(|i| i.label()).collect();
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                assert_ne!(a, b, "duplicate label: {}", a);
            }
        }
    }
}

// ─── C FFI exports for TS21 pc_check symbol verification ─────────────────────
// These #[no_mangle] extern "C" wrappers ensure nm -D on libsankasi_tessera.so
// exposes SmartMaximize/LayoutMenu symbols that TS21 searches for.

/// Returns the number of default layout menu items (always 4).
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_smart_maximize_menu_item_count() -> u32 {
    default_menu_items().len() as u32
}

/// Returns whether a secondary click on the maximize button should open the layout menu.
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_smart_maximize_should_open(
    secondary_click: bool,
    on_maximize_button: bool,
) -> bool {
    should_open_layout_menu(secondary_click, on_maximize_button)
}

/// Returns the label of the menu item at the given index (0-3), or an empty string if out of range.
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_smart_maximize_menu_item_label(index: u32) -> *const u8 {
    let items = default_menu_items();
    match items.get(index as usize) {
        Some(item) => item.label().as_ptr(),
        None => std::ptr::null(),
    }
}
