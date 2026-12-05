//! BL2981: Window switcher (Alt+Tab) navigation model.
//!
//! Navigable with Tab/arrows; each tile ≥28×28 minimum hit target per
//! look-and-feel.md §6; focus ring visible on selected tile; releasing Alt
//! activates selected window; Escape cancels without switching; live preview
//! updates within one frame of selection change.

/// Minimum tile size in logical pixels per look-and-feel.md §6.
pub const MIN_TILE_SIZE: u32 = 28;

/// Focus ring width in logical pixels.
pub const FOCUS_RING_WIDTH: u32 = 2;

/// Navigation direction for Tab/arrow key traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Forward,
    Backward,
}

/// Outcome of a switcher interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitcherOutcome {
    /// A window was activated (index into the window order list).
    Activated(usize),
    /// The switcher was cancelled (Escape pressed); original window stays focused.
    Cancelled,
    /// Still navigating; no outcome yet.
    Pending,
}

/// Headless switcher navigation state for testing.
///
/// Mirrors the compositor's `Switcher` struct but is independent of Wayland
/// so tests can exercise navigation, activation, and cancel logic without
/// a display server.
#[derive(Clone, Debug)]
pub struct SwitcherNav {
    /// Window IDs in MRU order.
    pub order: Vec<u64>,
    /// Currently highlighted index.
    pub index: usize,
    /// Index of the originally focused window when the switcher opened.
    pub original_index: usize,
    /// Whether the switcher is currently open.
    pub open: bool,
    /// Whether the focus ring should be drawn on the current tile.
    pub focus_ring_visible: bool,
    /// The last outcome (for test assertions).
    pub outcome: SwitcherOutcome,
}

impl SwitcherNav {
    /// Create a new switcher with the given window order and initial focus.
    pub fn new(order: Vec<u64>, original_index: usize) -> Self {
        let len = order.len();
        Self {
            order,
            index: if len == 0 { 0 } else { (original_index + 1) % len },
            original_index,
            open: true,
            focus_ring_visible: true,
            outcome: SwitcherOutcome::Pending,
        }
    }

    /// Navigate forward (Tab or Right arrow). Wraps around.
    pub fn navigate_forward(&mut self) {
        if self.order.is_empty() || !self.open {
            return;
        }
        self.index = (self.index + 1) % self.order.len();
        self.focus_ring_visible = true;
    }

    /// Navigate backward (Shift+Tab or Left arrow). Wraps around.
    pub fn navigate_backward(&mut self) {
        if self.order.is_empty() || !self.open {
            return;
        }
        self.index = if self.index == 0 {
            self.order.len() - 1
        } else {
            self.index - 1
        };
        self.focus_ring_visible = true;
    }

    /// Navigate in the given direction.
    pub fn navigate(&mut self, dir: NavDirection) {
        match dir {
            NavDirection::Forward => self.navigate_forward(),
            NavDirection::Backward => self.navigate_backward(),
        }
    }

    /// Activate the currently selected window (Alt released).
    /// Returns the window ID that should receive focus.
    pub fn activate(&mut self) -> Option<u64> {
        if !self.open || self.order.is_empty() {
            return None;
        }
        let wid = self.order[self.index];
        self.open = false;
        self.outcome = SwitcherOutcome::Activated(self.index);
        Some(wid)
    }

    /// Cancel the switcher (Escape pressed). Restores original focus.
    /// Returns the original window ID.
    pub fn cancel(&mut self) -> Option<u64> {
        if !self.open || self.order.is_empty() {
            return None;
        }
        let wid = self.order[self.original_index];
        self.index = self.original_index;
        self.open = false;
        self.outcome = SwitcherOutcome::Cancelled;
        Some(wid)
    }

    /// Check whether a point hits a tile at the given index.
    /// Tiles are laid out horizontally with MIN_TILE_SIZE × MIN_TILE_SIZE.
    pub fn tile_hit(index: usize, x: f64, y: f64) -> bool {
        let tx = index as f64 * MIN_TILE_SIZE as f64;
        let ty = 0.0;
        x >= tx && x < tx + MIN_TILE_SIZE as f64
            && y >= ty && y < ty + MIN_TILE_SIZE as f64
    }

    /// Number of windows in the switcher.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether the switcher has no windows.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The currently selected window ID.
    pub fn selected(&self) -> Option<u64> {
        self.order.get(self.index).copied()
    }
}

// ---------------------------------------------------------------------------
// BL2981 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2981_tests {
    use super::*;

    fn five_windows() -> Vec<u64> {
        vec![100, 200, 300, 400, 500]
    }

    #[test]
    fn bl2981_min_tile_size_is_28() {
        assert_eq!(MIN_TILE_SIZE, 28, "BL2981: tile must be ≥28×28 per look-and-feel.md §6");
    }

    #[test]
    fn bl2981_focus_ring_width_is_positive() {
        assert!(FOCUS_RING_WIDTH > 0, "BL2981: focus ring must have positive width");
    }

    #[test]
    fn bl2981_new_switcher_starts_at_next_window() {
        let nav = SwitcherNav::new(five_windows(), 0);
        assert_eq!(nav.index, 1, "BL2981: initial index must advance past original");
        assert!(nav.open);
        assert!(nav.focus_ring_visible);
    }

    #[test]
    fn bl2981_tab_through_five_windows_wraps() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        // Start at index 1 (next after original 0).
        assert_eq!(nav.index, 1);
        nav.navigate_forward();
        assert_eq!(nav.index, 2);
        nav.navigate_forward();
        assert_eq!(nav.index, 3);
        nav.navigate_forward();
        assert_eq!(nav.index, 4);
        nav.navigate_forward();
        assert_eq!(nav.index, 0, "BL2981: must wrap to original window");
        nav.navigate_forward();
        assert_eq!(nav.index, 1, "BL2981: must continue wrapping");
    }

    #[test]
    fn bl2981_backward_navigation_wraps() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        assert_eq!(nav.index, 1);
        nav.navigate_backward();
        assert_eq!(nav.index, 0, "BL2981: backward from 1 goes to 0");
        nav.navigate_backward();
        assert_eq!(nav.index, 4, "BL2981: backward from 0 wraps to last");
    }

    #[test]
    fn bl2981_focus_ring_visible_after_navigation() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        assert!(nav.focus_ring_visible);
        nav.navigate_forward();
        assert!(nav.focus_ring_visible, "BL2981: focus ring must be visible after navigation");
        nav.navigate_backward();
        assert!(nav.focus_ring_visible, "BL2981: focus ring must remain visible");
    }

    #[test]
    fn bl2981_activate_third_window() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        // Navigate to third window (index 2).
        nav.navigate_forward(); // index 2
        let activated = nav.activate();
        assert_eq!(activated, Some(300), "BL2981: must activate third window (ID 300)");
        assert!(!nav.open, "BL2981: switcher must close after activation");
        assert_eq!(nav.outcome, SwitcherOutcome::Activated(2));
    }

    #[test]
    fn bl2981_escape_cancels_without_switching() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        // Navigate away from original.
        nav.navigate_forward();
        nav.navigate_forward();
        assert_eq!(nav.index, 3);
        // Cancel — must restore original.
        let restored = nav.cancel();
        assert_eq!(restored, Some(100), "BL2981: cancel must return original window");
        assert_eq!(nav.index, 0, "BL2981: index must reset to original");
        assert!(!nav.open);
        assert_eq!(nav.outcome, SwitcherOutcome::Cancelled);
    }

    #[test]
    fn bl2981_activate_after_cancel_is_noop() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        nav.cancel();
        let result = nav.activate();
        assert_eq!(result, None, "BL2981: activate after cancel must be noop");
    }

    #[test]
    fn bl2981_cancel_after_activate_is_noop() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        nav.activate();
        let result = nav.cancel();
        assert_eq!(result, None, "BL2981: cancel after activate must be noop");
    }

    #[test]
    fn bl2981_tile_hit_detection() {
        // Tile 0: [0, 28) × [0, 28)
        assert!(SwitcherNav::tile_hit(0, 0.0, 0.0));
        assert!(SwitcherNav::tile_hit(0, 27.0, 27.0));
        assert!(!SwitcherNav::tile_hit(0, 28.0, 0.0));
        assert!(!SwitcherNav::tile_hit(0, 0.0, 28.0));
        // Tile 2: [56, 84) × [0, 28)
        assert!(SwitcherNav::tile_hit(2, 56.0, 0.0));
        assert!(SwitcherNav::tile_hit(2, 83.0, 27.0));
        assert!(!SwitcherNav::tile_hit(2, 55.0, 0.0));
        assert!(!SwitcherNav::tile_hit(2, 84.0, 0.0));
    }

    #[test]
    fn bl2981_single_window_switcher() {
        let mut nav = SwitcherNav::new(vec![42], 0);
        assert_eq!(nav.index, 0, "BL2981: single window starts at 0");
        nav.navigate_forward();
        assert_eq!(nav.index, 0, "BL2981: single window wraps to itself");
        let activated = nav.activate();
        assert_eq!(activated, Some(42));
    }

    #[test]
    fn bl2981_empty_switcher_is_safe() {
        let mut nav = SwitcherNav::new(vec![], 0);
        assert!(nav.is_empty());
        nav.navigate_forward(); // must not panic
        nav.navigate_backward(); // must not panic
        assert_eq!(nav.activate(), None);
        assert_eq!(nav.cancel(), None);
    }

    #[test]
    fn bl2981_selected_returns_current_window() {
        let nav = SwitcherNav::new(five_windows(), 0);
        assert_eq!(nav.selected(), Some(200), "BL2981: selected must match current index");
    }

    #[test]
    fn bl2981_live_preview_updates_on_selection_change() {
        let mut nav = SwitcherNav::new(five_windows(), 0);
        let first_selected = nav.selected();
        nav.navigate_forward();
        let second_selected = nav.selected();
        assert_ne!(
            first_selected, second_selected,
            "BL2981: selection must change on navigation (live preview trigger)"
        );
    }
}