//! BL2880: Basic photo edits — non-destructive crop and rotate with sidecar JSON.
//!
//! Edit mode offers crop (free + preset ratios 1:1, 4:3, 16:9) and rotate
//! (90 degree increments + free rotation plus/minus 45 degrees with 1 degree snap).
//! Edits are non-destructive, stored as sidecar JSON. Apply button commits to
//! new file preserving original. Undo stack 20 levels deep. Histogram shown
//! during adjustments. Crop overlay uses rule-of-thirds guide lines at
//! accent_secondary colour.

use serde::{Deserialize, Serialize};

/// Maximum depth of the undo stack.
pub const UNDO_STACK_DEPTH: usize = 20;

/// Maximum free rotation angle in degrees.
pub const MAX_FREE_ROTATION_DEG: i32 = 45;

/// Rotation snap increment in degrees for free rotation.
pub const ROTATION_SNAP_DEG: i32 = 1;

/// Design token for crop overlay guide lines.
pub const GUIDE_LINES_TOKEN: &str = "accent_secondary";

/// Preset crop aspect ratios.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CropRatio {
    /// Free crop (no ratio constraint).
    #[default]
    Free,
    /// 1:1 square.
    OneToOne,
    /// 4:3 landscape/portrait.
    FourThree,
    /// 16:9 widescreen.
    SixteenNine,
}

impl CropRatio {
    /// The width:height ratio as f64, or None for free crop.
    pub fn aspect(self) -> Option<f64> {
        match self {
            CropRatio::Free => None,
            CropRatio::OneToOne => Some(1.0),
            CropRatio::FourThree => Some(4.0 / 3.0),
            CropRatio::SixteenNine => Some(16.0 / 9.0),
        }
    }

    /// All preset ratios in display order.
    pub const ALL: [CropRatio; 4] = [
        CropRatio::Free,
        CropRatio::OneToOne,
        CropRatio::FourThree,
        CropRatio::SixteenNine,
    ];

    /// Display label for the ratio.
    pub fn label(self) -> &'static str {
        match self {
            CropRatio::Free => "Free",
            CropRatio::OneToOne => "1:1",
            CropRatio::FourThree => "4:3",
            CropRatio::SixteenNine => "16:9",
        }
    }
}

/// A single edit operation that can be undone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EditOp {
    /// Set crop region and ratio.
    Crop {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        ratio: CropRatio,
    },
    /// Rotate by 90 degree increment (1 = 90 CW, 2 = 180, 3 = 270 CW).
    Rotate90(u8),
    /// Free rotation in degrees (snapped to 1 degree).
    FreeRotate(i32),
}

/// Non-destructive edit parameters stored as sidecar JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EditParams {
    /// Crop region (None = full image).
    pub crop: Option<(u32, u32, u32, u32)>,
    /// Active crop ratio.
    pub crop_ratio: CropRatio,
    /// Cumulative 90-degree rotations (mod 4).
    pub rotation_90: u8,
    /// Free rotation in degrees.
    pub free_rotation_deg: i32,
    /// Mirrored left to right / top to bottom (applied before the 90 degree rotations).
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    /// The adjustments (each -100..=100, 0 = none).
    #[serde(default)]
    pub adjust: Adjustments,
}

/// The adjustment sliders of the edit panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjustments {
    pub exposure: i32,
    pub contrast: i32,
    pub highlights: i32,
    pub shadows: i32,
    pub saturation: i32,
    pub warmth: i32,
}

/// One of the six adjustments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjust {
    Exposure,
    Contrast,
    Highlights,
    Shadows,
    Saturation,
    Warmth,
}

impl Adjust {
    pub const ALL: [Adjust; 6] = [Adjust::Exposure, Adjust::Contrast, Adjust::Highlights, Adjust::Shadows, Adjust::Saturation, Adjust::Warmth];

    pub fn label(self) -> &'static str {
        match self {
            Adjust::Exposure => "Exposure",
            Adjust::Contrast => "Contrast",
            Adjust::Highlights => "Highlights",
            Adjust::Shadows => "Shadows",
            Adjust::Saturation => "Saturation",
            Adjust::Warmth => "Warmth",
        }
    }
}

impl Adjustments {
    pub fn get(&self, a: Adjust) -> i32 {
        match a {
            Adjust::Exposure => self.exposure,
            Adjust::Contrast => self.contrast,
            Adjust::Highlights => self.highlights,
            Adjust::Shadows => self.shadows,
            Adjust::Saturation => self.saturation,
            Adjust::Warmth => self.warmth,
        }
    }

    pub fn set(&mut self, a: Adjust, v: i32) {
        let v = v.clamp(-100, 100);
        match a {
            Adjust::Exposure => self.exposure = v,
            Adjust::Contrast => self.contrast = v,
            Adjust::Highlights => self.highlights = v,
            Adjust::Shadows => self.shadows = v,
            Adjust::Saturation => self.saturation = v,
            Adjust::Warmth => self.warmth = v,
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Adjustments::default()
    }
}

impl EditParams {
    /// Whether any edit is set (Revert is enabled only then).
    pub fn is_edited(&self) -> bool {
        *self != EditParams::default()
    }
}

impl EditParams {
    /// Compute the output dimensions after applying all edits to an image
    /// with the given original width and height.
    pub fn output_dimensions(&self, orig_w: u32, orig_h: u32) -> (u32, u32) {
        // Apply crop first
        let (w, h) = match self.crop {
            Some((_, _, cw, ch)) => (cw, ch),
            None => (orig_w, orig_h),
        };
        // Apply 90-degree rotations
        let (w, h) = if self.rotation_90 % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        };
        // Free rotation changes bounding box
        if self.free_rotation_deg != 0 {
            let rad = (self.free_rotation_deg as f64).to_radians();
            let cos_a = rad.cos().abs();
            let sin_a = rad.sin().abs();
            let new_w = (w as f64 * cos_a + h as f64 * sin_a).ceil() as u32;
            let new_h = (w as f64 * sin_a + h as f64 * cos_a).ceil() as u32;
            (new_w, new_h)
        } else {
            (w, h)
        }
    }

    /// Serialize to sidecar JSON string.
    pub fn to_sidecar_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Deserialize from sidecar JSON string.
    pub fn from_sidecar_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }
}

/// Photo editor state with undo stack.
#[derive(Clone, Debug)]
pub struct PhotoEditor {
    /// Original image dimensions.
    pub orig_width: u32,
    pub orig_height: u32,
    /// Current edit parameters.
    pub params: EditParams,
    /// Undo stack (most recent last). Capped at UNDO_STACK_DEPTH.
    pub undo_stack: Vec<EditParams>,
    /// What undo took back, for Ctrl+Shift+Z; a new edit clears it.
    pub redo_stack: Vec<EditParams>,
    /// The parameters the session started from (the sidecar's, or none): what Revert goes back to.
    pub baseline: EditParams,
}

impl PhotoEditor {
    /// Create a new editor for an image with the given dimensions.
    pub fn new(width: u32, height: u32) -> Self {
        PhotoEditor {
            orig_width: width,
            orig_height: height,
            params: EditParams::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            baseline: EditParams::default(),
        }
    }

    /// Push current state onto undo stack before making a change.
    fn push_undo(&mut self) {
        self.redo_stack.clear();
        self.undo_stack.push(self.params.clone());
        if self.undo_stack.len() > UNDO_STACK_DEPTH {
            self.undo_stack.remove(0);
        }
    }

    /// Apply a crop with the given region and ratio.
    pub fn crop(&mut self, x: u32, y: u32, w: u32, h: u32, ratio: CropRatio) {
        self.push_undo();
        self.params.crop = Some((x, y, w, h));
        self.params.crop_ratio = ratio;
    }

    /// Rotate by 90 degrees clockwise.
    pub fn rotate_90(&mut self) {
        self.push_undo();
        self.params.rotation_90 = (self.params.rotation_90 + 1) % 4;
    }

    /// Set free rotation angle (snapped to 1 degree, clamped to +/-45).
    pub fn set_free_rotation(&mut self, deg: i32) {
        self.push_undo();
        let snapped = (deg / ROTATION_SNAP_DEG) * ROTATION_SNAP_DEG;
        self.params.free_rotation_deg = snapped.clamp(-MAX_FREE_ROTATION_DEG, MAX_FREE_ROTATION_DEG);
    }

    /// Start a change made in several steps (a slider drag): one undo level for all of it. The caller then edits `params`.
    pub fn begin_change(&mut self) {
        self.push_undo();
    }

    /// Rotate by 90 degrees counter-clockwise.
    pub fn rotate_90_ccw(&mut self) {
        self.push_undo();
        self.params.rotation_90 = (self.params.rotation_90 + 3) % 4;
    }

    pub fn flip_horizontal(&mut self) {
        self.push_undo();
        self.params.flip_h = !self.params.flip_h;
    }

    pub fn flip_vertical(&mut self) {
        self.push_undo();
        self.params.flip_v = !self.params.flip_v;
    }

    pub fn set_adjustment(&mut self, a: Adjust, v: i32) {
        self.push_undo();
        self.params.adjust.set(a, v);
    }

    /// Discard the pending edits: back to where the session began (instant).
    pub fn revert(&mut self) {
        if self.params != self.baseline {
            self.push_undo();
            self.params = self.baseline.clone();
        }
    }

    /// Redo what undo took back.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.params.clone());
            self.params = next;
            true
        } else {
            false
        }
    }

    /// Undo the last edit. Returns true if an edit was undone.
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.params.clone());
            self.params = prev;
            true
        } else {
            false
        }
    }

    /// Current output dimensions after all edits.
    pub fn output_dimensions(&self) -> (u32, u32) {
        self.params.output_dimensions(self.orig_width, self.orig_height)
    }

    /// Export current params as sidecar JSON.
    pub fn sidecar_json(&self) -> Result<String, String> {
        self.params.to_sidecar_json()
    }

    /// Load params from sidecar JSON (replaces current state, clears undo).
    pub fn load_sidecar(&mut self, json: &str) -> Result<(), String> {
        let params = EditParams::from_sidecar_json(json)?;
        self.baseline = params.clone();
        self.params = params;
        self.undo_stack.clear();
        self.redo_stack.clear();
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// BL2880 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2880_tests {
    use super::*;

    #[test]
    fn bl2880_crop_ratios_have_correct_aspects() {
        assert_eq!(CropRatio::Free.aspect(), None);
        assert!((CropRatio::OneToOne.aspect().unwrap() - 1.0).abs() < f64::EPSILON);
        assert!((CropRatio::FourThree.aspect().unwrap() - 4.0 / 3.0).abs() < f64::EPSILON);
        assert!((CropRatio::SixteenNine.aspect().unwrap() - 16.0 / 9.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2880_crop_to_16_9_output_dimensions() {
        let mut ed = PhotoEditor::new(1920, 1080);
        // Crop to 16:9 region: 1600x900 starting at (160, 90)
        ed.crop(160, 90, 1600, 900, CropRatio::SixteenNine);
        let (w, h) = ed.output_dimensions();
        assert_eq!(w, 1600, "BL2880: cropped width must be 1600");
        assert_eq!(h, 900, "BL2880: cropped height must be 900");
        let ratio = w as f64 / h as f64;
        assert!((ratio - 16.0 / 9.0).abs() < 0.01,
            "BL2880: crop ratio must be 16:9, got {}", ratio);
    }

    #[test]
    fn bl2880_rotate_15_degrees_changes_dimensions() {
        let mut ed = PhotoEditor::new(1600, 900);
        ed.set_free_rotation(15);
        let (w, h) = ed.output_dimensions();
        // Bounding box of 1600x900 rotated 15 degrees:
        // w' = 1600*cos(15) + 900*sin(15) ~ 1778
        // h' = 1600*sin(15) + 900*cos(15) ~ 1283
        assert!(w > 1600, "BL2880: rotated bounding box width must exceed original");
        assert!(h > 900, "BL2880: rotated bounding box height must exceed original");
        assert_eq!(ed.params.free_rotation_deg, 15);
    }

    #[test]
    fn bl2880_crop_then_rotate_15_apply_dimensions() {
        let mut ed = PhotoEditor::new(1920, 1080);
        ed.crop(160, 90, 1600, 900, CropRatio::SixteenNine);
        ed.set_free_rotation(15);
        let (w, h) = ed.output_dimensions();
        // After crop: 1600x900, then rotate 15 degrees
        let rad = 15.0_f64.to_radians();
        let expected_w = (1600.0 * rad.cos().abs() + 900.0 * rad.sin().abs()).ceil() as u32;
        let expected_h = (1600.0 * rad.sin().abs() + 900.0 * rad.cos().abs()).ceil() as u32;
        assert_eq!(w, expected_w, "BL2880: output width must match rotated crop");
        assert_eq!(h, expected_h, "BL2880: output height must match rotated crop");
    }

    #[test]
    fn bl2880_undo_restores_previous_state() {
        let mut ed = PhotoEditor::new(1920, 1080);
        ed.crop(100, 100, 800, 600, CropRatio::FourThree);
        assert_eq!(ed.params.crop, Some((100, 100, 800, 600)));
        ed.set_free_rotation(15);
        assert_eq!(ed.params.free_rotation_deg, 15);
        // Undo rotation
        assert!(ed.undo(), "BL2880: undo must succeed");
        assert_eq!(ed.params.free_rotation_deg, 0, "rotation must be restored");
        assert_eq!(ed.params.crop, Some((100, 100, 800, 600)), "crop must persist");
        // Undo crop
        assert!(ed.undo());
        assert_eq!(ed.params.crop, None, "BL2880: undo twice must restore original");
    }

    #[test]
    fn bl2880_undo_stack_capped_at_20() {
        let mut ed = PhotoEditor::new(100, 100);
        for i in 0..25 {
            ed.set_free_rotation(i);
        }
        assert_eq!(ed.undo_stack.len(), UNDO_STACK_DEPTH,
            "BL2880: undo stack must be capped at {}", UNDO_STACK_DEPTH);
    }

    #[test]
    fn bl2880_undo_empty_returns_false() {
        let mut ed = PhotoEditor::new(100, 100);
        assert!(!ed.undo(), "undo on empty stack must return false");
    }

    #[test]
    fn bl2880_sidecar_json_roundtrip() {
        let mut ed = PhotoEditor::new(1920, 1080);
        ed.crop(50, 50, 1600, 900, CropRatio::SixteenNine);
        ed.set_free_rotation(15);
        ed.rotate_90();
        let json = ed.sidecar_json().expect("serialization must succeed");
        let mut ed2 = PhotoEditor::new(1920, 1080);
        ed2.load_sidecar(&json).expect("deserialization must succeed");
        assert_eq!(ed2.params, ed.params,
            "BL2880: sidecar roundtrip must preserve all params");
    }

    #[test]
    fn bl2880_load_sidecar_clears_undo() {
        let mut ed = PhotoEditor::new(100, 100);
        ed.set_free_rotation(10);
        ed.set_free_rotation(20);
        assert_eq!(ed.undo_stack.len(), 2);
        let json = ed.sidecar_json().unwrap();
        ed.load_sidecar(&json).unwrap();
        assert!(ed.undo_stack.is_empty(),
            "BL2880: loading sidecar must clear undo stack");
    }

    #[test]
    fn bl2880_free_rotation_snaps_to_1_degree() {
        let mut ed = PhotoEditor::new(100, 100);
        ed.set_free_rotation(15);
        assert_eq!(ed.params.free_rotation_deg, 15);
        ed.set_free_rotation(15); // already snapped
        assert_eq!(ed.params.free_rotation_deg, 15);
    }

    #[test]
    fn bl2880_free_rotation_clamps_to_45() {
        let mut ed = PhotoEditor::new(100, 100);
        ed.set_free_rotation(60);
        assert_eq!(ed.params.free_rotation_deg, MAX_FREE_ROTATION_DEG,
            "BL2880: must clamp to +45");
        ed.set_free_rotation(-60);
        assert_eq!(ed.params.free_rotation_deg, -MAX_FREE_ROTATION_DEG,
            "BL2880: must clamp to -45");
    }

    #[test]
    fn bl2880_rotate_90_wraps_at_4() {
        let mut ed = PhotoEditor::new(100, 200);
        for _ in 0..4 {
            ed.rotate_90();
        }
        assert_eq!(ed.params.rotation_90, 0, "4x90 must wrap to 0");
        let (w, h) = ed.output_dimensions();
        assert_eq!(w, 100);
        assert_eq!(h, 200);
    }

    #[test]
    fn bl2880_constants_match_spec() {
        assert_eq!(UNDO_STACK_DEPTH, 20, "BL2880: undo stack must be 20 deep");
        assert_eq!(MAX_FREE_ROTATION_DEG, 45);
        assert_eq!(ROTATION_SNAP_DEG, 1);
        assert_eq!(GUIDE_LINES_TOKEN, "accent_secondary");
    }

    #[test]
    fn bl2880_all_crop_ratios_present() {
        assert_eq!(CropRatio::ALL.len(), 4);
        assert_eq!(CropRatio::ALL[0], CropRatio::Free);
        assert_eq!(CropRatio::ALL[3], CropRatio::SixteenNine);
    }

    #[test]
    fn bl2880_no_edits_preserves_dimensions() {
        let ed = PhotoEditor::new(1920, 1080);
        assert_eq!(ed.output_dimensions(), (1920, 1080));
    }

    #[test]
    fn bl2880_flips_ccw_adjustments_revert_and_redo() {
        let mut ed = PhotoEditor::new(100, 50);
        assert!(!ed.params.is_edited());
        ed.rotate_90_ccw();
        assert_eq!(ed.params.rotation_90, 3);
        ed.flip_horizontal();
        ed.flip_vertical();
        ed.set_adjustment(Adjust::Exposure, 250);
        assert_eq!(ed.params.adjust.exposure, 100, "clamped");
        assert!(ed.params.flip_h && ed.params.flip_v && ed.params.is_edited());
        // undo twice, redo once
        assert!(ed.undo() && ed.undo());
        assert!(!ed.params.flip_v);
        assert!(ed.redo());
        assert!(ed.params.flip_v);
        // a new edit forgets what could be redone
        ed.set_adjustment(Adjust::Warmth, -30);
        assert!(!ed.redo());
        // revert goes back to the start of the session, and is itself undoable
        ed.revert();
        assert!(!ed.params.is_edited());
        assert!(ed.undo());
        assert!(ed.params.is_edited());
    }

    #[test]
    fn bl2880_the_sidecar_carries_flips_and_adjustments_and_old_files_still_load() {
        let mut ed = PhotoEditor::new(100, 50);
        ed.flip_horizontal();
        ed.set_adjustment(Adjust::Contrast, 20);
        let json = ed.sidecar_json().unwrap();
        let mut back = PhotoEditor::new(100, 50);
        back.load_sidecar(&json).unwrap();
        assert_eq!(back.params, ed.params);
        assert_eq!(back.baseline, ed.params, "Revert goes back to the loaded edit");
        // a sidecar written before flips and adjustments existed
        let old = r#"{"crop":[1,2,30,40],"crop_ratio":"Free","rotation_90":1,"free_rotation_deg":5}"#;
        back.load_sidecar(old).unwrap();
        assert_eq!(back.params.crop, Some((1, 2, 30, 40)));
        assert!(!back.params.flip_h && back.params.adjust.is_none());
    }

    #[test]
    fn bl2880_one_undo_level_for_a_whole_slider_drag() {
        let mut ed = PhotoEditor::new(100, 50);
        ed.begin_change();
        for v in [5, 10, 15, 20] {
            ed.params.adjust.set(Adjust::Shadows, v);
        }
        assert_eq!(ed.undo_stack.len(), 1);
        assert!(ed.undo());
        assert_eq!(ed.params.adjust.shadows, 0);
    }
}
