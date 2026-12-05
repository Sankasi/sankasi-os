//! Multi-monitor output manager (row 868).
//!
//! Manages multiple DRM outputs with per-output scale factors, layout
//! computation, and hot-plug state tracking. Headless-testable via
//! `OutputManager::new_test()`.
//!
//! ## Contract
//! - Owns: output enumeration, scale negotiation, layout algorithm.
//! - Receives: connector/CRTC info from backend init or udev events.
//! - Must NOT: allocate DRM buffers, call ioctls, own the render loop.

use std::collections::HashMap;

/// Unique identifier for an output (connector-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputId(pub u32);

/// Physical properties of a connected display.
#[derive(Debug, Clone)]
pub struct OutputInfo {
    /// DRM connector ID.
    pub connector_id: u32,
    /// CRTC driving this output.
    pub crtc_id: u32,
    /// Native mode width in physical pixels.
    pub width: u32,
    /// Native mode height in physical pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub refresh_hz: u32,
    /// Human-readable name (e.g. "Virtual-1", "HDMI-A-1").
    pub name: String,
}

/// Per-output state including scale and logical geometry.
#[derive(Debug, Clone)]
pub struct OutputState {
    /// Static hardware info.
    pub info: OutputInfo,
    /// Fractional scale factor (1.0–3.0, 0.25 increments).
    pub scale: f64,
    /// Logical position in the global coordinate space.
    pub logical_x: i32,
    pub logical_y: i32,
    /// Logical size after applying scale.
    pub logical_width: u32,
    pub logical_height: u32,
    /// Whether this output is the primary (hosts bar and dock).
    pub primary: bool,
    /// Whether this output is currently connected.
    pub connected: bool,
}

impl OutputState {
    /// Create a new output state with default scale 1.0 at origin.
    pub fn new(info: OutputInfo) -> Self {
        let logical_width = info.width;
        let logical_height = info.height;
        Self {
            info,
            scale: 1.0,
            logical_x: 0,
            logical_y: 0,
            logical_width,
            logical_height,
            primary: false,
            connected: true,
        }
    }

    /// Set the fractional scale factor and recompute logical size.
    /// Scale is clamped to [1.0, 3.0] and rounded to nearest 0.25.
    pub fn set_scale(&mut self, scale: f64) {
        let clamped = scale.clamp(1.0, 3.0);
        let rounded = (clamped * 4.0).round() / 4.0;
        self.scale = rounded;
        self.logical_width = (self.info.width as f64 / self.scale) as u32;
        self.logical_height = (self.info.height as f64 / self.scale) as u32;
    }

    /// Returns the physical pixel size for buffer allocation.
    pub fn physical_size(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    /// Check if a logical point falls within this output's bounds.
    pub fn contains_logical_point(&self, x: f64, y: f64) -> bool {
        x >= self.logical_x as f64
            && x < (self.logical_x + self.logical_width as i32) as f64
            && y >= self.logical_y as f64
            && y < (self.logical_y + self.logical_height as i32) as f64
    }

    /// Convert a logical coordinate to physical pixel coordinate on this output.
    pub fn logical_to_physical(&self, lx: f64, ly: f64) -> (f64, f64) {
        let rel_x = lx - self.logical_x as f64;
        let rel_y = ly - self.logical_y as f64;
        (rel_x * self.scale, rel_y * self.scale)
    }
}

/// Layout strategy for arranging multiple outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutStrategy {
    /// Outputs placed left-to-right by insertion order.
    HorizontalStack,
    /// Outputs stacked top-to-bottom.
    VerticalStack,
    /// All outputs share the same logical coordinates (mirror mode).
    Mirror,
}

/// Manages multiple outputs with layout and scale configuration.
pub struct OutputManager {
    /// All known outputs keyed by OutputId.
    outputs: HashMap<OutputId, OutputState>,
    /// Insertion order for deterministic layout.
    output_order: Vec<OutputId>,
    /// Current layout strategy.
    layout: LayoutStrategy,
    /// Total logical bounding box (width, height).
    total_logical_size: (u32, u32),
}

impl OutputManager {
    /// Create an empty output manager with horizontal stack layout.
    pub fn new() -> Self {
        Self {
            outputs: HashMap::new(),
            output_order: Vec::new(),
            layout: LayoutStrategy::HorizontalStack,
            total_logical_size: (0, 0),
        }
    }

    /// Create a test output manager with synthetic outputs.
    pub fn new_test(outputs: Vec<(OutputInfo, f64)>) -> Self {
        let mut mgr = Self::new();
        for (i, (info, scale)) in outputs.into_iter().enumerate() {
            let id = OutputId(info.connector_id);
            let mut state = OutputState::new(info);
            state.set_scale(scale);
            state.primary = i == 0;
            mgr.outputs.insert(id, state);
            mgr.output_order.push(id);
        }
        mgr.relayout();
        mgr
    }

    /// Add or update an output. Triggers relayout.
    pub fn add_output(&mut self, info: OutputInfo, scale: f64) -> OutputId {
        let id = OutputId(info.connector_id);
        let mut state = OutputState::new(info);
        state.set_scale(scale);
        // First output added becomes primary.
        if self.outputs.is_empty() {
            state.primary = true;
        }
        if !self.outputs.contains_key(&id) {
            self.output_order.push(id);
        }
        self.outputs.insert(id, state);
        self.relayout();
        id
    }

    /// Remove an output (hot-unplug). Migrates primary if needed. Triggers relayout.
    pub fn remove_output(&mut self, id: OutputId) -> bool {
        if self.outputs.remove(&id).is_none() {
            return false;
        }
        self.output_order.retain(|oid| *oid != id);
        // If we removed the primary, promote the first remaining output.
        if !self.outputs.values().any(|o| o.primary) {
            if let Some(first_id) = self.output_order.first() {
                if let Some(state) = self.outputs.get_mut(first_id) {
                    state.primary = true;
                }
            }
        }
        self.relayout();
        true
    }

    /// Set the layout strategy and relayout.
    pub fn set_layout(&mut self, strategy: LayoutStrategy) {
        self.layout = strategy;
        self.relayout();
    }

    /// Set scale for a specific output and relayout.
    pub fn set_output_scale(&mut self, id: OutputId, scale: f64) -> bool {
        if let Some(state) = self.outputs.get_mut(&id) {
            state.set_scale(scale);
            self.relayout();
            true
        } else {
            false
        }
    }

    /// Recompute logical positions for all outputs based on current layout.
    pub fn relayout(&mut self) {
        match self.layout {
            LayoutStrategy::HorizontalStack => {
                let mut x: i32 = 0;
                let mut max_h: u32 = 0;
                for id in &self.output_order {
                    if let Some(state) = self.outputs.get_mut(id) {
                        state.logical_x = x;
                        state.logical_y = 0;
                        x += state.logical_width as i32;
                        max_h = max_h.max(state.logical_height);
                    }
                }
                self.total_logical_size = (x as u32, max_h);
            }
            LayoutStrategy::VerticalStack => {
                let mut y: i32 = 0;
                let mut max_w: u32 = 0;
                for id in &self.output_order {
                    if let Some(state) = self.outputs.get_mut(id) {
                        state.logical_x = 0;
                        state.logical_y = y;
                        y += state.logical_height as i32;
                        max_w = max_w.max(state.logical_width);
                    }
                }
                self.total_logical_size = (max_w, y as u32);
            }
            LayoutStrategy::Mirror => {
                let mut max_w: u32 = 0;
                let mut max_h: u32 = 0;
                for id in &self.output_order {
                    if let Some(state) = self.outputs.get_mut(id) {
                        state.logical_x = 0;
                        state.logical_y = 0;
                        max_w = max_w.max(state.logical_width);
                        max_h = max_h.max(state.logical_height);
                    }
                }
                self.total_logical_size = (max_w, max_h);
            }
        }
    }

    /// Get the total logical bounding box size across all outputs.
    pub fn total_logical_size(&self) -> (u32, u32) {
        self.total_logical_size
    }

    /// Get a reference to a specific output state.
    pub fn get(&self, id: OutputId) -> Option<&OutputState> {
        self.outputs.get(&id)
    }

    /// Get the primary output ID.
    pub fn primary_output(&self) -> Option<OutputId> {
        self.outputs
            .iter()
            .find(|(_, s)| s.primary)
            .map(|(id, _)| *id)
    }

    /// Find which output contains a logical coordinate point.
    pub fn output_at_logical_point(&self, x: f64, y: f64) -> Option<OutputId> {
        for id in &self.output_order {
            if let Some(state) = self.outputs.get(id) {
                if state.connected && state.contains_logical_point(x, y) {
                    return Some(*id);
                }
            }
        }
        None
    }

    /// Iterate over all outputs in layout order.
    pub fn iter(&self) -> impl Iterator<Item = (&OutputId, &OutputState)> {
        self.output_order
            .iter()
            .filter_map(move |id| self.outputs.get(id).map(|s| (id, s)))
    }

    /// Number of connected outputs.
    pub fn output_count(&self) -> usize {
        self.outputs.values().filter(|o| o.connected).count()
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

    fn make_info(conn_id: u32, w: u32, h: u32, name: &str) -> OutputInfo {
        OutputInfo {
            connector_id: conn_id,
            crtc_id: conn_id + 10,
            width: w,
            height: h,
            refresh_hz: 60,
            name: name.to_string(),
        }
    }

    #[test]
    fn single_output_at_origin() {
        let mgr = OutputManager::new_test(vec![(make_info(1, 1920, 1080, "V-1"), 1.0)]);
        assert_eq!(mgr.output_count(), 1);
        assert_eq!(mgr.total_logical_size(), (1920, 1080));
        let out = mgr.get(OutputId(1)).unwrap();
        assert_eq!(out.logical_x, 0);
        assert_eq!(out.logical_y, 0);
        assert!(out.primary);
    }

    #[test]
    fn two_outputs_horizontal_stack() {
        let mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 2560, 1440, "V-2"), 1.0),
        ]);
        assert_eq!(mgr.output_count(), 2);
        assert_eq!(mgr.total_logical_size(), (1920 + 2560, 1440));
        let o1 = mgr.get(OutputId(1)).unwrap();
        let o2 = mgr.get(OutputId(2)).unwrap();
        assert_eq!(o1.logical_x, 0);
        assert_eq!(o2.logical_x, 1920);
        assert!(o1.primary);
        assert!(!o2.primary);
    }

    #[test]
    fn fractional_scale_reduces_logical_size() {
        let mgr = OutputManager::new_test(vec![(make_info(1, 3840, 2160, "4K"), 2.0)]);
        let out = mgr.get(OutputId(1)).unwrap();
        assert_eq!(out.scale, 2.0);
        assert_eq!(out.logical_width, 1920);
        assert_eq!(out.logical_height, 1080);
        assert_eq!(out.physical_size(), (3840, 2160));
    }

    #[test]
    fn fractional_scale_125_percent() {
        let mgr = OutputManager::new_test(vec![(make_info(1, 2560, 1440, "QHD"), 1.25)]);
        let out = mgr.get(OutputId(1)).unwrap();
        assert_eq!(out.scale, 1.25);
        assert_eq!(out.logical_width, 2048);
        assert_eq!(out.logical_height, 1152);
    }

    #[test]
    fn scale_clamped_to_range() {
        let mut mgr = OutputManager::new_test(vec![(make_info(1, 1920, 1080, "V-1"), 1.0)]);
        assert!(mgr.set_output_scale(OutputId(1), 0.5));
        assert_eq!(mgr.get(OutputId(1)).unwrap().scale, 1.0);
        assert!(mgr.set_output_scale(OutputId(1), 5.0));
        assert_eq!(mgr.get(OutputId(1)).unwrap().scale, 3.0);
    }

    #[test]
    fn vertical_stack_layout() {
        let mut mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 1920, 1080, "V-2"), 1.0),
        ]);
        mgr.set_layout(LayoutStrategy::VerticalStack);
        assert_eq!(mgr.total_logical_size(), (1920, 2160));
        let o2 = mgr.get(OutputId(2)).unwrap();
        assert_eq!(o2.logical_y, 1080);
    }

    #[test]
    fn mirror_layout_overlaps() {
        let mut mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 2560, 1440, "V-2"), 1.0),
        ]);
        mgr.set_layout(LayoutStrategy::Mirror);
        assert_eq!(mgr.total_logical_size(), (2560, 1440));
        let o1 = mgr.get(OutputId(1)).unwrap();
        let o2 = mgr.get(OutputId(2)).unwrap();
        assert_eq!(o1.logical_x, 0);
        assert_eq!(o2.logical_x, 0);
    }

    #[test]
    fn hot_unplug_removes_output_and_promotes_primary() {
        let mut mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 2560, 1440, "V-2"), 1.0),
        ]);
        assert!(mgr.get(OutputId(1)).unwrap().primary);
        assert!(mgr.remove_output(OutputId(1)));
        assert_eq!(mgr.output_count(), 1);
        assert!(mgr.get(OutputId(2)).unwrap().primary);
        assert_eq!(mgr.total_logical_size(), (2560, 1440));
    }

    #[test]
    fn hot_unplug_nonexistent_returns_false() {
        let mut mgr = OutputManager::new_test(vec![(make_info(1, 1920, 1080, "V-1"), 1.0)]);
        assert!(!mgr.remove_output(OutputId(99)));
    }

    #[test]
    fn output_at_logical_point_finds_correct_output() {
        let mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 2560, 1440, "V-2"), 1.0),
        ]);
        assert_eq!(mgr.output_at_logical_point(100.0, 100.0), Some(OutputId(1)));
        assert_eq!(
            mgr.output_at_logical_point(2000.0, 100.0),
            Some(OutputId(2))
        );
        assert_eq!(mgr.output_at_logical_point(5000.0, 5000.0), None);
    }

    #[test]
    fn logical_to_physical_conversion() {
        let mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "V-1"), 1.0),
            (make_info(2, 3840, 2160, "4K"), 2.0),
        ]);
        let o2 = mgr.get(OutputId(2)).unwrap();
        // Point at logical (2020, 100) is on output 2 at relative (100, 100).
        let (px, py) = o2.logical_to_physical(2020.0, 100.0);
        assert_eq!(px, 200.0);
        assert_eq!(py, 200.0);
    }

    #[test]
    fn add_output_dynamically() {
        let mut mgr = OutputManager::new();
        assert_eq!(mgr.output_count(), 0);
        let id1 = mgr.add_output(make_info(1, 1920, 1080, "V-1"), 1.0);
        assert_eq!(mgr.output_count(), 1);
        assert!(mgr.get(id1).unwrap().primary);
        let id2 = mgr.add_output(make_info(2, 2560, 1440, "V-2"), 1.5);
        assert_eq!(mgr.output_count(), 2);
        assert!(!mgr.get(id2).unwrap().primary);
        // Second output at scale 1.5: 2560/1.5 ≈ 1706
        assert_eq!(mgr.get(id2).unwrap().logical_width, 1706);
    }

    #[test]
    fn mixed_scales_horizontal_stack() {
        let mgr = OutputManager::new_test(vec![
            (make_info(1, 1920, 1080, "FHD"), 1.0),
            (make_info(2, 3840, 2160, "4K"), 2.0),
        ]);
        // FHD at 1.0: logical 1920x1080
        // 4K at 2.0: logical 1920x1080
        assert_eq!(mgr.total_logical_size(), (3840, 1080));
    }
}
