//! BL3324: Top bar user menu full keyboard path.
//!
//! Enter opens the menu, arrows navigate items (Profile, Settings, Lock,
//! Switch User, Log Out), Escape closes. Each item has an accelerator
//! shown and announced ("Lock, Ctrl+Alt+L"). Destructive actions (Log Out)
//! require a confirmation dialog. Menu open uses fast token (140 ms) per
//! look-and-feel.md §9.

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Menu open/close animation: fast 140 ms per look-and-feel.md §9.
pub const MENU_OPEN_MS: u64 = 140;

/// Focus ring transition: instant 80 ms per look-and-feel.md §9.
pub const FOCUS_RING_MS: u64 = 80;

/// Confirmation dialog appear: base 220 ms per look-and-feel.md §9.
pub const CONFIRM_DIALOG_MS: u64 = 220;

// ---------------------------------------------------------------------------
// Menu items
// ---------------------------------------------------------------------------

/// A user menu item with its label, accelerator, and whether it requires
/// confirmation before executing.
#[derive(Clone, Debug, PartialEq)]
pub struct UserMenuItem {
    /// Display label (e.g., "Lock", "Log Out").
    pub label: &'static str,
    /// Accelerator string shown right-aligned and announced by screen readers
    /// (e.g., "Ctrl+Alt+L"). Empty string means no accelerator.
    pub accelerator: &'static str,
    /// Whether activating this item shows a confirmation dialog first.
    pub needs_confirm: bool,
    /// Whether this is a destructive action (rendered in danger colour).
    pub destructive: bool,
}

/// The ordered list of user menu items matching the shell's USER_ACTIONS.
pub const USER_MENU_ITEMS: &[UserMenuItem] = &[
    UserMenuItem {
        label: "Profile",
        accelerator: "",
        needs_confirm: false,
        destructive: false,
    },
    UserMenuItem {
        label: "Settings",
        accelerator: "",
        needs_confirm: false,
        destructive: false,
    },
    UserMenuItem {
        label: "Lock",
        accelerator: "Ctrl+Alt+L",
        needs_confirm: true,
        destructive: false,
    },
    UserMenuItem {
        label: "Switch User",
        accelerator: "",
        needs_confirm: true,
        destructive: false,
    },
    UserMenuItem {
        label: "Log Out",
        accelerator: "",
        needs_confirm: true,
        destructive: true,
    },
];

/// Number of items in the user menu.
pub const ITEM_COUNT: usize = USER_MENU_ITEMS.len();

// ---------------------------------------------------------------------------
// Keyboard navigation state
// ---------------------------------------------------------------------------

/// Tracks the keyboard navigation state of the user menu.
#[derive(Clone, Debug, PartialEq)]
pub struct UserMenuKeyboard {
    /// Whether the menu is currently open.
    pub open: bool,
    /// Index of the currently focused item (0-based).
    pub focused: usize,
    /// Whether a confirmation dialog is showing for the focused item.
    pub confirming: bool,
}

impl UserMenuKeyboard {
    /// Create a new closed menu state.
    pub fn new() -> Self {
        Self {
            open: false,
            focused: 0,
            confirming: false,
        }
    }

    /// Open the menu (Enter on the user button). Resets focus to first item.
    pub fn open_menu(&mut self) {
        self.open = true;
        self.focused = 0;
        self.confirming = false;
    }

    /// Close the menu (Escape). Clears confirmation state.
    pub fn close_menu(&mut self) {
        self.open = false;
        self.focused = 0;
        self.confirming = false;
    }

    /// Move focus down (ArrowDown). Wraps around. Returns the new focused index.
    pub fn move_down(&mut self) -> usize {
        if !self.open {
            return self.focused;
        }
        // If confirming, Escape cancels confirm rather than moving.
        if self.confirming {
            return self.focused;
        }
        self.focused = (self.focused + 1) % ITEM_COUNT;
        self.focused
    }

    /// Move focus up (ArrowUp). Wraps around. Returns the new focused index.
    pub fn move_up(&mut self) -> usize {
        if !self.open {
            return self.focused;
        }
        if self.confirming {
            return self.focused;
        }
        self.focused = if self.focused == 0 {
            ITEM_COUNT - 1
        } else {
            self.focused - 1
        };
        self.focused
    }

    /// Activate the focused item (Enter). If the item needs confirmation
    /// and no dialog is showing, opens the confirmation dialog and returns
    /// `ActivateResult::NeedsConfirm`. If already confirming or item doesn't
    /// need confirmation, returns `ActivateResult::Execute`.
    pub fn activate(&mut self) -> ActivateResult {
        if !self.open {
            return ActivateResult::None;
        }
        let item = &USER_MENU_ITEMS[self.focused];
        if item.needs_confirm && !self.confirming {
            self.confirming = true;
            ActivateResult::NeedsConfirm(item.label)
        } else if self.confirming {
            // Confirm the action.
            self.confirming = false;
            ActivateResult::Execute(item.label)
        } else {
            ActivateResult::Execute(item.label)
        }
    }

    /// Cancel the confirmation dialog (Escape while confirming).
    /// Returns true if a dialog was dismissed.
    pub fn cancel_confirm(&mut self) -> bool {
        if self.confirming {
            self.confirming = false;
            true
        } else {
            false
        }
    }

    /// Handle Escape key: cancels confirmation first, then closes menu.
    /// Returns what happened.
    pub fn handle_escape(&mut self) -> EscapeResult {
        if self.confirming {
            self.confirming = false;
            EscapeResult::CancelledConfirm
        } else if self.open {
            self.close_menu();
            EscapeResult::ClosedMenu
        } else {
            EscapeResult::None
        }
    }

    /// The currently focused menu item.
    pub fn focused_item(&self) -> &UserMenuItem {
        &USER_MENU_ITEMS[self.focused]
    }

    /// The accessible announcement for the focused item, including accelerator.
    pub fn focused_announcement(&self) -> String {
        let item = self.focused_item();
        if item.accelerator.is_empty() {
            item.label.to_string()
        } else {
            format!("{}, {}", item.label, item.accelerator)
        }
    }
}

impl Default for UserMenuKeyboard {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Result types
// ---------------------------------------------------------------------------

/// Result of pressing Enter on the focused item.
#[derive(Clone, Debug, PartialEq)]
pub enum ActivateResult {
    /// Nothing happened (menu not open).
    None,
    /// A confirmation dialog was opened for this item.
    NeedsConfirm(&'static str),
    /// The item's action should execute.
    Execute(&'static str),
}

/// Result of pressing Escape.
#[derive(Clone, Debug, PartialEq)]
pub enum EscapeResult {
    /// Nothing happened.
    None,
    /// A confirmation dialog was dismissed.
    CancelledConfirm,
    /// The menu was closed.
    ClosedMenu,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3324_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3324_menu_open_is_fast_140ms() {
        assert_eq!(
            MENU_OPEN_MS, 140,
            "BL3324: menu open must use fast (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3324_focus_ring_is_instant_80ms() {
        assert_eq!(FOCUS_RING_MS, 80);
    }

    #[test]
    fn bl3324_confirm_dialog_is_base_220ms() {
        assert_eq!(CONFIRM_DIALOG_MS, 220);
    }

    // -- Menu items -------------------------------------------------------

    #[test]
    fn bl3324_item_count_is_five() {
        assert_eq!(ITEM_COUNT, 5);
    }

    #[test]
    fn bl3324_items_have_correct_labels() {
        assert_eq!(USER_MENU_ITEMS[0].label, "Profile");
        assert_eq!(USER_MENU_ITEMS[1].label, "Settings");
        assert_eq!(USER_MENU_ITEMS[2].label, "Lock");
        assert_eq!(USER_MENU_ITEMS[3].label, "Switch User");
        assert_eq!(USER_MENU_ITEMS[4].label, "Log Out");
    }

    #[test]
    fn bl3324_lock_has_accelerator() {
        assert_eq!(USER_MENU_ITEMS[2].accelerator, "Ctrl+Alt+L");
    }

    #[test]
    fn bl3324_log_out_is_destructive() {
        assert!(USER_MENU_ITEMS[4].destructive);
    }

    #[test]
    fn bl3324_profile_and_settings_no_confirm() {
        assert!(!USER_MENU_ITEMS[0].needs_confirm);
        assert!(!USER_MENU_ITEMS[1].needs_confirm);
    }

    #[test]
    fn bl3324_lock_switch_logout_need_confirm() {
        assert!(USER_MENU_ITEMS[2].needs_confirm);
        assert!(USER_MENU_ITEMS[3].needs_confirm);
        assert!(USER_MENU_ITEMS[4].needs_confirm);
    }

    // -- Keyboard navigation: open/close ----------------------------------

    #[test]
    fn bl3324_initially_closed() {
        let kb = UserMenuKeyboard::new();
        assert!(!kb.open);
        assert!(!kb.confirming);
    }

    #[test]
    fn bl3324_enter_opens_menu() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        assert!(kb.open);
        assert_eq!(kb.focused, 0);
    }

    #[test]
    fn bl3324_escape_closes_menu() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        let result = kb.handle_escape();
        assert_eq!(result, EscapeResult::ClosedMenu);
        assert!(!kb.open);
    }

    #[test]
    fn bl3324_escape_when_closed_does_nothing() {
        let mut kb = UserMenuKeyboard::new();
        let result = kb.handle_escape();
        assert_eq!(result, EscapeResult::None);
    }

    // -- Arrow navigation -------------------------------------------------

    #[test]
    fn bl3324_arrow_down_moves_focus() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        assert_eq!(kb.move_down(), 1);
        assert_eq!(kb.move_down(), 2);
        assert_eq!(kb.move_down(), 3);
        assert_eq!(kb.move_down(), 4);
    }

    #[test]
    fn bl3324_arrow_down_wraps() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        for _ in 0..ITEM_COUNT {
            kb.move_down();
        }
        assert_eq!(kb.focused, 0, "BL3324: ArrowDown must wrap around");
    }

    #[test]
    fn bl3324_arrow_up_moves_focus() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 3;
        assert_eq!(kb.move_up(), 2);
        assert_eq!(kb.move_up(), 1);
    }

    #[test]
    fn bl3324_arrow_up_wraps() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        assert_eq!(kb.focused, 0);
        assert_eq!(kb.move_up(), ITEM_COUNT - 1);
    }

    #[test]
    fn bl3324_arrows_do_nothing_when_closed() {
        let mut kb = UserMenuKeyboard::new();
        kb.move_down();
        assert_eq!(kb.focused, 0);
        kb.move_up();
        assert_eq!(kb.focused, 0);
    }

    // -- Activation and confirmation --------------------------------------

    #[test]
    fn bl3324_activate_profile_executes_directly() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        // Profile is at index 0, no confirm needed.
        let result = kb.activate();
        assert_eq!(result, ActivateResult::Execute("Profile"));
        assert!(!kb.confirming);
    }

    #[test]
    fn bl3324_activate_lock_shows_confirm() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 2; // Lock
        let result = kb.activate();
        assert_eq!(result, ActivateResult::NeedsConfirm("Lock"));
        assert!(kb.confirming);
    }

    #[test]
    fn bl3324_confirm_then_execute() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 4; // Log Out
        let r1 = kb.activate();
        assert_eq!(r1, ActivateResult::NeedsConfirm("Log Out"));
        assert!(kb.confirming);

        let r2 = kb.activate();
        assert_eq!(r2, ActivateResult::Execute("Log Out"));
        assert!(!kb.confirming);
    }

    #[test]
    fn bl3324_activate_when_closed_returns_none() {
        let mut kb = UserMenuKeyboard::new();
        let result = kb.activate();
        assert_eq!(result, ActivateResult::None);
    }

    // -- Escape during confirmation ---------------------------------------

    #[test]
    fn bl3324_escape_cancels_confirm_first() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 4; // Log Out
        kb.activate(); // Opens confirm dialog
        assert!(kb.confirming);

        let result = kb.handle_escape();
        assert_eq!(result, EscapeResult::CancelledConfirm);
        assert!(!kb.confirming);
        assert!(kb.open, "BL3324: menu stays open after cancelling confirm");
    }

    #[test]
    fn bl3324_second_escape_closes_menu() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 4;
        kb.activate(); // Opens confirm
        kb.handle_escape(); // Cancels confirm
        let result = kb.handle_escape(); // Closes menu
        assert_eq!(result, EscapeResult::ClosedMenu);
        assert!(!kb.open);
    }

    #[test]
    fn bl3324_cancel_confirm_method() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 2;
        kb.activate();
        assert!(kb.cancel_confirm());
        assert!(!kb.confirming);
        assert!(!kb.cancel_confirm()); // No dialog to cancel
    }

    // -- Arrows blocked during confirmation -------------------------------

    #[test]
    fn bl3324_arrows_blocked_during_confirm() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 4;
        kb.activate(); // Opens confirm for Log Out
        assert!(kb.confirming);

        let prev = kb.focused;
        kb.move_down();
        assert_eq!(kb.focused, prev, "BL3324: arrows must not move during confirm");
        kb.move_up();
        assert_eq!(kb.focused, prev);
    }

    // -- Accessible announcements -----------------------------------------

    #[test]
    fn bl3324_announcement_with_accelerator() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 2; // Lock
        assert_eq!(kb.focused_announcement(), "Lock, Ctrl+Alt+L");
    }

    #[test]
    fn bl3324_announcement_without_accelerator() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 0; // Profile
        assert_eq!(kb.focused_announcement(), "Profile");
    }

    #[test]
    fn bl3324_announcement_for_log_out() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 4; // Log Out
        assert_eq!(kb.focused_announcement(), "Log Out");
    }

    // -- Full workflow: Enter → arrow to Log Out → Enter → confirm → Esc --

    #[test]
    fn bl3324_full_workflow_logout_confirm_escape() {
        let mut kb = UserMenuKeyboard::new();

        // Step 1: Open user menu with Enter.
        kb.open_menu();
        assert!(kb.open);
        assert_eq!(kb.focused, 0);

        // Step 2: Arrow down to Log Out (index 4).
        for _ in 0..4 {
            kb.move_down();
        }
        assert_eq!(kb.focused, 4);
        assert_eq!(kb.focused_item().label, "Log Out");

        // Step 3: Press Enter — verify confirmation dialog appears.
        let result = kb.activate();
        assert_eq!(
            result,
            ActivateResult::NeedsConfirm("Log Out"),
            "BL3324: Log Out must show confirmation dialog"
        );
        assert!(kb.confirming);

        // Step 4: Press Escape — verify menu stays open, confirm dismissed.
        let esc = kb.handle_escape();
        assert_eq!(esc, EscapeResult::CancelledConfirm);
        assert!(!kb.confirming);
        assert!(kb.open);

        // Step 5: Press Escape again — verify menu closes.
        let esc2 = kb.handle_escape();
        assert_eq!(esc2, EscapeResult::ClosedMenu);
        assert!(!kb.open);
    }

    // -- Full workflow: open, navigate all items, verify announcements ----

    #[test]
    fn bl3324_full_workflow_navigate_all_items() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();

        let expected = vec![
            "Profile",
            "Settings",
            "Lock, Ctrl+Alt+L",
            "Switch User",
            "Log Out",
        ];

        for (i, exp) in expected.iter().enumerate() {
            assert_eq!(
                kb.focused_announcement(),
                *exp,
                "BL3324: item {} announcement mismatch",
                i
            );
            if i < expected.len() - 1 {
                kb.move_down();
            }
        }
    }

    // -- Full workflow: confirm and execute Lock --------------------------

    #[test]
    fn bl3324_full_workflow_lock_confirm_execute() {
        let mut kb = UserMenuKeyboard::new();
        kb.open_menu();
        kb.focused = 2; // Lock

        let r1 = kb.activate();
        assert_eq!(r1, ActivateResult::NeedsConfirm("Lock"));

        let r2 = kb.activate();
        assert_eq!(r2, ActivateResult::Execute("Lock"));
        assert!(!kb.confirming);
    }
}