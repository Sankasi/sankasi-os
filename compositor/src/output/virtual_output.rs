//! Virtual outputs for headless and CI testing (row 868).
//!
//! Enables multi-output, scaling and layout testing without physical displays
//! or DRM devices, as specified in docs/own-shell/hidpi-fractional-scale.md §6.
//!
//! ## Contract
//! - Owns: synthetic output creation, pixel buffer readback for screenshots.
//! - Receives: test harness requests for output configuration changes.
//! - Must write: `state.outputs` with virtual output entries.
//! - Must NOT: access DRM/KMS, own GPU buffers, drive the event loop.

use super::scale::clamp_scale;
use super::{DpmsState, Mode, OutputId, OutputState, PhysicalProperties, Transform};
use tracing::info;

/// Default DPI for virtual outputs (96 DPI equivalent).
pub const VIRTUAL_DPI: u32 = 96;

/// Maximum resolution supported for virtual outputs.
pub const MAX_VIRTUAL_WIDTH: u32 = 3840;
pub const MAX_VIRTUAL_HEIGHT: u32 = 2160;

/// Configuration for creating a virtual output.
#[derive(Debug, Clone)]
pub struct VirtualOutputConfig {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub refresh_hz: u32,
    /// Scale factor (1.0–3.0, clamped to valid range).
    pub scale: f64,
    /// Optional name override (defaults to "VIRTUAL-N").
    pub name: Option<String>,
}

impl VirtualOutputConfig {
    /// Create a new virtual output config with default refresh rate 60Hz.
    pub fn new(width: u32, height: u32, scale: f64) -> Self {
        Self {
            width: width.min(MAX_VIRTUAL_WIDTH),
            height: height.min(MAX_VIRTUAL_HEIGHT),
            refresh_hz: 60,
            scale,
            name: None,
        }
    }

    /// Set the refresh rate.
    pub fn with_refresh(mut self, hz: u32) -> Self {
        self.refresh_hz = hz;
        self
    }

    /// Set an explicit name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

/// Manages virtual output creation and lifecycle for testing.
pub struct VirtualOutputManager {
    /// Counter for generating unique virtual output names.
    next_id: u32,
    /// Pixel buffers for screenshot capture (keyed by output ID).
    framebuffers: std::collections::HashMap<String, Vec<u8>>,
}

impl VirtualOutputManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            framebuffers: std::collections::HashMap::new(),
        }
    }

    /// Create a virtual output from the given configuration.
    /// Returns the OutputState ready to be added to OutputManager.
    pub fn create(&mut self, config: VirtualOutputConfig) -> OutputState {
        let name = config
            .name
            .unwrap_or_else(|| format!("VIRTUAL-{}", self.next_id));
        let _id = OutputId(format!("virtual-{}", self.next_id));
        self.next_id += 1;

        let mode = Mode::new(config.width, config.height, config.refresh_hz);
        let scale = clamp_scale(config.scale);

        // Synthetic EDID hash from parameters + unique counter to avoid collisions.
        let edid_hash = format!(
            "virt-{}x{}@{}-s{}-n{}",
            config.width,
            config.height,
            config.refresh_hz,
            (scale * 100.0) as u32,
            self.next_id - 1
        );

        // Physical size based on 96 DPI default.
        let phys_w_mm = (config.width as f64 / VIRTUAL_DPI as f64 * 25.4) as u32;
        let phys_h_mm = (config.height as f64 / VIRTUAL_DPI as f64 * 25.4) as u32;

        let mut state = OutputState::new(
            OutputId(edid_hash.clone()),
            name.clone(),
            mode,
            PhysicalProperties {
                size_mm: (phys_w_mm, phys_h_mm),
                make: "Sankasi OS".to_string(),
                model: format!("Virtual {}", name),
                subpixel: 1, // Horizontal RGB
            },
        );
        state.set_scale(scale);

        // Allocate framebuffer for screenshot capture (RGBA).
        let fb_size = (config.width * config.height * 4) as usize;
        self.framebuffers.insert(edid_hash, vec![0u8; fb_size]);

        info!(
            name = %name,
            width = config.width,
            height = config.height,
            scale,
            "virtual output created"
        );

        state
    }

    /// Capture a screenshot from a virtual output's framebuffer.
    /// Returns the raw RGBA pixel data, or None if the output is not virtual.
    pub fn screenshot(&self, output_id: &OutputId) -> Option<&[u8]> {
        self.framebuffers.get(&output_id.0).map(|v| v.as_slice())
    }

    /// Write pixel data to a virtual output's framebuffer (for testing render output).
    pub fn write_framebuffer(&mut self, output_id: &OutputId, data: &[u8]) -> bool {
        if let Some(fb) = self.framebuffers.get_mut(&output_id.0) {
            let len = fb.len().min(data.len());
            fb[..len].copy_from_slice(&data[..len]);
            true
        } else {
            false
        }
    }

    /// Remove a virtual output's framebuffer (called on disconnect).
    pub fn remove(&mut self, output_id: &OutputId) {
        self.framebuffers.remove(&output_id.0);
    }

    /// Number of active virtual outputs.
    pub fn count(&self) -> usize {
        self.framebuffers.len()
    }
}

impl Default for VirtualOutputManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse a virtual output specification string.
/// Format: "WIDTHxHEIGHT@SCALE" (e.g., "2560x1440@1.25").
pub fn parse_virtual_output_spec(spec: &str) -> Option<VirtualOutputConfig> {
    let parts: Vec<&str> = spec.split('@').collect();
    if parts.len() != 2 {
        return None;
    }

    let dims: Vec<&str> = parts[0].split('x').collect();
    if dims.len() != 2 {
        return None;
    }

    let width: u32 = dims[0].parse().ok()?;
    let height: u32 = dims[1].parse().ok()?;
    let scale: f64 = parts[1].parse().ok()?;

    if width == 0 || height == 0 {
        return None;
    }

    Some(VirtualOutputConfig::new(width, height, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_virtual_output_with_defaults() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 1.0);
        let state = mgr.create(config);

        assert_eq!(state.mode.width, 1920);
        assert_eq!(state.mode.height, 1080);
        assert!((state.scale - 1.0).abs() < f64::EPSILON);
        assert_eq!(state.physical.make, "Sankasi OS");
        assert!(state.name.starts_with("VIRTUAL-"));
        assert_eq!(mgr.count(), 1);
    }

    #[test]
    fn create_virtual_output_with_scale() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(2560, 1440, 1.5);
        let state = mgr.create(config);

        assert!((state.scale - 1.5).abs() < f64::EPSILON);
        assert_eq!(state.fractional_scale_120, 180);
        assert_eq!(state.logical_width(), 1706); // 2560 / 1.5 ≈ 1706
    }

    #[test]
    fn create_virtual_output_clamps_resolution() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(8000, 5000, 1.0);
        let state = mgr.create(config);

        assert_eq!(state.mode.width, MAX_VIRTUAL_WIDTH);
        assert_eq!(state.mode.height, MAX_VIRTUAL_HEIGHT);
    }

    #[test]
    fn create_virtual_output_with_custom_name() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 1.0).with_name("test-display");
        let state = mgr.create(config);

        assert_eq!(state.name, "test-display");
    }

    #[test]
    fn screenshot_returns_framebuffer() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(100, 50, 1.0);
        let state = mgr.create(config);

        let fb = mgr.screenshot(&state.id);
        assert!(fb.is_some());
        assert_eq!(fb.unwrap().len(), 100 * 50 * 4);
    }

    #[test]
    fn write_framebuffer_updates_data() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(2, 2, 1.0);
        let state = mgr.create(config);

        let data = vec![255u8; 2 * 2 * 4]; // White pixels
        assert!(mgr.write_framebuffer(&state.id, &data));

        let fb = mgr.screenshot(&state.id).unwrap();
        assert_eq!(fb[0], 255); // First pixel R channel
    }

    #[test]
    fn remove_clears_framebuffer() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(100, 50, 1.0);
        let state = mgr.create(config);

        assert_eq!(mgr.count(), 1);
        mgr.remove(&state.id);
        assert_eq!(mgr.count(), 0);
        assert!(mgr.screenshot(&state.id).is_none());
    }

    #[test]
    fn multiple_virtual_outputs_have_unique_ids() {
        let mut mgr = VirtualOutputManager::new();
        let s1 = mgr.create(VirtualOutputConfig::new(1920, 1080, 1.0));
        let s2 = mgr.create(VirtualOutputConfig::new(2560, 1440, 1.5));
        let s3 = mgr.create(VirtualOutputConfig::new(1920, 1080, 1.0));

        assert_ne!(s1.id, s2.id);
        assert_ne!(s2.id, s3.id);
        assert_ne!(s1.id, s3.id);
        assert_eq!(mgr.count(), 3);
    }

    #[test]
    fn parse_spec_valid() {
        let config = parse_virtual_output_spec("2560x1440@1.25").unwrap();
        assert_eq!(config.width, 2560);
        assert_eq!(config.height, 1440);
        assert!((config.scale - 1.25).abs() < f64::EPSILON);
    }

    #[test]
    fn parse_spec_invalid_formats() {
        assert!(parse_virtual_output_spec("1920x1080").is_none()); // Missing scale
        assert!(parse_virtual_output_spec("1920@1.0").is_none()); // Missing height
        assert!(parse_virtual_output_spec("abc@1.0").is_none()); // Non-numeric
        assert!(parse_virtual_output_spec("0x1080@1.0").is_none()); // Zero width
    }

    #[test]
    fn virtual_output_physical_size_at_96dpi() {
        let mut mgr = VirtualOutputManager::new();
        // 1920 pixels at 96 DPI = 20 inches = 508mm
        let config = VirtualOutputConfig::new(1920, 1080, 1.0);
        let state = mgr.create(config);

        assert_eq!(state.physical.size_mm.0, 508);
        assert_eq!(state.physical.size_mm.1, 285); // 1080 / 96 * 25.4 ≈ 285
    }

    #[test]
    fn virtual_output_scale_clamped() {
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 0.5); // Below min
        let state = mgr.create(config);
        assert!((state.scale - 1.0).abs() < f64::EPSILON);

        let config = VirtualOutputConfig::new(1920, 1080, 5.0); // Above max
        let state = mgr.create(config);
        assert!((state.scale - 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn virtual_output_has_default_transform_and_dpms() {
        // Blueprint row 430: virtual outputs support mode, scale, position, transform and DPMS.
        // OutputState::new() sets transform=Normal and dpms=On; virtual outputs inherit these.
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 1.5);
        let state = mgr.create(config);

        assert_eq!(
            state.transform,
            Transform::Normal,
            "virtual output must default to Normal transform"
        );
        assert_eq!(
            state.dpms,
            DpmsState::On,
            "virtual output must default to DPMS On"
        );
    }

    #[test]
    fn virtual_output_transform_and_dpms_are_mutable() {
        // Blueprint row 430: virtual outputs support transform and DPMS changes.
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 1.0);
        let mut state = mgr.create(config);

        state.transform = Transform::Rotate90;
        assert_eq!(state.transform, Transform::Rotate90);

        state.dpms = DpmsState::Off;
        assert_eq!(state.dpms, DpmsState::Off);

        state.transform = Transform::Flipped180;
        state.dpms = DpmsState::Standby;
        assert_eq!(state.transform, Transform::Flipped180);
        assert_eq!(state.dpms, DpmsState::Standby);
    }

    #[test]
    fn virtual_output_position_is_settable() {
        // Blueprint row 430: virtual outputs support position in the layout.
        let mut mgr = VirtualOutputManager::new();
        let config = VirtualOutputConfig::new(1920, 1080, 1.0);
        let mut state = mgr.create(config);

        assert_eq!(state.position, (0, 0), "default position must be origin");
        state.position = (1920, 0);
        assert_eq!(state.position, (1920, 0));
    }
}
