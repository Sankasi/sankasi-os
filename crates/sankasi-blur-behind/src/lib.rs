//! BL2659: Compositor blur-behind request protocol for client surfaces.
//!
//! Clients (e.g. Files Quick Look) cannot blur what is behind their own surface.
//! This crate defines the blur-behind request that a client sends to the compositor,
//! specifying the region and material parameters. The compositor applies
//! `material.popover` glass (blur 18 px, sat 0.95, tint α 0.68 dark / 0.74 light)
//! to the requested region before compositing the client's surface on top.
//!
//! Reference: docs/design/files-ql-trash-props-archive.md section 1.1,
//! depth-text-glass-rev1 §2.1, §1.1.

use serde::{Deserialize, Serialize};

/// Blur radius in pixels for material.popover glass.
pub const BLUR_RADIUS_PX: u32 = 18;

/// Saturation multiplier for material.popover glass.
pub const SATURATION: f32 = 0.95;

/// Tint alpha for material.popover glass in dark theme.
pub const TINT_ALPHA_DARK: f32 = 0.68;

/// Tint alpha for material.popover glass in light theme.
pub const TINT_ALPHA_LIGHT: f32 = 0.74;

/// Luminance-only noise alpha for material.popover glass in dark theme.
pub const NOISE_ALPHA_DARK: f32 = 0.014;

/// Luminance-only noise alpha for material.popover glass in light theme.
pub const NOISE_ALPHA_LIGHT: f32 = 0.012;

/// A rectangular region requesting blur-behind from the compositor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlurRegion {
    /// X offset from the surface origin, in logical pixels.
    pub x: i32,
    /// Y offset from the surface origin, in logical pixels.
    pub y: i32,
    /// Width of the blur region, in logical pixels.
    pub width: u32,
    /// Height of the blur region, in logical pixels.
    pub height: u32,
}

impl BlurRegion {
    /// Create a new blur region.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// Check whether the region has non-zero area.
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    /// The area of the region in logical pixels squared.
    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }
}

/// Material parameters for a blur-behind request.
/// Defaults to material.popover values per depth-text-glass-rev1 §2.1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlurMaterial {
    /// Blur radius in pixels.
    pub blur_radius_px: u32,
    /// Saturation multiplier (1.0 = no change).
    pub saturation: f32,
    /// Tint alpha in dark theme.
    pub tint_alpha_dark: f32,
    /// Tint alpha in light theme.
    pub tint_alpha_light: f32,
    /// Noise alpha in dark theme (luminance-only).
    pub noise_alpha_dark: f32,
    /// Noise alpha in light theme (luminance-only).
    pub noise_alpha_light: f32,
}

impl Default for BlurMaterial {
    fn default() -> Self {
        Self::popover()
    }
}

impl BlurMaterial {
    /// material.popover glass parameters per depth-text-glass-rev1 §2.1, §1.1.
    pub fn popover() -> Self {
        Self {
            blur_radius_px: BLUR_RADIUS_PX,
            saturation: SATURATION,
            tint_alpha_dark: TINT_ALPHA_DARK,
            tint_alpha_light: TINT_ALPHA_LIGHT,
            noise_alpha_dark: NOISE_ALPHA_DARK,
            noise_alpha_light: NOISE_ALPHA_LIGHT,
        }
    }

    /// Resolve the tint alpha for the given theme.
    pub fn tint_alpha(&self, dark: bool) -> f32 {
        if dark { self.tint_alpha_dark } else { self.tint_alpha_light }
    }

    /// Resolve the noise alpha for the given theme.
    pub fn noise_alpha(&self, dark: bool) -> f32 {
        if dark { self.noise_alpha_dark } else { self.noise_alpha_light }
    }

    /// Validate that all parameters are within expected ranges.
    pub fn is_valid(&self) -> bool {
        self.blur_radius_px > 0
            && self.blur_radius_px <= 64
            && (0.0..=2.0).contains(&self.saturation)
            && (0.0..=1.0).contains(&self.tint_alpha_dark)
            && (0.0..=1.0).contains(&self.tint_alpha_light)
            && (0.0..=1.0).contains(&self.noise_alpha_dark)
            && (0.0..=1.0).contains(&self.noise_alpha_light)
    }
}

/// A complete blur-behind request from a client to the compositor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlurBehindRequest {
    /// The region of the surface that should have blur-behind applied.
    pub region: BlurRegion,
    /// The material parameters for the blur effect.
    pub material: BlurMaterial,
}

impl BlurBehindRequest {
    /// Create a blur-behind request with material.popover defaults.
    pub fn popover(region: BlurRegion) -> Self {
        Self {
            region,
            material: BlurMaterial::popover(),
        }
    }

    /// Check whether the request is valid (non-zero region and valid material).
    pub fn is_valid(&self) -> bool {
        self.region.is_valid() && self.material.is_valid()
    }
}

// ---------------------------------------------------------------------------
// BL2659: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2659_tests {
    use super::*;

    #[test]
    fn bl2659_material_popover_constants_match_spec() {
        assert_eq!(BLUR_RADIUS_PX, 18, "BL2659: blur must be 18 px per material.popover");
        assert!((SATURATION - 0.95).abs() < f32::EPSILON, "BL2659: saturation must be 0.95");
        assert!((TINT_ALPHA_DARK - 0.68).abs() < f32::EPSILON, "BL2659: dark tint must be 0.68");
        assert!((TINT_ALPHA_LIGHT - 0.74).abs() < f32::EPSILON, "BL2659: light tint must be 0.74");
        assert!((NOISE_ALPHA_DARK - 0.014).abs() < f32::EPSILON, "BL2659: dark noise must be 0.014");
        assert!((NOISE_ALPHA_LIGHT - 0.012).abs() < f32::EPSILON, "BL2659: light noise must be 0.012");
    }

    #[test]
    fn bl2659_popover_material_defaults_are_correct() {
        let m = BlurMaterial::popover();
        assert_eq!(m.blur_radius_px, 18);
        assert!((m.saturation - 0.95).abs() < f32::EPSILON);
        assert!((m.tint_alpha_dark - 0.68).abs() < f32::EPSILON);
        assert!((m.tint_alpha_light - 0.74).abs() < f32::EPSILON);
        assert!(m.is_valid(), "BL2659: default popover material must be valid");
    }

    #[test]
    fn bl2659_tint_alpha_resolves_by_theme() {
        let m = BlurMaterial::popover();
        assert!((m.tint_alpha(true) - 0.68).abs() < f32::EPSILON, "BL2659: dark theme tint");
        assert!((m.tint_alpha(false) - 0.74).abs() < f32::EPSILON, "BL2659: light theme tint");
    }

    #[test]
    fn bl2659_noise_alpha_resolves_by_theme() {
        let m = BlurMaterial::popover();
        assert!((m.noise_alpha(true) - 0.014).abs() < f32::EPSILON, "BL2659: dark theme noise");
        assert!((m.noise_alpha(false) - 0.012).abs() < f32::EPSILON, "BL2659: light theme noise");
    }

    #[test]
    fn bl2659_blur_region_validity() {
        let valid = BlurRegion::new(0, 0, 100, 200);
        assert!(valid.is_valid(), "BL2659: non-zero region must be valid");
        assert_eq!(valid.area(), 20000);

        let zero_w = BlurRegion::new(0, 0, 0, 100);
        assert!(!zero_w.is_valid(), "BL2659: zero-width region must be invalid");

        let zero_h = BlurRegion::new(10, 10, 50, 0);
        assert!(!zero_h.is_valid(), "BL2659: zero-height region must be invalid");
    }

    #[test]
    fn bl2659_blur_behind_request_popover_convenience() {
        let region = BlurRegion::new(16, 16, 1536, 864);
        let req = BlurBehindRequest::popover(region.clone());
        assert_eq!(req.region, region);
        assert_eq!(req.material, BlurMaterial::popover());
        assert!(req.is_valid(), "BL2659: popover request must be valid");
    }

    #[test]
    fn bl2659_quick_look_overlay_dimensions() {
        // Quick Look: 80% of 1920×1080 = 1536×864, centred, min 640×480
        let ql_region = BlurRegion::new(192, 108, 1536, 864);
        assert!(ql_region.is_valid());
        assert_eq!(ql_region.width, 1536, "BL2659: QL width = 80% of 1920");
        assert_eq!(ql_region.height, 864, "BL2659: QL height = 80% of 1080");
        assert!(ql_region.width >= 640 && ql_region.height >= 480, "BL2659: QL must meet minimum size");

        let req = BlurBehindRequest::popover(ql_region);
        assert!(req.is_valid());
        assert_eq!(req.material.blur_radius_px, 18, "BL2659: QL uses material.popover blur");
    }

    #[test]
    fn bl2659_material_validation_rejects_out_of_range() {
        let mut m = BlurMaterial::popover();

        m.blur_radius_px = 0;
        assert!(!m.is_valid(), "BL2659: zero blur radius must be invalid");
        m.blur_radius_px = 65;
        assert!(!m.is_valid(), "BL2659: blur radius > 64 must be invalid");

        m = BlurMaterial::popover();
        m.saturation = -0.1;
        assert!(!m.is_valid(), "BL2659: negative saturation must be invalid");
        m.saturation = 2.1;
        assert!(!m.is_valid(), "BL2659: saturation > 2.0 must be invalid");

        m = BlurMaterial::popover();
        m.tint_alpha_dark = 1.5;
        assert!(!m.is_valid(), "BL2659: tint alpha > 1.0 must be invalid");
    }

    #[test]
    fn bl2659_request_serialization_roundtrip() {
        let req = BlurBehindRequest::popover(BlurRegion::new(0, 0, 800, 600));
        let json = serde_json::to_string(&req).expect("BL2659: serialization must succeed");
        let restored: BlurBehindRequest =
            serde_json::from_str(&json).expect("BL2659: deserialization must succeed");
        assert_eq!(req, restored, "BL2659: roundtrip must preserve request");
    }

    #[test]
    fn bl2659_invalid_request_with_zero_region() {
        let req = BlurBehindRequest::popover(BlurRegion::new(0, 0, 0, 0));
        assert!(!req.is_valid(), "BL2659: zero-area region must make request invalid");
    }

    #[test]
    fn bl2659_blurred_tinted_desktop_behind_overlay() {
        // Verify the contract: a blur-behind request for the Quick Look overlay
        // region carries material.popover parameters so the compositor can
        // render the blurred, tinted desktop behind the overlay.
        let ql_region = BlurRegion::new(192, 108, 1536, 864);
        let req = BlurBehindRequest::popover(ql_region);

        // The compositor reads these to produce the blurred backdrop:
        assert_eq!(req.material.blur_radius_px, 18, "BL2659: 18 px blur for visible frosted glass");
        assert!((req.material.saturation - 0.95).abs() < f32::EPSILON, "BL2659: slight desaturation");
        // Dark theme: tint at 0.68 means 68% opaque tint over the blurred backdrop
        assert!((req.material.tint_alpha(true) - 0.68).abs() < f32::EPSILON);
        // Light theme: tint at 0.74 for brighter backgrounds
        assert!((req.material.tint_alpha(false) - 0.74).abs() < f32::EPSILON);
        // Region covers the Quick Look overlay area
        assert!(req.region.area() > 0, "BL2659: overlay region must have area");
    }
}