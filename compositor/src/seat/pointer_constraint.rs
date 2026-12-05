//! Pointer constraint state for locked/confined pointer and relative motion (row 869).
//!
//! Implements pointer_constraints_v1 and relative_pointer_v1 state tracking
//! as specified in docs/own-shell/seat-clipboard-cursor-design.md §7.
//!
//! ## Contract
//! - Owns: active constraint type, confined region, relative motion accumulator.
//! - Receives: lock_pointer / confine_pointer requests from clients.
//! - Must write: `state.pointer_constraints` on constraint changes.
//! - Must NOT: render cursors, own GPU buffers, or drive the event loop.

use tracing::{debug, info};

/// Type of pointer constraint active on a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintKind {
    /// No constraint active.
    None,
    /// Pointer is locked to a specific position on the surface.
    Locked,
    /// Pointer is confined to a rectangular region on the surface.
    Confined,
}

/// A rectangular region for pointer confinement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfineRegion {
    /// X offset from surface origin in logical pixels.
    pub x: i32,
    /// Y offset from surface origin in logical pixels.
    pub y: i32,
    /// Width in logical pixels.
    pub width: u32,
    /// Height in logical pixels.
    pub height: u32,
}

impl ConfineRegion {
    /// Check whether a point (in surface-local coordinates) is inside this region.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && x < self.x + self.width as i32
            && y < self.y + self.height as i32
    }
}

/// Accumulated relative pointer motion since last read.
#[derive(Debug, Clone, Copy, Default)]
pub struct RelativeMotion {
    /// Horizontal delta in logical pixels.
    pub dx: f64,
    /// Vertical delta in logical pixels.
    pub dy: f64,
    /// Unaccelerated horizontal delta (raw device units).
    pub dx_unaccel: f64,
    /// Unaccelerated vertical delta (raw device units).
    pub dy_unaccel: f64,
}

impl RelativeMotion {
    /// Create a zero relative motion accumulator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Accumulate a relative motion event.
    pub fn accumulate(&mut self, dx: f64, dy: f64, dx_unaccel: f64, dy_unaccel: f64) {
        self.dx += dx;
        self.dy += dy;
        self.dx_unaccel += dx_unaccel;
        self.dy_unaccel += dy_unaccel;
    }

    /// Read and reset the accumulated motion (consumed by the client).
    pub fn take(&mut self) -> RelativeMotion {
        let motion = *self;
        *self = Self::new();
        motion
    }

    /// Whether any motion has been accumulated.
    pub fn has_motion(&self) -> bool {
        self.dx != 0.0 || self.dy != 0.0 || self.dx_unaccel != 0.0 || self.dy_unaccel != 0.0
    }
}

/// Pointer constraint state tracking the active constraint and relative motion.
pub struct PointerConstraintState {
    /// Current constraint kind.
    pub kind: ConstraintKind,
    /// Surface ID that owns the active constraint, if any.
    pub surface_id: Option<u64>,
    /// Confined region (only meaningful when kind == Confined).
    pub confine_region: Option<ConfineRegion>,
    /// Lock hint position for locked pointers (surface-local coordinates).
    pub lock_hint: Option<(f64, f64)>,
    /// Accumulated relative motion since last client read.
    pub relative_motion: RelativeMotion,
    /// Whether relative pointer protocol is enabled for the current seat.
    pub relative_pointer_enabled: bool,
}

impl PointerConstraintState {
    /// Create a new unconstrained pointer state.
    pub fn new() -> Self {
        Self {
            kind: ConstraintKind::None,
            surface_id: None,
            confine_region: None,
            lock_hint: None,
            relative_motion: RelativeMotion::new(),
            relative_pointer_enabled: false,
        }
    }

    /// Activate a pointer lock on a surface.
    pub fn lock_pointer(&mut self, surface_id: u64, hint_x: f64, hint_y: f64) {
        self.kind = ConstraintKind::Locked;
        self.surface_id = Some(surface_id);
        self.lock_hint = Some((hint_x, hint_y));
        self.confine_region = None;
        info!(surface_id, hint_x, hint_y, "pointer locked");
    }

    /// Activate pointer confinement to a region on a surface.
    pub fn confine_pointer(&mut self, surface_id: u64, region: ConfineRegion) {
        self.kind = ConstraintKind::Confined;
        self.surface_id = Some(surface_id);
        self.confine_region = Some(region);
        self.lock_hint = None;
        info!(surface_id, ?region, "pointer confined");
    }

    /// Deactivate the current constraint.
    pub fn deactivate(&mut self) {
        if self.kind != ConstraintKind::None {
            debug!(?self.kind, "pointer constraint deactivated");
        }
        self.kind = ConstraintKind::None;
        self.surface_id = None;
        self.confine_region = None;
        self.lock_hint = None;
    }

    /// Clamp a proposed pointer position to the active constraint.
    /// Returns the clamped position, or the original if no constraint applies.
    pub fn clamp_position(&self, x: f64, y: f64) -> (f64, f64) {
        match self.kind {
            ConstraintKind::None => (x, y),
            ConstraintKind::Locked => {
                // Locked pointer stays at the hint position.
                self.lock_hint.unwrap_or((x, y))
            }
            ConstraintKind::Confined => {
                if let Some(region) = self.confine_region {
                    let cx = x.clamp(
                        region.x as f64,
                        (region.x + region.width as i32) as f64 - 1.0,
                    );
                    let cy = y.clamp(
                        region.y as f64,
                        (region.y + region.height as i32) as f64 - 1.0,
                    );
                    (cx, cy)
                } else {
                    (x, y)
                }
            }
        }
    }

    /// Enable or disable relative pointer protocol support.
    pub fn set_relative_pointer_enabled(&mut self, enabled: bool) {
        self.relative_pointer_enabled = enabled;
        debug!(enabled, "relative pointer toggled");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_state_is_unconstrained() {
        let state = PointerConstraintState::new();
        assert_eq!(state.kind, ConstraintKind::None);
        assert!(state.surface_id.is_none());
        assert!(state.confine_region.is_none());
        assert!(state.lock_hint.is_none());
        assert!(!state.relative_motion.has_motion());
        assert!(!state.relative_pointer_enabled);
    }

    #[test]
    fn lock_pointer_sets_kind_and_hint() {
        let mut state = PointerConstraintState::new();
        state.lock_pointer(42, 100.0, 200.0);
        assert_eq!(state.kind, ConstraintKind::Locked);
        assert_eq!(state.surface_id, Some(42));
        assert_eq!(state.lock_hint, Some((100.0, 200.0)));
        assert!(state.confine_region.is_none());
    }

    #[test]
    fn confine_pointer_sets_kind_and_region() {
        let mut state = PointerConstraintState::new();
        let region = ConfineRegion {
            x: 10,
            y: 20,
            width: 300,
            height: 400,
        };
        state.confine_pointer(99, region);
        assert_eq!(state.kind, ConstraintKind::Confined);
        assert_eq!(state.surface_id, Some(99));
        assert_eq!(state.confine_region, Some(region));
        assert!(state.lock_hint.is_none());
    }

    #[test]
    fn deactivate_resets_all_fields() {
        let mut state = PointerConstraintState::new();
        state.lock_pointer(1, 0.0, 0.0);
        state.deactivate();
        assert_eq!(state.kind, ConstraintKind::None);
        assert!(state.surface_id.is_none());
        assert!(state.lock_hint.is_none());
        assert!(state.confine_region.is_none());
    }

    #[test]
    fn clamp_locked_returns_hint() {
        let mut state = PointerConstraintState::new();
        state.lock_pointer(1, 50.0, 75.0);
        let (cx, cy) = state.clamp_position(999.0, 888.0);
        assert_eq!((cx, cy), (50.0, 75.0));
    }

    #[test]
    fn clamp_confined_inside_region() {
        let mut state = PointerConstraintState::new();
        state.confine_pointer(
            1,
            ConfineRegion {
                x: 10,
                y: 20,
                width: 100,
                height: 50,
            },
        );
        // Inside region — unchanged.
        let (cx, cy) = state.clamp_position(50.0, 40.0);
        assert_eq!((cx, cy), (50.0, 40.0));
    }

    #[test]
    fn clamp_confined_outside_region() {
        let mut state = PointerConstraintState::new();
        state.confine_pointer(
            1,
            ConfineRegion {
                x: 10,
                y: 20,
                width: 100,
                height: 50,
            },
        );
        // Outside region — clamped.
        let (cx, cy) = state.clamp_position(200.0, 100.0);
        assert_eq!(cx, 109.0); // 10 + 100 - 1
        assert_eq!(cy, 69.0); // 20 + 50 - 1
    }

    #[test]
    fn clamp_unconstrained_passthrough() {
        let state = PointerConstraintState::new();
        let (cx, cy) = state.clamp_position(123.0, 456.0);
        assert_eq!((cx, cy), (123.0, 456.0));
    }

    #[test]
    fn confine_region_contains_point() {
        let region = ConfineRegion {
            x: 10,
            y: 20,
            width: 100,
            height: 50,
        };
        assert!(region.contains(10, 20));
        assert!(region.contains(50, 40));
        assert!(region.contains(109, 69));
        assert!(!region.contains(9, 20));
        assert!(!region.contains(10, 19));
        assert!(!region.contains(110, 20));
        assert!(!region.contains(10, 70));
    }

    #[test]
    fn relative_motion_accumulate_and_take() {
        let mut motion = RelativeMotion::new();
        assert!(!motion.has_motion());
        motion.accumulate(1.5, -2.0, 3.0, -4.0);
        assert!(motion.has_motion());
        motion.accumulate(0.5, 0.0, 1.0, 0.0);
        let taken = motion.take();
        assert_eq!(taken.dx, 2.0);
        assert_eq!(taken.dy, -2.0);
        assert_eq!(taken.dx_unaccel, 4.0);
        assert_eq!(taken.dy_unaccel, -4.0);
        assert!(!motion.has_motion());
    }

    #[test]
    fn set_relative_pointer_enabled_toggles() {
        let mut state = PointerConstraintState::new();
        assert!(!state.relative_pointer_enabled);
        state.set_relative_pointer_enabled(true);
        assert!(state.relative_pointer_enabled);
        state.set_relative_pointer_enabled(false);
        assert!(!state.relative_pointer_enabled);
    }
}
