//! Output management for multi-monitor and HiDPI (row 868).
//!
//! ## Contract
//! - Owns: output enumeration, per-output scale factors, layout arrangement,
//!   hot-plug event handling, fractional scale negotiation state.
//! - Receives: DRM connector events from backend, scale changes from Settings.
//! - Must write: `state.outputs`, shell surface geometry on layout change.
//! - Must NOT: render directly, own GPU buffers, drive the event loop.
//!
//! ## Design references
//! - docs/own-shell/multi-monitor-design.md §1 (Output Management)
//! - docs/own-shell/hidpi-fractional-scale.md §2-3 (Architecture, Protocol)

pub mod fractional_buffer;
pub mod hotplug;
pub mod layout;
pub mod looks_like;
pub mod scale;
pub mod virtual_output;

use std::collections::HashMap;
use tracing::{debug, info, warn};

/// Unique identifier for a physical output (derived from EDID hash or
/// connector path for persistent identification across hot-plug cycles).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutputId(pub String);

/// Physical properties of a display output read from DRM/EDID.
#[derive(Debug, Clone, Default)]
pub struct PhysicalProperties {
    /// Physical size in millimetres (width, height). Zero if unknown.
    pub size_mm: (u32, u32),
    /// Manufacturer name from EDID. Empty if unavailable.
    pub make: String,
    /// Model name from EDID. Empty if unavailable.
    pub model: String,
    /// Subpixel order (0=unknown, 1=horizontal RGB, 2=horizontal BGR, ...).
    pub subpixel: u32,
}

/// Display mode (resolution + refresh rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

impl Mode {
    pub fn new(width: u32, height: u32, refresh_hz: u32) -> Self {
        Self {
            width,
            height,
            refresh_mhz: refresh_hz * 1000,
        }
    }
}

/// DPMS (Display Power Management Signaling) state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpmsState {
    On,
    Standby,
    Suspend,
    Off,
}

/// Per-output mutable state tracked by the output manager.
#[derive(Debug, Clone)]
pub struct OutputState {
    pub id: OutputId,
    pub name: String,
    pub physical: PhysicalProperties,
    pub mode: Mode,
    /// Logical scale factor (1.0–3.0, 0.25 increments per hidpi spec §2).
    pub scale: f64,
    /// Fractional scale requested via wp_fractional_scale_v1. May differ
    /// from `scale` when the client negotiates a different value. Stored
    /// as numerator/120 per protocol spec (e.g. 180 = 1.5×).
    pub fractional_scale_120: u32,
    pub dpms: DpmsState,
    /// Position in the global output layout (logical pixels).
    pub position: (i32, i32),
    /// Whether this is the primary output (bar and dock placed here).
    pub primary: bool,
    /// Transform applied to this output (normal, 90, 180, 270, flipped).
    pub transform: Transform,
    /// BL475: whether variable refresh rate (adaptive sync) is enabled on
    /// this output. Read from desktop_config.vrr_enabled; applied via DRM
    /// VRR_ENABLED when the connector supports it.
    pub vrr_enabled: bool,
}

/// Output rotation/reflection transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transform {
    #[default]
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl OutputState {
    /// Create a new output state with default scale 1.0 and normal transform.
    pub fn new(id: OutputId, name: String, mode: Mode, physical: PhysicalProperties) -> Self {
        let fractional = scale::scale_to_fractional_120(1.0);
        Self {
            id,
            name,
            physical,
            mode,
            scale: 1.0,
            fractional_scale_120: fractional,
            dpms: DpmsState::On,
            position: (0, 0),
            primary: false,
            transform: Transform::Normal,
            vrr_enabled: false,
        }
    }

    /// Logical width in scaled pixels.
    pub fn logical_width(&self) -> u32 {
        (self.mode.width as f64 / self.scale) as u32
    }

    /// Logical height in scaled pixels.
    pub fn logical_height(&self) -> u32 {
        (self.mode.height as f64 / self.scale) as u32
    }

    /// Set scale factor, clamped to valid range [1.0, 3.0] in 0.25 steps.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale::clamp_scale(scale);
        self.fractional_scale_120 = scale::scale_to_fractional_120(self.scale);
        debug!(
            output = %self.name,
            scale = self.scale,
            frac_120 = self.fractional_scale_120,
            "output scale updated"
        );
    }
}

/// Layout strategy for arranging multiple outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutStrategy {
    /// Outputs placed left-to-right by connector index (default).
    #[default]
    HorizontalStack,
    /// Outputs stacked top-to-bottom.
    VerticalStack,
    /// All outputs share same logical coordinates (mirror mode).
    Mirror,
}

/// Output manager tracking all connected outputs and their layout.
pub struct OutputManager {
    /// Connected outputs keyed by persistent ID.
    pub outputs: HashMap<OutputId, OutputState>,
    /// Current layout strategy.
    pub strategy: LayoutStrategy,
    /// Ordered list of output IDs reflecting physical arrangement.
    pub order: Vec<OutputId>,
}

impl OutputManager {
    pub fn new() -> Self {
        Self {
            outputs: HashMap::new(),
            strategy: LayoutStrategy::HorizontalStack,
            order: Vec::new(),
        }
    }

    /// Register a new output (hot-plug connect event).
    pub fn add_output(&mut self, state: OutputState) {
        info!(
            output = %state.name,
            mode = ?state.mode,
            scale = state.scale,
            "output connected"
        );
        // First output added becomes primary.
        let primary = self.outputs.is_empty();
        let id = state.id.clone();
        let mut state = state;
        state.primary = primary;
        self.outputs.insert(id.clone(), state);
        self.order.push(id);
        self.relayout();
    }

    /// Remove an output (hot-plug disconnect event). Returns windows that
    /// were on this output so the caller can migrate them.
    pub fn remove_output(&mut self, id: &OutputId) -> Option<OutputState> {
        if let Some(state) = self.outputs.remove(id) {
            info!(output = %state.name, "output disconnected");
            self.order.retain(|oid| oid != id);
            // If primary was removed, promote first remaining output.
            if state.primary {
                if let Some(first_id) = self.order.first() {
                    if let Some(new_primary) = self.outputs.get_mut(first_id) {
                        new_primary.primary = true;
                        info!(output = %new_primary.name, "promoted to primary");
                    }
                }
            }
            self.relayout();
            Some(state)
        } else {
            warn!(?id, "remove_output called for unknown output");
            None
        }
    }

    /// Recalculate output positions based on current strategy and modes.
    pub fn relayout(&mut self) {
        match self.strategy {
            LayoutStrategy::HorizontalStack => {
                let mut x: i32 = 0;
                for id in &self.order {
                    if let Some(out) = self.outputs.get_mut(id) {
                        out.position = (x, 0);
                        x += out.logical_width() as i32;
                    }
                }
            }
            LayoutStrategy::VerticalStack => {
                let mut y: i32 = 0;
                for id in &self.order {
                    if let Some(out) = self.outputs.get_mut(id) {
                        out.position = (0, y);
                        y += out.logical_height() as i32;
                    }
                }
            }
            LayoutStrategy::Mirror => {
                for id in &self.order {
                    if let Some(out) = self.outputs.get_mut(id) {
                        out.position = (0, 0);
                    }
                }
            }
        }
        debug!(
            strategy = ?self.strategy,
            count = self.outputs.len(),
            "outputs relayout complete"
        );
    }

    /// Get the primary output, if any.
    pub fn primary(&self) -> Option<&OutputState> {
        self.outputs.values().find(|o| o.primary)
    }

    /// Find which output contains the given logical coordinate.
    pub fn output_at(&self, x: i32, y: i32) -> Option<&OutputState> {
        for out in self.outputs.values() {
            let lx = out.position.0;
            let ly = out.position.1;
            let lw = out.logical_width() as i32;
            let lh = out.logical_height() as i32;
            if x >= lx && x < lx + lw && y >= ly && y < ly + lh {
                return Some(out);
            }
        }
        None
    }

    /// Total logical bounding box across all outputs.
    pub fn total_bounds(&self) -> (i32, i32, u32, u32) {
        if self.outputs.is_empty() {
            return (0, 0, 0, 0);
        }
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for out in self.outputs.values() {
            min_x = min_x.min(out.position.0);
            min_y = min_y.min(out.position.1);
            max_x = max_x.max(out.position.0 + out.logical_width() as i32);
            max_y = max_y.max(out.position.1 + out.logical_height() as i32);
        }
        (min_x, min_y, (max_x - min_x) as u32, (max_y - min_y) as u32)
    }
}

impl Default for OutputManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_output(name: &str, w: u32, h: u32) -> OutputState {
        OutputState::new(
            OutputId(name.to_string()),
            name.to_string(),
            Mode::new(w, h, 60),
            PhysicalProperties::default(),
        )
    }

    #[test]
    fn single_output_is_primary() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        assert!(mgr.primary().is_some());
        assert_eq!(mgr.primary().unwrap().name, "DP-1");
        assert!(mgr.primary().unwrap().primary);
    }

    #[test]
    fn second_output_is_not_primary() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert!(!hdmi.primary);
    }

    #[test]
    fn horizontal_stack_positions_outputs_left_to_right() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        let dp = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
        let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert_eq!(dp.position, (0, 0));
        assert_eq!(hdmi.position, (1920, 0));
    }

    #[test]
    fn vertical_stack_positions_outputs_top_to_bottom() {
        let mut mgr = OutputManager::new();
        mgr.strategy = LayoutStrategy::VerticalStack;
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        mgr.relayout();
        let dp = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
        let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert_eq!(dp.position, (0, 0));
        assert_eq!(hdmi.position, (0, 1080));
    }

    #[test]
    fn mirror_mode_places_all_at_origin() {
        let mut mgr = OutputManager::new();
        mgr.strategy = LayoutStrategy::Mirror;
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        mgr.relayout();
        for out in mgr.outputs.values() {
            assert_eq!(out.position, (0, 0));
        }
    }

    #[test]
    fn remove_primary_promotes_next() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        mgr.remove_output(&OutputId("DP-1".into()));
        let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert!(hdmi.primary);
    }

    #[test]
    fn output_at_finds_correct_output() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        let found = mgr.output_at(100, 100).unwrap();
        assert_eq!(found.name, "DP-1");
        let found = mgr.output_at(2000, 100).unwrap();
        assert_eq!(found.name, "HDMI-1");
        assert!(mgr.output_at(5000, 5000).is_none());
    }

    #[test]
    fn set_scale_clamps_and_updates_fractional() {
        let mut out = test_output("DP-1", 1920, 1080);
        out.set_scale(1.5);
        assert!((out.scale - 1.5).abs() < f64::EPSILON);
        assert_eq!(out.fractional_scale_120, 180);
        // Out of range values are clamped.
        out.set_scale(0.5);
        assert!((out.scale - 1.0).abs() < f64::EPSILON);
        out.set_scale(5.0);
        assert!((out.scale - 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn logical_dimensions_account_for_scale() {
        let mut out = test_output("DP-1", 3840, 2160);
        out.set_scale(2.0);
        assert_eq!(out.logical_width(), 1920);
        assert_eq!(out.logical_height(), 1080);
    }

    #[test]
    fn total_bounds_covers_all_outputs() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        let (x, y, w, h) = mgr.total_bounds();
        assert_eq!(x, 0);
        assert_eq!(y, 0);
        assert_eq!(w, 1920 + 2560);
        assert_eq!(h, 1440); // max height
    }

    /// BL475: vrr_enabled defaults to false on new outputs.
    #[test]
    fn bl475_vrr_defaults_to_false() {
        let out = test_output("DP-1", 1920, 1080);
        assert!(!out.vrr_enabled, "VRR must default to disabled");
    }

    /// BL475: vrr_enabled can be toggled per output independently.
    #[test]
    fn bl475_vrr_toggle_per_output() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));

        // Enable VRR on DP-1 only.
        let dp_id = OutputId("DP-1".into());
        mgr.outputs.get_mut(&dp_id).unwrap().vrr_enabled = true;

        assert!(mgr.outputs.get(&dp_id).unwrap().vrr_enabled);
        assert!(!mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap().vrr_enabled);

        // Disable it again.
        mgr.outputs.get_mut(&dp_id).unwrap().vrr_enabled = false;
        assert!(!mgr.outputs.get(&dp_id).unwrap().vrr_enabled);
    }

    /// BL475: VRR state survives output manager add/remove cycle.
    #[test]
    fn bl475_vrr_survives_relayout() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.outputs.get_mut(&OutputId("DP-1".into())).unwrap().vrr_enabled = true;
        mgr.add_output(test_output("HDMI-1", 2560, 1440));
        mgr.relayout();
        assert!(mgr.outputs.get(&OutputId("DP-1".into())).unwrap().vrr_enabled);
    }
}
