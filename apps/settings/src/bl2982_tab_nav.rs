//! BL2982: Settings app tab keyboard navigation.
//!
//! Tabs (General/Appearance/Sound/Network/Privacy/Apps/About) navigable with
//! Ctrl+Tab / Ctrl+Shift+Tab and left/right arrows when tab bar focused.
//! Each tab has visible 2-colour focus ring. Enter or Space activates tab.
//! Focus moves to first control in new pane within one frame (<=16 ms).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::Instant;

/// All settings tabs in display order.
pub const TABS: [&str; 7] = [
    "General",
    "Appearance",
    "Sound",
    "Network",
    "Privacy",
    "Apps",
    "About",
];

/// Focus ring thickness in pixels (2-colour ring per spec).
pub const FOCUS_RING_PX: u32 = 2;

/// Maximum allowed latency from focus change to first control activation (ms).
pub const MAX_FOCUS_LATENCY_MS: u64 = 16;

/// Key codes used for tab navigation.
pub const KEY_TAB: u32 = 15;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
pub const KEY_ENTER: u32 = 28;
pub const KEY_SPACE: u32 = 57;

/// Navigation direction for tab cycling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Forward,
    Backward,
}

/// Tab bar state machine for keyboard navigation.
#[derive(Clone, Debug)]
pub struct TabBar {
    /// Index of the currently active (displayed) tab.
    pub active_tab: usize,
    /// Index of the currently focused tab (for keyboard nav).
    pub focused_tab: usize,
    /// Whether the tab bar itself has keyboard focus.
    pub tab_bar_focused: bool,
    /// Timestamp when focus moved to a new tab (for latency measurement).
    pub focus_changed_at: Option<Instant>,
    /// Whether the first control in the new pane has been focused.
    pub pane_control_focused: bool,
}

impl TabBar {
    /// Create a new tab bar with General tab active and focused.
    pub fn new() -> Self {
        TabBar {
            active_tab: 0,
            focused_tab: 0,
            tab_bar_focused: false,
            focus_changed_at: None,
            pane_control_focused: true,
        }
    }

    /// Total number of tabs.
    pub fn tab_count(&self) -> usize {
        TABS.len()
    }

    /// The name of the currently active tab.
    pub fn active_tab_name(&self) -> &'static str {
        TABS[self.active_tab]
    }

    /// The name of the currently focused tab.
    pub fn focused_tab_name(&self) -> &'static str {
        TABS[self.focused_tab]
    }

    /// Move focus forward (Ctrl+Tab or Right arrow). Wraps around.
    pub fn focus_next(&mut self) {
        self.move_focus(NavDirection::Forward);
    }

    /// Move focus backward (Ctrl+Shift+Tab or Left arrow). Wraps around.
    pub fn focus_prev(&mut self) {
        self.move_focus(NavDirection::Backward);
    }

    /// Internal focus movement with wrap-around.
    fn move_focus(&mut self, dir: NavDirection) {
        let count = self.tab_count();
        if count == 0 {
            return;
        }
        self.focused_tab = match dir {
            NavDirection::Forward => (self.focused_tab + 1) % count,
            NavDirection::Backward => {
                if self.focused_tab == 0 {
                    count - 1
                } else {
                    self.focused_tab - 1
                }
            }
        };
        self.focus_changed_at = Some(Instant::now());
        self.pane_control_focused = false;
    }

    /// Activate the currently focused tab (Enter or Space).
    /// Returns true if the active tab changed.
    pub fn activate_focused(&mut self) -> bool {
        if self.focused_tab != self.active_tab {
            self.active_tab = self.focused_tab;
            self.focus_changed_at = Some(Instant::now());
            self.pane_control_focused = false;
            true
        } else {
            false
        }
    }

    /// Mark that the first control in the new pane has received focus.
    /// Call this after the UI has moved focus to the pane content.
    pub fn mark_pane_control_focused(&mut self) {
        self.pane_control_focused = true;
    }

    /// Measure the latency from focus change to pane control focus (ms).
    /// Returns None if no focus change has occurred or pane is already focused.
    pub fn focus_latency_ms(&self) -> Option<u64> {
        if self.pane_control_focused {
            return None;
        }
        self.focus_changed_at.map(|t| t.elapsed().as_millis() as u64)
    }

    /// Whether the focus-to-pane latency meets the budget (<=16 ms).
    pub fn latency_within_budget(&self) -> bool {
        match self.focus_latency_ms() {
            Some(ms) => ms <= MAX_FOCUS_LATENCY_MS,
            None => true, // already focused or no measurement
        }
    }

    /// Handle a key press event. Returns true if the key was consumed.
    ///  indicates whether Ctrl modifier is held.
    ///  indicates whether Shift modifier is held.
    pub fn handle_key(&mut self, keycode: u32, ctrl: bool, shift: bool) -> bool {
        if !self.tab_bar_focused && !(ctrl && keycode == KEY_TAB) {
            return false;
        }

        match keycode {
            KEY_TAB if ctrl && !shift => {
                self.focus_next();
                true
            }
            KEY_TAB if ctrl && shift => {
                self.focus_prev();
                true
            }
            KEY_RIGHT if self.tab_bar_focused => {
                self.focus_next();
                true
            }
            KEY_LEFT if self.tab_bar_focused => {
                self.focus_prev();
                true
            }
            KEY_ENTER | KEY_SPACE if self.tab_bar_focused => {
                self.activate_focused()
            }
            _ => false,
        }
    }

    /// Set whether the tab bar has keyboard focus.
    pub fn set_tab_bar_focused(&mut self, focused: bool) {
        self.tab_bar_focused = focused;
        if focused {
            self.focused_tab = self.active_tab;
        }
    }

    /// Whether a specific tab index has the focus ring visible.
    pub fn has_focus_ring(&self, tab_index: usize) -> bool {
        self.tab_bar_focused && tab_index == self.focused_tab
    }
}

impl Default for TabBar {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL2982 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2982_tests {
    use super::*;

    #[test]
    fn bl2982_seven_tabs_in_order() {
        assert_eq!(TABS.len(), 7, "BL2982: must have exactly 7 tabs");
        assert_eq!(TABS[0], "General");
        assert_eq!(TABS[1], "Appearance");
        assert_eq!(TABS[2], "Sound");
        assert_eq!(TABS[3], "Network");
        assert_eq!(TABS[4], "Privacy");
        assert_eq!(TABS[5], "Apps");
        assert_eq!(TABS[6], "About");
    }

    #[test]
    fn bl2982_focus_ring_is_2px() {
        assert_eq!(FOCUS_RING_PX, 2, "BL2982: focus ring must be 2 px");
    }

    #[test]
    fn bl2982_max_latency_is_16ms() {
        assert_eq!(MAX_FOCUS_LATENCY_MS, 16,
            "BL2982: focus-to-control latency must be <= 16 ms");
    }

    #[test]
    fn bl2982_starts_on_general_tab() {
        let tb = TabBar::new();
        assert_eq!(tb.active_tab, 0);
        assert_eq!(tb.active_tab_name(), "General");
    }

    #[test]
    fn bl2982_ctrl_tab_cycles_forward() {
        let mut tb = TabBar::new();
        // Ctrl+Tab through all 7 tabs
        for expected in 1..7 {
            assert!(tb.handle_key(KEY_TAB, true, false),
                "Ctrl+Tab must be consumed");
            assert_eq!(tb.focused_tab, expected,
                "BL2982: Ctrl+Tab must advance to tab {}", expected);
        }
        // Wrap around to General
        assert!(tb.handle_key(KEY_TAB, true, false));
        assert_eq!(tb.focused_tab, 0,
            "BL2982: Ctrl+Tab must wrap to General");
    }

    #[test]
    fn bl2982_ctrl_shift_tab_cycles_backward() {
        let mut tb = TabBar::new();
        // Ctrl+Shift+Tab from General wraps to About
        assert!(tb.handle_key(KEY_TAB, true, true),
            "Ctrl+Shift+Tab must be consumed");
        assert_eq!(tb.focused_tab, 6,
            "BL2982: Ctrl+Shift+Tab from General must go to About");
        // Continue backward
        assert!(tb.handle_key(KEY_TAB, true, true));
        assert_eq!(tb.focused_tab, 5, "must go to Apps");
    }

    #[test]
    fn bl2982_arrow_right_advances_when_focused() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        assert!(tb.handle_key(KEY_RIGHT, false, false),
            "Right arrow must be consumed when tab bar focused");
        assert_eq!(tb.focused_tab, 1, "must advance to Appearance");
    }

    #[test]
    fn bl2982_arrow_left_reverses_when_focused() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        tb.handle_key(KEY_RIGHT, false, false); // -> Appearance
        assert!(tb.handle_key(KEY_LEFT, false, false));
        assert_eq!(tb.focused_tab, 0, "must go back to General");
    }

    #[test]
    fn bl2982_enter_activates_focused_tab() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        tb.handle_key(KEY_RIGHT, false, false); // focus Appearance
        assert!(tb.handle_key(KEY_ENTER, false, false),
            "Enter must activate focused tab");
        assert_eq!(tb.active_tab, 1,
            "BL2982: Enter must switch pane to Appearance");
    }

    #[test]
    fn bl2982_space_activates_focused_tab() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        tb.handle_key(KEY_RIGHT, false, false);
        assert!(tb.handle_key(KEY_SPACE, false, false),
            "Space must activate focused tab");
        assert_eq!(tb.active_tab, 1);
    }

    #[test]
    fn bl2982_focus_ring_visible_only_on_focused_tab() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        assert!(tb.has_focus_ring(0), "General must have focus ring");
        assert!(!tb.has_focus_ring(1), "Appearance must not have focus ring");
        tb.handle_key(KEY_RIGHT, false, false);
        assert!(!tb.has_focus_ring(0), "General must lose focus ring");
        assert!(tb.has_focus_ring(1), "Appearance must gain focus ring");
    }

    #[test]
    fn bl2982_no_focus_ring_when_tab_bar_not_focused() {
        let tb = TabBar::new();
        assert!(!tb.has_focus_ring(0),
            "no focus ring when tab bar is not focused");
    }

    #[test]
    fn bl2982_keys_not_consumed_when_tab_bar_unfocused() {
        let mut tb = TabBar::new();
        // Without Ctrl, arrows should not be consumed when unfocused
        assert!(!tb.handle_key(KEY_RIGHT, false, false));
        assert!(!tb.handle_key(KEY_LEFT, false, false));
        assert!(!tb.handle_key(KEY_ENTER, false, false));
        // But Ctrl+Tab always works
        assert!(tb.handle_key(KEY_TAB, true, false));
    }

    #[test]
    fn bl2982_full_cycle_forward_and_back() {
        let mut tb = TabBar::new();
        // Ctrl+Tab forward through all tabs
        for i in 1..7 {
            tb.handle_key(KEY_TAB, true, false);
            assert_eq!(tb.focused_tab, i);
        }
        // Ctrl+Shift+Tab back through all tabs
        for i in (0..6).rev() {
            tb.handle_key(KEY_TAB, true, true);
            assert_eq!(tb.focused_tab, i,
                "BL2982: reverse must reach tab {}", i);
        }
        assert_eq!(tb.focused_tab, 0, "must return to General");
    }

    #[test]
    fn bl2982_activate_does_not_change_if_already_active() {
        let mut tb = TabBar::new();
        assert!(!tb.activate_focused(),
            "activating already-active tab must return false");
    }

    #[test]
    fn bl2982_set_tab_bar_focused_syncs_focus_to_active() {
        let mut tb = TabBar::new();
        tb.active_tab = 3; // Network
        tb.focused_tab = 0;
        tb.set_tab_bar_focused(true);
        assert_eq!(tb.focused_tab, 3,
            "BL2982: focusing tab bar must sync focus to active tab");
    }

    #[test]
    fn bl2982_pane_control_focus_tracking() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        tb.handle_key(KEY_RIGHT, false, false); // focus Appearance
        assert!(!tb.pane_control_focused,
            "pane control must not be focused after tab change");
        tb.mark_pane_control_focused();
        assert!(tb.pane_control_focused,
            "BL2982: pane control must be marked focused");
    }

    #[test]
    fn bl2982_latency_within_budget_immediately() {
        let mut tb = TabBar::new();
        tb.set_tab_bar_focused(true);
        tb.handle_key(KEY_RIGHT, false, false);
        // Immediately after focus change, latency should be ~0 ms
        assert!(tb.latency_within_budget(),
            "BL2982: immediate latency must be within 16 ms budget");
    }
}
