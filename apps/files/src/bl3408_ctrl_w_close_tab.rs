//! BL3408: Ctrl+W closes current tab or window consistently across apps.
//!
//! Files closes active tab (or window if single tab); Text Editor closes
//! active tab; Terminal closes active pane; Browser tabs close individually;
//! no app quits entirely on Ctrl+W. Matches GNOME/KDE convention.
//! Tab close animation uses instant token (80 ms) per look-and-feel.md §9.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Tab close animation: instant 80 ms per look-and-feel.md §9.
pub const TAB_CLOSE_ANIMATION_MS: u64 = 80;

/// Window close animation when last tab closed: fast 140 ms per look-and-feel.md §9.
pub const WINDOW_CLOSE_ANIMATION_MS: u64 = 140;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Tab label font role: caption-regular 12/16 per look-and-feel.md §5.
pub const TAB_LABEL_FONT_SIZE: f32 = 12.0;

/// Tab label line-height.
pub const TAB_LABEL_LINE_HEIGHT: f32 = 16.0;

/// Close button hover colour token.
pub const CLOSE_HOVER_COLOUR_TOKEN: &str = "danger";

// ---------------------------------------------------------------------------
// Close action result
// ---------------------------------------------------------------------------

/// What happens when Ctrl+W is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// A tab was closed; the window stays open.
    TabClosed {
        /// Index of the tab that was closed.
        closed_index: usize,
        /// New active tab index after close.
        new_active: usize,
        /// Number of tabs remaining.
        remaining_tabs: usize,
    },
    /// The last tab was closed; the window should close.
    WindowClose,
    /// Nothing to close (no tabs or already closing).
    Noop,
}

// ---------------------------------------------------------------------------
// Tab close controller
// ---------------------------------------------------------------------------

/// Manages Ctrl+W close-tab behaviour for a multi-tab window.
#[derive(Clone, Debug)]
pub struct CtrlWCloseTab {
    /// Current number of open tabs.
    pub tab_count: usize,
    /// Index of the currently active tab.
    pub active_tab: usize,
    /// When the last close animation started.
    pub close_started_at: Option<Instant>,
    /// Whether a window close is in progress.
    pub window_closing: bool,
}

impl CtrlWCloseTab {
    /// Create a new controller with the given tab count and active tab.
    pub fn new(tab_count: usize, active_tab: usize) -> Self {
        Self {
            tab_count,
            active_tab: active_tab.min(tab_count.saturating_sub(1)),
            close_started_at: None,
            window_closing: false,
        }
    }

    /// Process Ctrl+W: close the active tab or trigger window close.
    /// Returns the action taken.
    pub fn handle_ctrl_w(&mut self, now: Instant) -> CloseAction {
        if self.window_closing || self.tab_count == 0 {
            return CloseAction::Noop;
        }

        if self.tab_count == 1 {
            // Single tab: close the window.
            self.window_closing = true;
            self.close_started_at = Some(now);
            CloseAction::WindowClose
        } else {
            // Multiple tabs: close the active tab.
            let closed_index = self.active_tab;
            self.tab_count -= 1;

            // Adjust active tab: if we closed the last tab, move left;
            // otherwise stay at same index (next tab slides into position).
            if self.active_tab >= self.tab_count {
                self.active_tab = self.tab_count.saturating_sub(1);
            }

            self.close_started_at = Some(now);
            CloseAction::TabClosed {
                closed_index,
                new_active: self.active_tab,
                remaining_tabs: self.tab_count,
            }
        }
    }

    /// Whether the close animation is still active.
    pub fn close_animation_active(&self, now: Instant) -> bool {
        self.close_started_at
            .map(|t| {
                let duration = if self.window_closing {
                    WINDOW_CLOSE_ANIMATION_MS
                } else {
                    TAB_CLOSE_ANIMATION_MS
                };
                now.duration_since(t).as_millis() as u64 <= duration
            })
            .unwrap_or(false)
    }

    /// Update tab count and active tab from external state (e.g., after tab operations).
    pub fn sync_state(&mut self, tab_count: usize, active_tab: usize) {
        self.tab_count = tab_count;
        self.active_tab = active_tab.min(tab_count.saturating_sub(1));
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3408_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3408_tab_close_animation_is_instant_80ms() {
        assert_eq!(
            TAB_CLOSE_ANIMATION_MS, 80,
            "BL3408: tab close must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3408_window_close_animation_is_fast_140ms() {
        assert_eq!(WINDOW_CLOSE_ANIMATION_MS, 140);
    }

    #[test]
    fn bl3408_tab_label_font_is_caption_12_16() {
        assert_eq!(TAB_LABEL_FONT_SIZE, 12.0);
        assert_eq!(TAB_LABEL_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl3408_close_hover_colour_is_danger() {
        assert_eq!(CLOSE_HOVER_COLOUR_TOKEN, "danger");
    }

    // -- Multi-tab close --------------------------------------------------

    #[test]
    fn bl3408_multi_tab_close_active_tab() {
        let mut ctrl = CtrlWCloseTab::new(3, 1); // 3 tabs, active=1
        let action = ctrl.handle_ctrl_w(Instant::now());

        match action {
            CloseAction::TabClosed {
                closed_index,
                new_active,
                remaining_tabs,
            } => {
                assert_eq!(closed_index, 1, "BL3408: must close the active tab");
                assert_eq!(remaining_tabs, 2);
                assert!(new_active < remaining_tabs);
            }
            _ => panic!("BL3408: multi-tab Ctrl+W must close a tab, not the window"),
        }
    }

    #[test]
    fn bl3408_close_first_tab_shifts_active_to_zero() {
        let mut ctrl = CtrlWCloseTab::new(3, 0); // active=0
        let action = ctrl.handle_ctrl_w(Instant::now());

        match action {
            CloseAction::TabClosed { new_active, .. } => {
                assert_eq!(new_active, 0, "closing first tab keeps active at 0");
            }
            _ => panic!("expected TabClosed"),
        }
        assert_eq!(ctrl.tab_count, 2);
    }

    #[test]
    fn bl3408_close_last_tab_shifts_active_left() {
        let mut ctrl = CtrlWCloseTab::new(3, 2); // active=2 (last)
        let action = ctrl.handle_ctrl_w(Instant::now());

        match action {
            CloseAction::TabClosed { new_active, remaining_tabs, .. } => {
                assert_eq!(remaining_tabs, 2);
                assert_eq!(new_active, 1, "closing last tab shifts active left");
            }
            _ => panic!("expected TabClosed"),
        }
    }

    #[test]
    fn bl3408_close_middle_tab_keeps_active_index() {
        let mut ctrl = CtrlWCloseTab::new(4, 2); // active=2 (middle)
        let action = ctrl.handle_ctrl_w(Instant::now());

        match action {
            CloseAction::TabClosed { new_active, remaining_tabs, .. } => {
                assert_eq!(remaining_tabs, 3);
                assert_eq!(new_active, 2, "closing middle tab keeps active index (next slides in)");
            }
            _ => panic!("expected TabClosed"),
        }
    }

    #[test]
    fn bl3408_sequential_closes_reduce_tab_count() {
        let mut ctrl = CtrlWCloseTab::new(4, 1);
        let t0 = Instant::now();

        // First close.
        let a1 = ctrl.handle_ctrl_w(t0);
        assert!(matches!(a1, CloseAction::TabClosed { remaining_tabs: 3, .. }));

        // Second close.
        let a2 = ctrl.handle_ctrl_w(t0 + Duration::from_millis(100));
        assert!(matches!(a2, CloseAction::TabClosed { remaining_tabs: 2, .. }));

        // Third close → down to 1 tab.
        let a3 = ctrl.handle_ctrl_w(t0 + Duration::from_millis(200));
        assert!(matches!(a3, CloseAction::TabClosed { remaining_tabs: 1, .. }));

        // Fourth close → window close.
        let a4 = ctrl.handle_ctrl_w(t0 + Duration::from_millis(300));
        assert_eq!(a4, CloseAction::WindowClose);
    }

    // -- Single-tab close (window close) ----------------------------------

    #[test]
    fn bl3408_single_tab_close_triggers_window_close() {
        let mut ctrl = CtrlWCloseTab::new(1, 0);
        let action = ctrl.handle_ctrl_w(Instant::now());

        assert_eq!(
            action,
            CloseAction::WindowClose,
            "BL3408: single-tab Ctrl+W must trigger window close, not quit app"
        );
        assert!(ctrl.window_closing);
    }

    #[test]
    fn bl3408_no_tabs_returns_noop() {
        let mut ctrl = CtrlWCloseTab::new(0, 0);
        let action = ctrl.handle_ctrl_w(Instant::now());
        assert_eq!(action, CloseAction::Noop);
    }

    #[test]
    fn bl3408_already_closing_returns_noop() {
        let mut ctrl = CtrlWCloseTab::new(1, 0);
        ctrl.handle_ctrl_w(Instant::now()); // triggers window close
        let action = ctrl.handle_ctrl_w(Instant::now());
        assert_eq!(action, CloseAction::Noop, "second Ctrl+W while closing must be noop");
    }

    // -- Animation timing -------------------------------------------------

    #[test]
    fn bl3408_tab_close_animation_active_within_duration() {
        let mut ctrl = CtrlWCloseTab::new(3, 1);
        let t0 = Instant::now();
        ctrl.handle_ctrl_w(t0);

        assert!(ctrl.close_animation_active(t0));
        assert!(ctrl.close_animation_active(t0 + Duration::from_millis(79)));
        assert!(!ctrl.close_animation_active(t0 + Duration::from_millis(81)));
    }

    #[test]
    fn bl3408_window_close_animation_active_within_duration() {
        let mut ctrl = CtrlWCloseTab::new(1, 0);
        let t0 = Instant::now();
        ctrl.handle_ctrl_w(t0);

        assert!(ctrl.close_animation_active(t0));
        assert!(ctrl.close_animation_active(t0 + Duration::from_millis(139)));
        assert!(!ctrl.close_animation_active(t0 + Duration::from_millis(141)));
    }

    #[test]
    fn bl3408_no_animation_before_close() {
        let ctrl = CtrlWCloseTab::new(3, 1);
        assert!(!ctrl.close_animation_active(Instant::now()));
    }

    // -- Sync state -------------------------------------------------------

    #[test]
    fn bl3408_sync_state_updates_tab_count() {
        let mut ctrl = CtrlWCloseTab::new(3, 1);
        ctrl.sync_state(5, 3);
        assert_eq!(ctrl.tab_count, 5);
        assert_eq!(ctrl.active_tab, 3);
    }

    #[test]
    fn bl3408_sync_state_clamps_active_tab() {
        let mut ctrl = CtrlWCloseTab::new(5, 4);
        ctrl.sync_state(2, 4); // active out of range
        assert_eq!(ctrl.active_tab, 1, "active must be clamped to valid range");
    }

    // -- Full workflow: multi-tab Files, Ctrl+W closes one tab ------------

    #[test]
    fn bl3408_full_workflow_files_multi_tab_close() {
        let mut ctrl = CtrlWCloseTab::new(3, 1);
        let t0 = Instant::now();

        // Press Ctrl+W → one tab closes.
        let action = ctrl.handle_ctrl_w(t0);
        match action {
            CloseAction::TabClosed {
                closed_index,
                remaining_tabs,
                ..
            } => {
                assert_eq!(closed_index, 1);
                assert_eq!(remaining_tabs, 2);
            }
            _ => panic!("BL3408: Files multi-tab Ctrl+W must close one tab"),
        }

        // Verify animation is active.
        assert!(ctrl.close_animation_active(t0));
        assert!(!ctrl.close_animation_active(t0 + Duration::from_millis(81)));

        // Window is NOT closing (still has tabs).
        assert!(!ctrl.window_closing);
    }

    // -- Full workflow: single-tab Text Editor, Ctrl+W closes window ------

    #[test]
    fn bl3408_full_workflow_text_editor_single_tab_window_close() {
        let mut ctrl = CtrlWCloseTab::new(1, 0);
        let t0 = Instant::now();

        // Press Ctrl+W → window closes (not app quit).
        let action = ctrl.handle_ctrl_w(t0);
        assert_eq!(
            action,
            CloseAction::WindowClose,
            "BL3408: single-tab Text Editor Ctrl+W must close window cleanly"
        );

        // Verify window close animation (fast 140 ms).
        assert!(ctrl.close_animation_active(t0));
        assert!(ctrl.close_animation_active(t0 + Duration::from_millis(139)));
        assert!(!ctrl.close_animation_active(t0 + Duration::from_millis(141)));
    }

    // -- Full workflow: two tabs down to one, then window close -----------

    #[test]
    fn bl3408_full_workflow_two_tabs_then_window_close() {
        let mut ctrl = CtrlWCloseTab::new(2, 0);
        let t0 = Instant::now();

        // First Ctrl+W: close one tab.
        let a1 = ctrl.handle_ctrl_w(t0);
        assert!(matches!(a1, CloseAction::TabClosed { remaining_tabs: 1, .. }));
        assert!(!ctrl.window_closing);

        // Second Ctrl+W: window close.
        let a2 = ctrl.handle_ctrl_w(t0 + Duration::from_millis(100));
        assert_eq!(a2, CloseAction::WindowClose);
        assert!(ctrl.window_closing);
    }
}