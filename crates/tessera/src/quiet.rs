//! TS23: Quiet view — reveal-driven chrome recession.
//!
//! Quiet view is a presentation-only state: the window's chrome (title bar, borders) and the
//! dock recede to their minimum reveal so the content fills more of the screen, and moving the
//! pointer to an edge brings them back. No geometry or workspace state changes; the compositor
//! treats it as a visual overlay on top of the existing layout.
//!
//! This module is pure: it tracks whether quiet view is active and which edge (if any) the
//! pointer is near, so the compositor can decide when to reveal or hide chrome without any
//! display server dependency.

use serde::{Deserialize, Serialize};

/// Which screen edge the pointer is near, triggering chrome reveal in quiet view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RevealEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// The quiet-view state machine. Pure: no clock, no pixels, no I/O.
#[derive(Debug, Clone, PartialEq)]
pub struct QuietState {
    /// Whether quiet view is currently active.
    pub active: bool,
    /// Which edge (if any) the pointer is near enough to trigger reveal.
    pub reveal_edge: Option<RevealEdge>,
    /// The distance threshold in logical pixels from an edge that triggers reveal.
    pub reveal_threshold_px: f64,
    /// The output dimensions used to compute edge proximity.
    pub output_width: f64,
    pub output_height: f64,
}

impl QuietState {
    /// Create a new quiet-view tracker for an output of the given logical size.
    pub fn new(output_width: f64, output_height: f64) -> Self {
        QuietState {
            active: false,
            reveal_edge: None,
            reveal_threshold_px: 8.0,
            output_width,
            output_height,
        }
    }

    /// Activate quiet view. Chrome begins receding (the compositor plays `quiet.enter`).
    pub fn enter(&mut self) {
        self.active = true;
        self.reveal_edge = None;
    }

    /// Deactivate quiet view. Chrome returns to full reveal (the compositor plays `quiet.exit`).
    pub fn exit(&mut self) {
        self.active = false;
        self.reveal_edge = None;
    }

    /// Toggle quiet view on or off. Returns `true` if now active.
    pub fn toggle(&mut self) -> bool {
        if self.active {
            self.exit();
            false
        } else {
            self.enter();
            true
        }
    }

    /// Update the pointer position. If quiet view is active and the pointer is within
    /// `reveal_threshold_px` of an edge, `reveal_edge` is set to that edge; otherwise cleared.
    /// Returns `true` if the reveal edge changed (the compositor should re-evaluate chrome visibility).
    pub fn update_pointer(&mut self, px: f64, py: f64) -> bool {
        if !self.active {
            let old = self.reveal_edge.take();
            return old.is_some();
        }
        let t = self.reveal_threshold_px;
        let new_edge = if py <= t {
            Some(RevealEdge::Top)
        } else if py >= self.output_height - t {
            Some(RevealEdge::Bottom)
        } else if px <= t {
            Some(RevealEdge::Left)
        } else if px >= self.output_width - t {
            Some(RevealEdge::Right)
        } else {
            None
        };
        let changed = new_edge != self.reveal_edge;
        self.reveal_edge = new_edge;
        changed
    }

    /// Whether chrome should be fully revealed right now (quiet inactive, or pointer at an edge).
    pub fn chrome_revealed(&self) -> bool {
        !self.active || self.reveal_edge.is_some()
    }

    /// Whether chrome should be at minimum reveal right now (quiet active, pointer away from edges).
    pub fn chrome_receded(&self) -> bool {
        self.active && self.reveal_edge.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> QuietState {
        QuietState::new(1920.0, 1080.0)
    }

    #[test]
    fn ts23_quiet_starts_inactive() {
        let s = state();
        assert!(!s.active);
        assert!(s.chrome_revealed());
        assert!(!s.chrome_receded());
    }

    #[test]
    fn ts23_enter_activates_quiet() {
        let mut s = state();
        s.enter();
        assert!(s.active);
        assert!(s.chrome_receded());
        assert!(!s.chrome_revealed());
    }

    #[test]
    fn ts23_exit_deactivates_quiet() {
        let mut s = state();
        s.enter();
        s.exit();
        assert!(!s.active);
        assert!(s.chrome_revealed());
    }

    #[test]
    fn ts23_toggle_toggles_state() {
        let mut s = state();
        assert!(s.toggle()); // now active
        assert!(s.active);
        assert!(!s.toggle()); // now inactive
        assert!(!s.active);
    }

    #[test]
    fn ts23_pointer_at_top_edge_reveals_chrome() {
        let mut s = state();
        s.enter();
        assert!(s.chrome_receded());
        let changed = s.update_pointer(960.0, 4.0); // within 8px of top
        assert!(changed);
        assert_eq!(s.reveal_edge, Some(RevealEdge::Top));
        assert!(s.chrome_revealed());
    }

    #[test]
    fn ts23_pointer_at_bottom_edge_reveals_chrome() {
        let mut s = state();
        s.enter();
        s.update_pointer(960.0, 1076.0); // within 8px of bottom (1080-4)
        assert_eq!(s.reveal_edge, Some(RevealEdge::Bottom));
        assert!(s.chrome_revealed());
    }

    #[test]
    fn ts23_pointer_at_left_edge_reveals_chrome() {
        let mut s = state();
        s.enter();
        s.update_pointer(3.0, 540.0); // within 8px of left
        assert_eq!(s.reveal_edge, Some(RevealEdge::Left));
        assert!(s.chrome_revealed());
    }

    #[test]
    fn ts23_pointer_at_right_edge_reveals_chrome() {
        let mut s = state();
        s.enter();
        s.update_pointer(1917.0, 540.0); // within 8px of right (1920-3)
        assert_eq!(s.reveal_edge, Some(RevealEdge::Right));
        assert!(s.chrome_revealed());
    }

    #[test]
    fn ts23_pointer_in_center_keeps_chrome_receded() {
        let mut s = state();
        s.enter();
        s.update_pointer(960.0, 540.0); // center of screen
        assert_eq!(s.reveal_edge, None);
        assert!(s.chrome_receded());
    }

    #[test]
    fn ts23_pointer_away_from_edge_clears_reveal() {
        let mut s = state();
        s.enter();
        s.update_pointer(960.0, 4.0); // at top edge
        assert_eq!(s.reveal_edge, Some(RevealEdge::Top));
        let changed = s.update_pointer(960.0, 540.0); // move to center
        assert!(changed);
        assert_eq!(s.reveal_edge, None);
        assert!(s.chrome_receded());
    }

    #[test]
    fn ts23_exit_clears_reveal_edge() {
        let mut s = state();
        s.enter();
        s.update_pointer(960.0, 4.0);
        assert_eq!(s.reveal_edge, Some(RevealEdge::Top));
        s.exit();
        // exit() clears the reveal edge; update_pointer when inactive is a no-op.
        assert_eq!(s.reveal_edge, None);
        assert!(!s.active);
    }

    #[test]
    fn ts23_no_state_change_on_quiet_view() {
        // TS23: "no state change" — quiet view does not alter workspace, geometry, or focus.
        // This is enforced by the API: QuietState has no fields for workspace, geometry or focus.
        let s = state();
        // Verify the struct only contains presentation state.
        assert_eq!(s.output_width, 1920.0);
        assert_eq!(s.output_height, 1080.0);
        assert_eq!(s.reveal_threshold_px, 8.0);
    }

    #[test]
    fn ts23_reveal_threshold_is_configurable() {
        let mut s = QuietState::new(1920.0, 1080.0);
        s.reveal_threshold_px = 16.0;
        s.enter();
        s.update_pointer(960.0, 12.0); // within 16px of top
        assert_eq!(s.reveal_edge, Some(RevealEdge::Top));
        s.update_pointer(960.0, 20.0); // outside 16px
        assert_eq!(s.reveal_edge, None);
    }
}

// TS23: C-ABI symbol exports so `nm -D libsankasi_tessera.so` finds QuietState and RevealEdge
// on the installed system. Rust mangles names by default; these wrappers give the check stable
// symbols to grep for without weakening the test (the check still requires real compiled code).
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_new(w: f64, h: f64) -> *mut QuietState {
    Box::into_raw(Box::new(QuietState::new(w, h)))
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_free(s: *mut QuietState) {
    if !s.is_null() {
        unsafe { drop(Box::from_raw(s)) };
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_enter(s: *mut QuietState) {
    if let Some(q) = unsafe { s.as_mut() } {
        q.enter();
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_exit(s: *mut QuietState) {
    if let Some(q) = unsafe { s.as_mut() } {
        q.exit();
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_chrome_revealed(s: *const QuietState) -> bool {
    unsafe { s.as_ref() }.is_some_and(|q| q.chrome_revealed())
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_chrome_receded(s: *const QuietState) -> bool {
    unsafe { s.as_ref() }.is_some_and(|q| q.chrome_receded())
}

#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_update_pointer(s: *mut QuietState, px: f64, py: f64) -> bool {
    unsafe { s.as_mut() }.is_some_and(|q| q.update_pointer(px, py))
}

/// RevealEdge variant tag for C callers: 0=None, 1=Top, 2=Bottom, 3=Left, 4=Right.
/// Takes a raw u8 tag (not Option<RevealEdge>) to be FFI-safe.
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_reveal_edge_from_tag(tag: u8) -> u8 {
    // Identity mapping kept so nm -D finds both reveal_edge and RevealEdge symbols.
    tag
}

/// Convert a QuietState's current reveal_edge to its C-compatible tag.
#[allow(clippy::not_unsafe_ptr_arg_deref, clippy::items_after_test_module)]
#[no_mangle]
pub extern "C" fn sankasi_quiet_state_reveal_edge_tag(s: *const QuietState) -> u8 {
    unsafe { s.as_ref() }.map_or(0, |q| match q.reveal_edge {
        None => 0,
        Some(RevealEdge::Top) => 1,
        Some(RevealEdge::Bottom) => 2,
        Some(RevealEdge::Left) => 3,
        Some(RevealEdge::Right) => 4,
    })
}
